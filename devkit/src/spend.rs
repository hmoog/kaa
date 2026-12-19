//! What one signature of a sigscheme authorizes in a transaction.
//!
//! A [`Spend`] is started ([`Spend::new`]) from the account, the sigscheme that signs and what that
//! sigscheme holds afterwards. The caller adds the policies between the account and the sigscheme,
//! the coins and the token transfers, what the spend does to the account ([`AccountOperation`]) if
//! it does not keep it, the outputs it pays to, and the fee it pays if it takes its change. A
//! transaction with a spend is made in three steps:
//!
//! 1. [`TxContextExt::spend`] lays the spend into an Argent [`TxContext`], before, between or after
//!    whatever else the transaction holds, and leaves the sigscheme's witness open. On an empty
//!    context, that is the spend's own transaction.
//! 2. [`Spend::message`] runs every check of the library on that transaction and gives what the
//!    sigscheme's key signs for it. The key signs.
//! 3. [`TxContextExt::signature`] puts the signature into the witness, and [`Spend::assemble`] or
//!    [`Spend::assemble_relayable`] builds the transaction and runs every input.
//!
//! [`Spend::authorize`] takes the three steps for a transaction that holds the spend and nothing
//! else, with whatever signs handed in.
//!
//! The checks refuse a transaction in which a covenant among the inputs is not one the spend
//! spends: the signature covers the whole transaction.
//!
//! What differs from one sigscheme to another is the [`SigScheme`] trait: what its key signs, given
//! the engine's signing hash of its input, how it signs, the arguments of its witness, and what it
//! refuses beyond the checks here.

use argent_runtime::{Artifact, ContextInput, EntryArgs, EntryCall, TxContext, args};
use kaa_core_account::{Account, AccountOperation, Address, CallerRef};
use kaspa_consensus_core::{
    Hash,
    hashing::sighash::SigHashReusedValuesUnsync,
    tx::{CovenantBinding, PopulatedTransaction, Transaction, TransactionOutput, UtxoEntry},
};
use kaspa_txscript::{covenants::CovenantsContext, is_unspendable};

use crate::{
    AccountExt, AddressExt, Coin, Error, Live, P2sh, Policy, Result, SigScheme, TransactionExt,
    TxContextExt, Word, kcc20::Transfer,
};

/// What one signature authorizes: the account and what happens to it, the controllers between it
/// and the one that signs, the controller that signs, what the spend takes at the account's
/// address, coins and token transfers, and what it pays: its outputs and its fee.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spend<S: SigScheme> {
    /// The account the spend spends.
    pub account: Live<Account>,
    /// What the spend does to the account.
    pub account_operation: AccountOperation,
    /// The controllers between the account and the one that signs, in order. The account names the
    /// first, each is meant to name the next, and the last to name `sigscheme`. Empty when the
    /// account names `sigscheme` itself.
    pub path: Vec<Policy>,
    /// The controller that signs.
    pub sigscheme: Live<S>,
    /// What the signing controller holds afterwards.
    pub next_state: S,
    /// The coins at the account's address that the spend takes.
    pub coins: Vec<Coin>,
    /// KCC-20 transfers of tokens the account holds, at most one per token.
    pub transfers: Vec<Transfer>,
    /// The outputs the spend makes beside its successors and its token outputs, in order.
    pub outputs: Vec<TransactionOutput>,
    /// The fee the spend pays out of its own inputs, for a spend that takes its change: what its
    /// inputs hold beyond its outputs and this fee comes back in one output at the account's
    /// address. `None` for a spend that makes no such output: what its outputs leave is the fee,
    /// or belongs to another part of the transaction.
    pub fee: Option<u64>,
}

impl<S: SigScheme> Spend<S> {
    /// A spend of `account` that `sigscheme` signs and leaves holding `next_state`. It keeps the
    /// account ([`AccountOperation::Keep`]), and has no path, no coins, no transfers, no outputs
    /// and no fee.
    pub fn new(account: &Live<Account>, sigscheme: &Live<S>, next_state: S) -> Self {
        Spend {
            account: account.clone(),
            account_operation: AccountOperation::Keep,
            path: vec![],
            sigscheme: sigscheme.clone(),
            next_state,
            coins: vec![],
            transfers: vec![],
            outputs: vec![],
            fee: None,
        }
    }

    /// The policies between the account and the sigscheme.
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

    /// The outputs the spend makes beside its successors and its token outputs.
    pub fn outputs(mut self, outputs: Vec<TransactionOutput>) -> Self {
        self.outputs = outputs;
        self
    }

    /// The spend paying `fee` sompi and taking its change: what its inputs hold beyond its outputs
    /// and `fee`, back at the account's address.
    pub fn fee(mut self, fee: u64) -> Self {
        self.fee = Some(fee);
        self
    }

    /// Every coin the spend spends, in input order: the account, the path, the signing controller,
    /// the coins at the account's address, then the token outputs the transfers spend.
    pub fn inputs(&self) -> Vec<&Coin> {
        let mut coins: Vec<&Coin> = vec![&self.account.coin];
        coins.extend(self.path.iter().map(|policy| &policy.coin));
        coins.push(&self.sigscheme.coin);
        coins.extend(&self.coins);
        for transfer in &self.transfers {
            coins.extend(transfer.inputs.iter().map(|input| &input.coin));
        }
        coins
    }

    /// The UTXO entries the spend spends, in input order ([`Spend::inputs`]).
    pub fn entries(&self) -> Vec<UtxoEntry> {
        self.inputs().into_iter().map(|coin| coin.utxo.clone()).collect()
    }

    /// The change of a spend that pays a fee ([`Spend::fee`]): one output at the account's address
    /// with what the spend's inputs hold beyond its outputs and the fee. `None` for a spend that
    /// pays no fee of its own, or leaves nothing. Refused if its inputs hold less.
    pub fn change_output(&self) -> Result<Option<TransactionOutput>> {
        let Some(fee) = self.fee else { return Ok(None) };
        // Every successor holds what its input held. What is left to count is what the spend takes,
        // its coins and token inputs and the account itself when it closes, and what it pays.
        let mut taken: Vec<u64> = self.coins.iter().map(|coin| coin.utxo.amount).collect();
        if self.account_operation == AccountOperation::Close {
            taken.push(self.account.coin.utxo.amount);
        }
        let mut paid: Vec<u64> = self.outputs.iter().map(|output| output.value).collect();
        for transfer in &self.transfers {
            taken.extend(transfer.inputs.iter().map(|input| input.coin.utxo.amount));
            paid.extend(transfer.outputs.iter().map(|output| output.value));
        }
        paid.push(fee);
        let taken = taken.into_iter().try_fold(0u64, u64::checked_add);
        let rest = taken.and_then(|taken| paid.into_iter().try_fold(taken, u64::checked_sub));
        match rest.ok_or(Error::InsufficientFunds)? {
            0 => Ok(None),
            rest => {
                let address = Address::try_new(self.account.id)?.script_public_key();
                Ok(Some(TransactionOutput::new(rest, address)))
            }
        }
    }

    /// The change after this spend confirms in `tx`: the coin at the account's address that holds
    /// [`Spend::change_output`], or `None` if the spend makes none.
    pub fn change(&self, tx: &Transaction) -> Result<Option<Coin>> {
        let Some(change) = self.change_output()? else { return Ok(None) };
        let made = tx.outputs.iter().rposition(|output| *output == change);
        let index = u32::try_from(made.ok_or(Error::MissingOutput)?)?;
        Ok(Some(Coin::from_output(tx, index)?))
    }

    /// The apps the spend runs: its sigscheme's, then the program of each token it moves.
    pub fn apps(&self) -> Result<Vec<&Artifact>> {
        let mut apps: Vec<&Artifact> = vec![S::app()?];
        apps.extend(self.transfers.iter().map(|transfer| &transfer.token.artifact));
        Ok(apps)
    }

    /// What the account holds after this spend, or `None` if the spend closes it
    /// ([`Live::next_account`]).
    pub fn next_account(&self) -> Result<Option<Account>> {
        self.account.next_account(self.account_operation)
    }

    /// The account and the signing controller after this spend confirms in `tx`, each found by its
    /// binding to the input that spends it. Refused if the spend closes the account.
    pub fn successors(&self, tx: &Transaction) -> Result<(Live<Account>, Live<S>)> {
        let next = self.next_account()?.ok_or(Error::Closed)?;
        let account = self.account.successor(&next, tx)?;
        Ok((account, self.sigscheme.successor(&self.next_state, tx)?))
    }

    /// Check the spend itself: the account and the signing controller are the live outputs they
    /// claim to be, the account names the first controller of the path, or the signing controller
    /// when there is no path, every policy carries its covenant ID, no controller stands twice,
    /// every policy that is asked about a change answers one, no policy is an account, every policy
    /// asks for the controller that stands after it on the path, neither the account nor a policy
    /// that is changed names the account, every coin is at the account's address, the token's own
    /// rules will accept each transfer, the spend's inputs hold its outputs and its fee, a spend
    /// that closes the account keeps neither change nor a token output for it, the signing
    /// controller's library accepts what it holds afterwards ([`crate::Controller::check`]), and
    /// the sigscheme has no objection of its own ([`SigScheme::check_spend`]). What a policy names,
    /// asks and answers is taken as its [`Policy`] says it.
    pub fn check(&self) -> Result<()> {
        self.account.check()?;
        let mut changed = self.changes_account()?;
        self.sigscheme.check()?;
        let mut seen = vec![self.account.id, self.sigscheme.id];
        for (at, policy) in self.path.iter().enumerate() {
            if policy.id == Hash::default() || policy.coin.utxo.covenant_id != Some(policy.id) {
                return Err(Error::WrongCovenant(policy.id));
            }
            if seen.contains(&policy.id) {
                return Err(Error::ControllerTwice(policy.id));
            }
            if changed && !policy.answers_change {
                return Err(Error::PolicyAnswersNoChange(at));
            }
            changed |= policy.changed;
            seen.push(policy.id);
        }
        let named = self.path.first().map_or(self.sigscheme.id, |policy| policy.id);
        if self.account.state.controller != named {
            return Err(Error::NotNamed(named));
        }
        self.check_no_other_account()?;
        self.check_way()?;
        self.check_names()?;
        Address::try_new(self.account.id)?.check_coins(&self.coins)?;
        Transfer::check_all(self.account.id, &self.transfers, !self.coins.is_empty())?;
        self.check_keeps_nothing_when_closing()?;
        self.next_state
            .check(self.sigscheme.id)
            .map_err(|error| Error::NextState(Box::new(error)))?;
        S::check_spend(self)
    }

    /// What the signing controller's key signs for this spend in the transaction `context`
    /// describes, after every check of the spend and of the transaction. `context` holds the spend
    /// ([`TxContextExt::spend`]).
    pub fn message(&self, context: &TxContext<'_>) -> Result<S::Message> {
        self.check()?;
        S::message(self, self.checked(&self.unsigned(context)?, &context.entries())?)
    }

    /// The transaction `context` describes without witnesses, compute budgets or storage mass: what
    /// the engine's signing hash covers.
    pub fn unsigned(&self, context: &TxContext<'_>) -> Result<Transaction> {
        context.unsigned(&self.apps()?)
    }

    /// Build the transaction `context` describes, which holds this spend with its signature in
    /// ([`TxContextExt::signature`]), over the apps the spend runs ([`TxContextExt::assemble`]).
    /// Refused while the witness is open ([`Error::Unsigned`]).
    pub fn assemble(&self, context: &TxContext<'_>) -> Result<Transaction> {
        context.assemble(&self.apps()?)
    }

    /// [`Spend::assemble`], and require what a node's mempool would: every script passes under its
    /// committed budget, mass is within limits, and the fee reaches the default relay floor. This
    /// is the library's own arithmetic, not a node's.
    pub fn assemble_relayable(&self, context: &TxContext<'_>) -> Result<Transaction> {
        let tx = self.assemble(context)?;
        tx.check_relay(&context.entries())?;
        Ok(tx)
    }

    /// The spend's own transaction, signed and built: the spend laid into an empty context
    /// ([`TxContextExt::spend`]), what `sign` returns for [`Spend::message`] put into the witness
    /// ([`TxContextExt::signature`]), and the transaction built as [`Spend::assemble_relayable`]
    /// builds it. `sign` is the key, or whatever reaches one.
    pub fn authorize(
        &self,
        sign: impl FnOnce(&S::Message) -> Result<S::Signature>,
    ) -> Result<Transaction> {
        let context = TxContext::new().spend(self)?;
        let signature = sign(&self.message(&context)?)?;
        self.assemble_relayable(&context.signature(self, &signature)?)
    }

    /// [`TxContextExt::spend`] of this spend on `context`.
    pub(crate) fn append<'a>(&self, mut context: TxContext<'a>) -> Result<TxContext<'a>> {
        self.check()?;
        let mut changed = self.changes_account()?;
        context = context.account(&self.account, self.account_operation)?;
        for policy in &self.path {
            let caller_ref = Self::caller_ref(context.inputs.len() - 1, changed)?;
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
        // The sigscheme's caller is the input before it, and a reference reaches that input.
        Self::caller_ref(context.inputs.len() - 1, changed)?;
        let index = u16::try_from(context.inputs.len())?;
        let sigscheme = &self.sigscheme.coin;
        // The witness is open until `attach` writes it.
        let open = EntryCall::new(S::ENTRY).try_args_with(|_, _| Err(Error::Unsigned));
        context = context
            .actor_input(
                S::ACTOR,
                self.sigscheme.state.values(),
                open,
                sigscheme.outpoint,
                sigscheme.utxo.clone(),
                0,
            )
            .actor_output(
                S::ACTOR,
                self.next_state.values(),
                CovenantBinding::new(index, self.sigscheme.id),
                sigscheme.utxo.amount,
            );
        for output in &self.outputs {
            context =
                context.output(output.script_public_key.clone(), output.covenant, output.value);
        }
        let coin = (!self.coins.is_empty()).then_some(context.inputs.len());
        for coin in &self.coins {
            context = context.coin(self.account.id, coin)?;
        }
        for transfer in &self.transfers {
            context = transfer.append(context, self.account.id, coin)?;
        }
        match self.change_output()? {
            Some(change) => Ok(context.output(change.script_public_key, None, change.value)),
            None => Ok(context),
        }
    }

    /// [`TxContextExt::signature`] of this spend on `context`.
    pub(crate) fn attach<'a>(
        &self,
        mut context: TxContext<'a>,
        signature: &S::Signature,
    ) -> Result<TxContext<'a>> {
        let outpoint = self.sigscheme.coin.outpoint;
        let laid_in =
            context.inputs.iter_mut().enumerate().find_map(|(index, input)| match input {
                ContextInput::Actor(actor) | ContextInput::UnboundActor(actor)
                    if actor.outpoint == outpoint =>
                {
                    Some((index, actor))
                }
                _ => None,
            });
        let (index, actor) = laid_in.ok_or(Error::NotSpent(outpoint))?;
        // The sigscheme's caller is the input before it: the account, or the last policy.
        let caller = index.checked_sub(1).ok_or(Error::CallerRefRange)?;
        let changed = self.changes_account()? || self.path.iter().any(|policy| policy.changed);
        let mut arguments = args![Self::caller_ref(caller, changed)?.number()];
        arguments.extend(S::arguments(self, signature)?);
        actor.entry.args = EntryArgs::Static(arguments);
        Ok(context)
    }

    /// Whether the spend changes the account ([`Account::is_changed_by`]). Refused as
    /// [`Spend::next_account`] is.
    fn changes_account(&self) -> Result<bool> {
        self.next_account()?;
        Ok(self.account.state.is_changed_by(self.account_operation))
    }

    /// The reference to the input `caller` as the caller of the controller laid in after it,
    /// changed if `changed`: the account is changed, or a policy before that controller is.
    fn caller_ref(caller: usize, changed: bool) -> Result<CallerRef> {
        u16::try_from(caller)
            .ok()
            .and_then(|index| CallerRef::new(index, changed))
            .ok_or(Error::CallerRefRange)
    }

    /// No policy is an account: an account among the inputs is signed for only when the caller
    /// names it as the spend's account. An input is an account if it holds the account script
    /// naming a controller of the spend, and an account that names none can never be spent in it.
    fn check_no_other_account(&self) -> Result<()> {
        let mut accounts = Vec::new();
        for coin in self.inputs() {
            if let Some(id) = coin.utxo.covenant_id {
                accounts.push(Account::try_new(id)?.script_public_key());
            }
        }
        for (at, policy) in self.path.iter().enumerate() {
            if accounts.contains(&policy.coin.utxo.script_public_key) {
                return Err(Error::PolicyIsAccount(at));
            }
        }
        Ok(())
    }

    /// The path runs as the account's way to the signing controller does: each policy asks for the
    /// controller that stands after it ([`Policy::asks_for`]), and the last one for the signing
    /// controller. Only the last policy may leave what it asks for unsaid.
    fn check_way(&self) -> Result<()> {
        for (at, policy) in self.path.iter().enumerate() {
            let follows = self.path.get(at + 1).map_or(self.sigscheme.id, |next| next.id);
            if policy.asks_for.map_or(at + 1 < self.path.len(), |asked| asked != follows) {
                return Err(Error::PolicyAsksElsewhere(at));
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
                return Err(Error::PolicyNamesAccount(at));
            }
        }
        Ok(())
    }

    /// The spend's inputs hold its outputs and its fee, and a spend that closes the account keeps
    /// nothing for it: neither its change, at an address where nothing is released afterwards, nor
    /// a token output that names the account, which nothing moves once the account is closed.
    fn check_keeps_nothing_when_closing(&self) -> Result<()> {
        let change = self.change_output()?;
        if self.account_operation != AccountOperation::Close {
            return Ok(());
        }
        if change.is_some() {
            return Err(Error::ChangeKeptForClosed);
        }
        for transfer in &self.transfers {
            if transfer.keeps_for(self.account.id)? {
                return Err(Error::TokenKeptForClosed);
            }
        }
        Ok(())
    }

    /// Check the transaction `tx`, which spends `entries` in input order, for the spend in it:
    ///
    /// - it spends every input of the spend once, and its covenant bindings are what the engine
    ///   accepts;
    /// - the controller the account names is among the inputs, and the account comes back as one
    ///   output bound to it ([`Live::check_continued`]), or closes ([`Live::check_closed`]), and
    ///   each policy comes back as one output bound to it ([`Policy::check_laid_in`]);
    /// - no other input belongs to a covenant or is a coin at the account's address: the signature
    ///   covers the whole transaction, and either would move under it;
    /// - the outputs that continue a lineage of the spend are the successors and token outputs the
    ///   spend makes, those of each transfer in their order;
    /// - no output pays to a script that no transaction can spend: one the script engine's
    ///   `is_unspendable` names, the address of account ID zero ([`Address::default`]), which no
    ///   account has, or the address of the account itself when the spend closes it.
    fn check_transaction(&self, tx: &Transaction, entries: &[UtxoEntry]) -> Result<()> {
        tx.check_entries(entries)?;
        let spent = self.inputs();
        for coin in &spent {
            tx.input_index(&coin.outpoint)?;
        }
        CovenantsContext::from_tx(&PopulatedTransaction::new(tx, entries.to_vec()))
            .map_err(|error| Error::Engine(error.into()))?;
        if self.account_operation == AccountOperation::Close {
            let index = tx.input_index(&self.account.coin.outpoint)?;
            self.account.check_closed(tx, entries, index)?;
        } else {
            Live::check_continued(tx, entries, &[&self.account])?;
        }
        for policy in &self.path {
            policy.check_laid_in(tx, tx.input_index(&policy.coin.outpoint)?)?;
        }
        self.check_other_inputs(tx, entries, &spent)?;
        self.check_made(tx, &spent)?;

        let nobody = Address::default().script_public_key();
        let closed = (self.account_operation == AccountOperation::Close)
            .then_some(Address::try_new(self.account.id)?.script_public_key());
        for output in &tx.outputs {
            let burnt = output.script_public_key.version() == 0
                && is_unspendable::<PopulatedTransaction<'_>, SigHashReusedValuesUnsync>(
                    output.script_public_key.script(),
                );
            let paid_to = &output.script_public_key;
            if burnt || *paid_to == nobody || closed.as_ref() == Some(paid_to) {
                return Err(Error::UnspendableOutput);
            }
        }
        Ok(())
    }

    /// No input of `tx` but those of the spend (`spent`) belongs to a covenant or is a coin at the
    /// account's address.
    fn check_other_inputs(
        &self,
        tx: &Transaction,
        entries: &[UtxoEntry],
        spent: &[&Coin],
    ) -> Result<()> {
        let address = Address::try_new(self.account.id)?.script_public_key();
        for (index, (input, entry)) in tx.inputs.iter().zip(entries).enumerate() {
            if spent.iter().any(|coin| coin.outpoint == input.previous_outpoint) {
                continue;
            }
            if entry.covenant_id.is_some() {
                return Err(Error::ForeignCovenant(index));
            }
            if entry.script_public_key == address {
                return Err(Error::UntakenCoin(index));
            }
        }
        Ok(())
    }

    /// The outputs of `tx` that continue a lineage of the spend's inputs (`spent`) are exactly the
    /// ones the spend makes, wherever they stand, and those of each transfer keep their order.
    fn check_made(&self, tx: &Transaction, spent: &[&Coin]) -> Result<()> {
        let mut made = Vec::new();
        if let Some(next) = self.next_account()? {
            let index = tx.input_index(&self.account.coin.outpoint)?;
            made.push(self.account.successor_output(&next, index)?);
        }
        for policy in &self.path {
            made.push(policy.successor_output(tx.input_index(&policy.coin.outpoint)?)?);
        }
        let sigscheme = tx.input_index(&self.sigscheme.coin.outpoint)?;
        let script = self.next_state.script_public_key()?;
        made.push(self.sigscheme.coin.successor_output(script, self.sigscheme.id, sigscheme)?);
        let mut transfers = Vec::new();
        for transfer in &self.transfers {
            let outputs = transfer.created(tx.input_index(&transfer.inputs[0].coin.outpoint)?)?;
            transfers.push(made.len()..made.len() + outputs.len());
            made.extend(outputs);
        }

        let mut places: Vec<usize> = Vec::with_capacity(made.len());
        for output in &made {
            let place = (0..tx.outputs.len())
                .find(|at| tx.outputs[*at] == *output && !places.contains(at))
                .ok_or(Error::MissingOutput)?;
            places.push(place);
        }
        let continues = |output: &&TransactionOutput| {
            let lineage = output.covenant.map(|binding| binding.covenant_id);
            lineage.is_some() && spent.iter().any(|coin| coin.utxo.covenant_id == lineage)
        };
        if tx.outputs.iter().filter(continues).count() != made.len() {
            return Err(Error::ForeignSuccessor);
        }
        if transfers.into_iter().any(|range| !places[range].is_sorted()) {
            return Err(Error::TransferOrder);
        }
        Ok(())
    }

    /// Every check of the transaction `tx`, which holds no witness yet and spends `entries` in
    /// input order, then the engine's signing hash of the signing controller's input in it, hash
    /// type "all": what a signature over this spend covers.
    fn checked(&self, tx: &Transaction, entries: &[UtxoEntry]) -> Result<Word> {
        self.check_transaction(tx, entries)?;
        tx.fee(entries)?;
        tx.signing_hash(entries, tx.input_index(&self.sigscheme.coin.outpoint)?)
    }
}
