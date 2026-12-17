//! What one signature of a sigscheme authorizes in a transaction.
//!
//! A [`Spend`] is started ([`Spend::new`]) from the account, the sigscheme that signs and what that
//! sigscheme holds afterwards. The caller adds the policies between the account and the sigscheme,
//! the coins and the token transfers, and what the spend does to the account ([`AccountOperation`])
//! if it does not keep it. [`TxContextExt::spend`] lays the spend into an Argent [`TxContext`],
//! before, between or after whatever else the transaction holds, with the key that signs.
//! [`Kit::assemble`] or [`Kit::prove`] builds the transaction, and the spend signs while it is
//! built: every check of the library runs on that transaction, and only then does the key sign. A
//! signing library signs only a transaction in which every covenant among the inputs is one the
//! spend spends. [`Spend::message`] gives the same message beforehand, for a signer that wants to
//! see it first.
//!
//! What differs from one sigscheme to another is the [`SigScheme`] trait: what its key signs, given
//! the engine's signing hash of its input, how it signs, the arguments of its witness, and what it
//! refuses beyond the checks here.

use argent_runtime::{ArgValue, EntryArgs, EntryCall, TxContext, args};
use kaa_core_account::{Account, AccountOperation, Address, CallerRef};
use kaa_devkit_wallet::{Coin, Live, P2sh, Policy, Result, TransactionExt, Word};
use kaspa_consensus_core::{
    Hash,
    hashing::sighash::SigHashReusedValuesUnsync,
    tx::{
        CovenantBinding, MutableTransaction, PopulatedTransaction, Transaction, TransactionOutput,
        UtxoEntry,
    },
};
use kaspa_txscript::{covenants::CovenantsContext, is_unspendable};

use crate::{Kit, LiveExt, SigScheme, TxContextExt, kcc20::Transfer};

/// What one signature authorizes: the account and what happens to it, the controllers between it
/// and the one that signs, the controller that signs, and what the spend takes at the account's
/// address: coins, and token transfers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spend<S: SigScheme> {
    /// The account the spend spends.
    pub account: Live<Account>,
    /// What the spend does to the account.
    pub account_operation: AccountOperation,
    /// The controllers between the account and the one that signs, in order. The account names the
    /// first, each is meant to name the next, and the last to name `signer`. Empty when the
    /// account names `signer` itself.
    pub path: Vec<Policy>,
    /// The controller that signs.
    pub signer: Live<S>,
    /// What the signing controller holds afterwards.
    pub next_state: S,
    /// The coins at the account's address that the spend takes.
    pub coins: Vec<Coin>,
    /// KCC-20 transfers of tokens the account holds, at most one per token.
    pub transfers: Vec<Transfer>,
}

impl<S: SigScheme> Spend<S> {
    /// A spend of `account` that `signer` signs and leaves holding `next_state`. It keeps the
    /// account ([`AccountOperation::Keep`]), and has no path, no coins and no transfers.
    pub fn new(account: &Live<Account>, signer: &Live<S>, next_state: S) -> Self {
        Spend {
            account: account.clone(),
            account_operation: AccountOperation::Keep,
            path: vec![],
            signer: signer.clone(),
            next_state,
            coins: vec![],
            transfers: vec![],
        }
    }

    /// The policies between the account and the signer.
    pub fn path(mut self, path: Vec<Policy>) -> Self {
        self.path = path;
        self
    }

    /// The spend with the account naming `controller` afterwards
    /// ([`AccountOperation::ChangeController`]), whatever it did to the account before.
    pub fn change_controller(mut self, controller: Hash) -> Self {
        self.account_operation = AccountOperation::ChangeController(controller);
        self
    }

    /// The spend closing the account ([`AccountOperation::Close`]), whatever it did to the account
    /// before.
    pub fn close(mut self) -> Self {
        self.account_operation = AccountOperation::Close;
        self
    }

    /// The coins at the account's address the spend takes.
    pub fn coins(mut self, coins: Vec<Coin>) -> Self {
        self.coins = coins;
        self
    }

    /// The KCC-20 transfers of the account's tokens.
    pub fn transfers(mut self, transfers: Vec<Transfer>) -> Self {
        self.transfers = transfers;
        self
    }

    /// Every coin the spend spends, in input order: the account, the path, the signing controller,
    /// the coins at the account's address, then the token outputs the transfers spend.
    pub fn inputs(&self) -> Vec<&Coin> {
        let mut coins: Vec<&Coin> = vec![&self.account.coin];
        coins.extend(self.path.iter().map(|policy| &policy.coin));
        coins.push(&self.signer.coin);
        coins.extend(&self.coins);
        for transfer in &self.transfers {
            coins.extend(transfer.inputs.iter().map(|input| &input.coin));
        }
        coins
    }

    /// What the account holds after this spend, or `None` if the spend closes it
    /// ([`Live::next_account`]).
    pub fn next_account(&self) -> Result<Option<Account>> {
        self.account.next_account(self.account_operation)
    }

    /// The account and the signing controller after this spend confirms in `tx`, each found by its
    /// binding to the input that spends it. Refused if the spend closes the account.
    pub fn successors(&self, tx: &Transaction) -> Result<(Live<Account>, Live<S>)> {
        let next =
            self.next_account()?.ok_or("the spend closes the account: it has no successor")?;
        let account = self.account.successor(&next, tx)?;
        Ok((account, self.signer.successor(&self.next_state, tx)?))
    }

    /// Check the spend itself: the account and the signing controller are the live outputs they
    /// claim to be, the account names the first controller of the path, or the signing controller
    /// when there is no path, every policy carries its covenant ID, no controller stands twice,
    /// every policy that is asked about a change answers one, no policy is an account, every policy
    /// asks for the controller that stands after it on the path, neither the account nor a policy
    /// that is changed names the account, every coin is at the account's address, the token's own
    /// rules will accept each transfer, the signing controller's library accepts what it holds
    /// afterwards ([`crate::Controller::check`]), and the sigscheme has no objection of its own
    /// ([`SigScheme::check_spend`]). What a policy names, asks and answers is taken as its
    /// [`Policy`] says it.
    pub fn check(&self, kit: &Kit<'_>) -> Result<()> {
        self.account.check()?;
        let mut changed = self.changes_account()?;
        self.signer.check(kit)?;
        let mut seen = vec![self.account.id, self.signer.id];
        for (at, policy) in self.path.iter().enumerate() {
            if policy.id == Hash::default() || policy.coin.utxo.covenant_id != Some(policy.id) {
                return Err("a policy of the path does not carry its covenant ID".into());
            }
            if seen.contains(&policy.id) {
                return Err("a controller stands in the transaction once".into());
            }
            if changed && !policy.answers_change {
                return Err(format!(
                    "policy {at} of the path is asked about a change, and its witness answers none"
                )
                .into());
            }
            changed |= policy.changed;
            seen.push(policy.id);
        }
        let named = self.path.first().map_or(self.signer.id, |policy| policy.id);
        if self.account.state.controller != named {
            return Err(match self.path.is_empty() {
                true => "the account does not name this controller".into(),
                false => "the account does not name the first controller of the path".into(),
            });
        }
        self.check_no_other_account(kit)?;
        self.check_way()?;
        self.check_names()?;
        kit.framework.check_coins(self.account.id, &self.coins)?;
        Transfer::check_all(kit, self.account.id, &self.transfers, !self.coins.is_empty())?;
        self.next_state
            .check(self.signer.id)
            .map_err(|error| format!("the next state is refused: {error}"))?;
        S::check_spend(self, kit)
    }

    /// What the signing controller's key signs for this spend in the transaction `context`
    /// describes, after every check of the spend and of the transaction.
    pub fn message(&self, kit: &Kit<'_>, context: &TxContext<'_>) -> Result<S::Message> {
        self.check(kit)?;
        S::message(self, self.checked(kit, &kit.build_unsigned(context)?)?)
    }

    /// [`TxContextExt::spend_with`] of this spend on `context`.
    pub(crate) fn append<'a>(
        &self,
        mut context: TxContext<'a>,
        kit: &'a Kit<'_>,
        sign: impl Fn(&S::Message) -> Result<S::Signature> + 'a,
    ) -> Result<TxContext<'a>>
    where
        Self: 'a,
    {
        self.check(kit)?;
        let mut changed = self.changes_account()?;
        context = context.account(&self.account, self.account_operation)?;
        for policy in &self.path {
            let caller_ref = Self::caller_ref(&context, changed)?;
            changed |= policy.changed;
            let successor = policy.successor_output(context.inputs.len())?;
            context = context
                .input(
                    policy.coin.outpoint,
                    policy.coin.utxo.clone(),
                    policy.signature_script(&caller_ref),
                    0,
                )
                .output(successor.script_public_key, successor.covenant, successor.value);
        }
        let caller_ref = Self::caller_ref(&context, changed)?;
        let index = u16::try_from(context.inputs.len())?;
        let signer = &self.signer.coin;
        let spend = self.clone();
        let call = EntryCall {
            name: S::ENTRY.into(),
            // The runtime calls this with the transaction it builds, before any witness is in it.
            args: EntryArgs::WithTransaction(Box::new(move |unsigned, _| {
                spend.signed(kit, unsigned, &caller_ref, &sign)
            })),
        };
        context = context
            .actor_input(
                S::ACTOR,
                self.signer.state.values(),
                call,
                signer.outpoint,
                signer.utxo.clone(),
                0,
            )
            .actor_output(
                S::ACTOR,
                self.next_state.values(),
                CovenantBinding::new(index, self.signer.id),
                signer.utxo.amount,
            );
        let coin = (!self.coins.is_empty()).then_some(context.inputs.len());
        for coin in &self.coins {
            context = context.coin(kit, self.account.id, coin)?;
        }
        for transfer in &self.transfers {
            context = transfer.append(context, kit, self.account.id, coin)?;
        }
        Ok(context)
    }

    /// Whether the spend changes the account ([`Account::is_changed_by`]). Refused as
    /// [`Spend::next_account`] is.
    fn changes_account(&self) -> Result<bool> {
        self.next_account()?;
        Ok(self.account.state.is_changed_by(self.account_operation))
    }

    /// The reference to the last input of `context` as the caller of the controller laid in after
    /// it, changed if `changed`: the account is changed, or a policy before that controller is.
    fn caller_ref(context: &TxContext<'_>, changed: bool) -> Result<CallerRef> {
        CallerRef::new(u16::try_from(context.inputs.len() - 1)?, changed).ok_or_else(|| {
            "the spend stands too far back among the inputs for a caller reference".into()
        })
    }

    /// No policy is an account: an account among the inputs is signed for only when the caller
    /// names it as the spend's account. An input is an account if it holds the account script
    /// naming a controller of the spend, and an account that names none can never be spent in it.
    fn check_no_other_account(&self, kit: &Kit<'_>) -> Result<()> {
        let mut accounts = Vec::new();
        for coin in self.inputs() {
            if let Some(id) = coin.utxo.covenant_id {
                accounts.push(kit.framework.account(id)?.script_public_key());
            }
        }
        for (at, policy) in self.path.iter().enumerate() {
            if accounts.contains(&policy.coin.utxo.script_public_key) {
                return Err(format!(
                    "policy {at} of the path is an account, and the spend does not name it"
                )
                .into());
            }
        }
        Ok(())
    }

    /// The path runs as the account's way to the signing controller does: each policy asks for the
    /// controller that stands after it ([`Policy::asks_for`]), and the last one for the signing
    /// controller. Only the last policy may leave what it asks for unsaid.
    fn check_way(&self) -> Result<()> {
        for (at, policy) in self.path.iter().enumerate() {
            let follows = self.path.get(at + 1).map_or(self.signer.id, |next| next.id);
            if policy.asks_for.map_or(at + 1 < self.path.len(), |asked| asked != follows) {
                return Err(format!(
                    "policy {at} of the path does not ask for the controller after it"
                )
                .into());
            }
        }
        Ok(())
    }

    /// No policy that is changed names the account ([`Policy::names`]). An account is no
    /// controller: its witness starts with no caller reference, so the entry that names it never
    /// opens.
    fn check_names(&self) -> Result<()> {
        for (at, policy) in self.path.iter().enumerate() {
            if policy.changed && policy.names.contains(&self.account.id) {
                return Err(format!("policy {at} of the path comes back naming the account").into());
            }
        }
        Ok(())
    }

    /// Check the transaction `tx`, which spends `entries` in input order, for the spend in it:
    ///
    /// - it spends every input of the spend once, and its covenant bindings are what the engine
    ///   accepts;
    /// - the controller the account names is among the inputs, and the account comes back as one
    ///   output bound to it ([`Live::check_paired`]), or closes ([`Live::check_closed`]), and each
    ///   policy comes back as one output bound to it ([`Policy::check_laid_in`]);
    /// - no other input belongs to a covenant or is a coin at the account's address: the signature
    ///   covers the whole transaction, and either would move under it;
    /// - the outputs that continue a lineage of the spend are the successors and token outputs the
    ///   spend makes, those of each transfer in their order;
    /// - no output pays to a script that no transaction can spend: one the script engine's
    ///   `is_unspendable` names, or the address of account ID zero ([`Address::default`]), which no
    ///   account has.
    fn check_transaction(
        &self,
        kit: &Kit<'_>,
        tx: &Transaction,
        entries: &[UtxoEntry],
    ) -> Result<()> {
        tx.check_entries(entries)?;
        let spent = self.inputs();
        for coin in &spent {
            tx.input_index(&coin.outpoint)?;
        }
        CovenantsContext::from_tx(&PopulatedTransaction::new(tx, entries.to_vec())).map_err(
            |error| format!("the engine refuses the covenant bindings of the outputs: {error}"),
        )?;
        if self.account_operation == AccountOperation::Close {
            let index = tx.input_index(&self.account.coin.outpoint)?;
            self.account.check_closed(tx, entries, index)?;
        } else {
            Live::check_paired(tx, entries, &[&self.account])?;
        }
        for policy in &self.path {
            policy.check_laid_in(tx, tx.input_index(&policy.coin.outpoint)?)?;
        }
        self.check_other_inputs(kit, tx, entries, &spent)?;
        self.check_made(kit, tx, &spent)?;

        let nobody = Address::default().script_public_key();
        for output in &tx.outputs {
            let burnt = output.script_public_key.version() == 0
                && is_unspendable::<PopulatedTransaction<'_>, SigHashReusedValuesUnsync>(
                    output.script_public_key.script(),
                );
            if burnt || output.script_public_key == nobody {
                return Err("an output pays to a script that no transaction can spend".into());
            }
        }
        Ok(())
    }

    /// No input of `tx` but those of the spend (`spent`) belongs to a covenant or is a coin at the
    /// account's address.
    fn check_other_inputs(
        &self,
        kit: &Kit<'_>,
        tx: &Transaction,
        entries: &[UtxoEntry],
        spent: &[&Coin],
    ) -> Result<()> {
        let address = kit.framework.address(self.account.id)?.script_public_key();
        for (index, (input, entry)) in tx.inputs.iter().zip(entries).enumerate() {
            if spent.iter().any(|coin| coin.outpoint == input.previous_outpoint) {
                continue;
            }
            if entry.covenant_id.is_some() {
                return Err(format!(
                    "input {index} belongs to a covenant the spend does not spend, and the \
                     signature would move it"
                )
                .into());
            }
            if entry.script_public_key == address {
                return Err(format!(
                    "input {index} is a coin at the account's address, and the spend does not \
                     take it"
                )
                .into());
            }
        }
        Ok(())
    }

    /// The outputs of `tx` that continue a lineage of the spend's inputs (`spent`) are exactly the
    /// ones the spend makes, wherever they stand, and those of each transfer keep their order.
    fn check_made(&self, kit: &Kit<'_>, tx: &Transaction, spent: &[&Coin]) -> Result<()> {
        let mut made = Vec::new();
        if let Some(next) = self.next_account()? {
            let index = tx.input_index(&self.account.coin.outpoint)?;
            made.push(self.account.successor_output(&next, index)?);
        }
        for policy in &self.path {
            made.push(policy.successor_output(tx.input_index(&policy.coin.outpoint)?)?);
        }
        let signer = tx.input_index(&self.signer.coin.outpoint)?;
        let script = self.next_state.script_public_key(kit)?;
        made.push(self.signer.coin.successor_output(script, self.signer.id, signer)?);
        let mut transfers = Vec::new();
        for transfer in &self.transfers {
            let outputs =
                transfer.created(kit, tx.input_index(&transfer.inputs[0].coin.outpoint)?)?;
            transfers.push(made.len()..made.len() + outputs.len());
            made.extend(outputs);
        }

        let mut places: Vec<usize> = Vec::with_capacity(made.len());
        for output in &made {
            let place = (0..tx.outputs.len())
                .find(|at| tx.outputs[*at] == *output && !places.contains(at))
                .ok_or("the transaction does not hold every output the spend makes")?;
            places.push(place);
        }
        let continues = |output: &&TransactionOutput| {
            let lineage = output.covenant.map(|binding| binding.covenant_id);
            lineage.is_some() && spent.iter().any(|coin| coin.utxo.covenant_id == lineage)
        };
        if tx.outputs.iter().filter(continues).count() != made.len() {
            return Err("an output continues the lineage of an input of the spend, and the spend \
                        does not make it"
                .into());
        }
        if transfers.into_iter().any(|range| !places[range].is_sorted()) {
            return Err("the order of the outputs changes the order of a token transfer's \
                        outputs, which its leader checks in order"
                .into());
        }
        Ok(())
    }

    /// Every check of the transaction `unsigned`, which holds no witness yet, then the engine's
    /// signing hash of the signing controller's input in it, hash type "all": what a signature over
    /// this spend covers.
    fn checked(&self, kit: &Kit<'_>, unsigned: &MutableTransaction<Transaction>) -> Result<Word> {
        let entries: Option<Vec<UtxoEntry>> = unsigned.entries.iter().cloned().collect();
        let entries = entries.ok_or("an input of the transaction has no UTXO entry")?;
        let tx = &unsigned.tx;
        self.check_transaction(kit, tx, &entries)?;
        tx.fee(&entries)?;
        tx.signing_hash(&entries, tx.input_index(&self.signer.coin.outpoint)?)
    }

    /// The arguments of the signing controller's witness in the transaction `unsigned`:
    /// `caller_ref`, the reference to its caller, then what the sigscheme adds after every check of
    /// that transaction, with the signature `sign` makes over what the key signs.
    fn signed(
        &self,
        kit: &Kit<'_>,
        unsigned: &MutableTransaction<Transaction>,
        caller_ref: &CallerRef,
        sign: &impl Fn(&S::Message) -> Result<S::Signature>,
    ) -> Result<Vec<ArgValue>> {
        let m = self.checked(kit, unsigned)?;
        let signature = sign(&S::message(self, m)?)?;
        let mut arguments = args![caller_ref.number()];
        arguments.extend(S::arguments(self, &unsigned.tx, &signature, m)?);
        Ok(arguments)
    }
}
