//! What one signature of a sigscheme authorizes in a transaction: the spend every signing library
//! of this workspace shares.
//!
//! A [`Spend`] is started from the account ([`AccountCoinExt::spend`]) with the sigscheme that
//! signs and what that sigscheme holds afterwards. The caller adds the policies between the account
//! and the sigscheme, the repair switch, the coins and the token transfers. [`Spend::append`] lays
//! the spend into an Argent [`TxContext`], before, between or after whatever else the transaction
//! holds, with the function that signs. [`Kit::assemble`] or [`Kit::prove`] builds the transaction,
//! and the spend signs while it is built: every check of the library runs on that transaction, and
//! only then is the signing function called with what the sigscheme's key signs. A signing library
//! signs only a transaction in which every covenant among the inputs is one the spend spends.
//! [`Spend::message`] gives the same message beforehand, for a signer that wants to see it first.
//!
//! What differs from one sigscheme to another is small, and is the [`SigScheme`] trait: what its
//! key signs, given the engine's signing hash of its input, the arguments of its witness, and what
//! it refuses beyond the checks here.

use argent_runtime::{ArgValue, EntryArgs, EntryCall, TxContext};
use kaa_core_account::{Account, Address};
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh, Policy, Result, TransactionExt, Word};
use kaspa_consensus_core::{
    Hash,
    hashing::sighash::SigHashReusedValuesUnsync,
    tx::{
        CovenantBinding, MutableTransaction, PopulatedTransaction, Transaction, TransactionOutput,
        UtxoEntry,
    },
};
use kaspa_txscript::{covenants::CovenantsContext, is_unspendable};

use crate::{AccountCoinExt, Kit, SigScheme, kcc20::Transfer};

/// What one signature authorizes: the account, the controllers between it and the one that signs,
/// the controller that signs, and what the spend takes at the account's address: coins, and token
/// transfers.
///
/// [`Spend::append`] lays the inputs out in this order: the account, the path, the signing
/// controller, the coins and then the token outputs. So the controller the account names stands
/// right after it. A spend that changes a policy of the path puts every later policy that comes
/// back as it was in front of the account instead, in the order of the path. Each successor is
/// appended as an output when its input is, bound to that input. A successor is found by its
/// binding wherever it stands, so the caller may move the outputs, but those of one token transfer
/// keep their order: the token's leader checks them in order.
///
/// The signature covers the whole transaction. So the spend refuses to sign in a transaction with
/// an input of a covenant it does not spend, or a coin at the account's address that it does not
/// take: under the signature, either would move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spend<S: SigScheme> {
    /// The account the spend spends.
    pub account: AccountCoin,
    /// The controllers between the account and the one that signs. The account names the first,
    /// each is meant to name the next, and the last to name `signer`. Empty when the account names
    /// `signer` itself.
    ///
    /// The account's script puts the first right after the account. A later policy that comes back
    /// as it was may require that the input right before it comes back with the script it had, as
    /// the spend path of kaa-examples-policy-recovery does. In a spend that changes no policy
    /// every input before it does. In one that changes a policy, every such policy stands in
    /// front of the account, first or right after another such policy.
    ///
    /// The library of the sigscheme does not know their scripts. The crate of each makes its
    /// policy, and says what the policy asks for and names ([`Policy::asks_for`],
    /// [`Policy::names`]) as far as it knows: the spend reads that, and whether a policy comes
    /// back as it was (see `repair`). A policy's script passes wherever the output it names is
    /// among the inputs, whether or not the account leads to it.
    pub path: Vec<Policy>,
    /// Whether a policy may come back under another script than it has. A policy that comes back
    /// as it was leaves its controller exactly as the transaction found it, so a spend without
    /// this changes no controller but the one that signs, and the account only as
    /// `next_controller` says. A policy that changes what its controller holds is a repair, of
    /// this account's controller or of somebody else's that names `signer`, and the key signs
    /// for it only when the spend says so.
    pub repair: bool,
    /// The controller that signs.
    pub signer: S,
    /// What the signing controller holds afterwards.
    pub next: S::State,
    /// The controller the account names afterwards. `None` leaves the account as it is. Whether
    /// another one is allowed is up to the path: the signature covers the account's successor
    /// either way.
    pub next_controller: Option<Hash>,
    /// Whether the spend closes the account: it names zero next, is spent for the last time and
    /// does not come back. Its value goes wherever the signature sends it, like everything else
    /// the spend takes. The account then has no successor. Coins paid to its address
    /// afterwards, and tokens it still holds, are released by nothing.
    pub close: bool,
    /// The account's coins at its address, each with sequence zero.
    pub coins: Vec<Coin>,
    /// KCC-20 transfers of tokens the account holds, at most one per token.
    pub transfers: Vec<Transfer>,
}

impl<S: SigScheme> Spend<S> {
    /// A spend of `account` that `signer` signs and leaves holding `next`, with no path, no coins
    /// and no transfers. [`AccountCoinExt::spend`] starts the same.
    pub fn new(account: AccountCoin, signer: S, next: S::State) -> Self {
        Self {
            account,
            path: vec![],
            repair: false,
            signer,
            next,
            next_controller: None,
            close: false,
            coins: vec![],
            transfers: vec![],
        }
    }

    /// The policies between the account and the signer.
    pub fn path(mut self, path: Vec<Policy>) -> Self {
        self.path = path;
        self
    }

    /// Whether a policy may come back changed.
    pub fn repair(mut self, repair: bool) -> Self {
        self.repair = repair;
        self
    }

    /// The controller the account names afterwards, if it changes.
    pub fn next_controller(mut self, next_controller: Option<Hash>) -> Self {
        self.next_controller = next_controller;
        self
    }

    /// Whether the spend closes the account.
    pub fn close(mut self, close: bool) -> Self {
        self.close = close;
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

    // -----------------------------------------------------------------------
    // What the spend holds
    // -----------------------------------------------------------------------

    /// Whether policy `at` of the path stands in front of the account: in a spend that changes a
    /// policy, every policy after the first that comes back as it was.
    fn leads(&self, at: usize, policy: &Policy) -> bool {
        at > 0 && !policy.changed() && self.path.iter().any(Policy::changed)
    }

    /// What stands before the signing controller, in input order: the policies in front of the
    /// account, the account, the other policies. A policy is given by its place in the path, the
    /// account by `None`.
    fn laid_out(&self) -> Vec<Option<usize>> {
        let (front, behind): (Vec<usize>, Vec<usize>) =
            (0..self.path.len()).partition(|at| self.leads(*at, &self.path[*at]));
        front.into_iter().map(Some).chain([None]).chain(behind.into_iter().map(Some)).collect()
    }

    /// Every coin the spend spends, in the order [`Spend::append`] lays them in: what stands before
    /// the signing controller, the signing controller, the coins at the account's address, then the
    /// token outputs the transfers spend.
    pub fn inputs(&self) -> Vec<&Coin> {
        let mut coins: Vec<&Coin> = self
            .laid_out()
            .into_iter()
            .map(|part| match part {
                None => &self.account.coin,
                Some(at) => &self.path[at].coin,
            })
            .collect();
        coins.push(self.signer.coin());
        coins.extend(&self.coins);
        coins.extend(
            self.transfers.iter().flat_map(|transfer| &transfer.inputs).map(|input| &input.coin),
        );
        coins
    }

    /// What the account holds after this spend. Refused for a spend that closes it: it holds
    /// nothing afterwards.
    pub fn next_account(&self) -> Result<Account> {
        if self.close {
            return Err("the spend closes the account: it holds nothing afterwards".into());
        }
        match self.next_controller {
            Some(controller) => self.account.next_account(controller),
            None => Ok(self.account.account),
        }
    }

    /// The account and the signing controller after this spend confirms in `tx`, each found by its
    /// binding to the input that spends it, wherever it stands. Refused for a spend that closes the
    /// account. A policy's successor is bound to its input as well: [`Policy::successor`] finds it.
    pub fn successors(&self, tx: &Transaction) -> Result<(AccountCoin, S)> {
        let account = tx.input_index(&self.account.coin.outpoint)?;
        let signer = tx.input_index(&self.signer.coin().outpoint)?;
        Ok((
            self.account.successor(&self.next_account()?, tx, account)?,
            self.signer.successor(&self.next, tx, signer)?,
        ))
    }

    // -----------------------------------------------------------------------
    // Checks
    // -----------------------------------------------------------------------

    /// Check what a signer must know of the spend itself before it uses a key: the account and the
    /// signing controller are the live outputs they claim to be, the account names the first
    /// controller of the path, or the signing controller when there is no path, every policy
    /// carries its covenant ID, no controller stands twice, a policy that comes back changed is
    /// signed for only in a spend that says it is a repair, no policy is an account, every policy
    /// is on the account's way to the signing controller, neither the account nor a policy that
    /// changes names the account, every coin is at the account's address, the token's own rules
    /// will accept each transfer, and the sigscheme has no objection of its own
    /// ([`SigScheme::check_spend`]). Signing adds the checks of the transaction the spend stands
    /// in.
    ///
    /// The scripts enforce part of this. The rest are mistakes a caller can make that the scripts
    /// accept: the repair switch, an account the caller did not name, a policy off the account's
    /// way, a name. Checking here gives a signer a reason instead of a failed execution, or instead
    /// of a signature over more than it meant to sign.
    ///
    /// What a policy names and asks for is known here only as far as the policy's library says it
    /// ([`Policy::asks_for`], [`Policy::names`]). The policy's own script refuses a transaction
    /// without the output it asks for, and [`Kit::assemble`] runs it.
    pub fn check(&self, kit: &Kit<'_>) -> Result<()> {
        self.account.check()?;
        self.check_close()?;
        self.signer.check(kit)?;
        let mut seen = vec![self.account.id, self.signer.id()];
        for policy in &self.path {
            if policy.id == Hash::default() || policy.coin.utxo.covenant_id != Some(policy.id) {
                return Err("a policy of the path does not carry its covenant ID".into());
            }
            if seen.contains(&policy.id) {
                return Err("a controller stands in the transaction once".into());
            }
            if policy.changed() && !self.repair {
                return Err(
                    "a policy comes back changed, and the spend does not say it is a repair".into(),
                );
            }
            seen.push(policy.id);
        }
        let named = self.path.first().map_or(self.signer.id(), |policy| policy.id);
        if self.account.account.controller != named {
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
        S::check_spend(self, kit)
    }

    /// A spend that closes the account names no controller for it, and takes no path whose first
    /// policy keeps the account: that policy's script asks that the account come back as it was.
    /// Without a close, the account comes back naming a controller it may name.
    fn check_close(&self) -> Result<()> {
        if !self.close {
            return self.next_account().map(|_| ());
        }
        if self.next_controller.is_some() {
            return Err("a spend that closes the account names no controller for it".into());
        }
        if self.path.first().is_some_and(|policy| policy.holds_input_before) {
            return Err("the policy the account names keeps the account as it was, and this path cannot close it".into());
        }
        Ok(())
    }

    /// No policy is an account: an account among the inputs is signed for only when the caller
    /// names it as the spend's account. An input is an account if it holds the account script
    /// naming a controller of the spend, and an account that names none can never be spent in it.
    fn check_no_other_account(&self, kit: &Kit<'_>) -> Result<()> {
        let controllers: Vec<Hash> =
            self.inputs().iter().filter_map(|coin| coin.utxo.covenant_id).collect();
        let scripts = controllers
            .iter()
            .map(|id| Ok(kit.framework.account(*id)?.script_public_key()))
            .collect::<Result<Vec<_>>>()?;
        for (at, policy) in self.path.iter().enumerate() {
            if scripts.contains(&policy.coin.utxo.script_public_key) {
                return Err(format!(
                    "policy {at} of the path is an account, and the spend does not name it"
                )
                .into());
            }
        }
        Ok(())
    }

    /// Every policy is on the account's way to the signing controller: from the controller the
    /// account names, each policy leads to the one it asks for ([`Policy::asks_for`]), and the way
    /// ends at the signing controller or at a policy whose library does not say what it asks for. A
    /// policy that asks for a controller the spend does not hold is refused, and so is a policy the
    /// way does not pass: it would change a controller the account does not lead to.
    fn check_way(&self) -> Result<()> {
        let mut reached = vec![false; self.path.len()];
        let mut at =
            self.path.iter().position(|policy| policy.id == self.account.account.controller);
        let mut walked = 0;
        while let Some(here) = at {
            if walked > self.path.len() {
                return Err(
                    "the way from the account to the signing controller goes round in a circle"
                        .into(),
                );
            }
            walked += 1;
            reached[here] = true;
            let Some(next) = self.path[here].asks_for else { break };
            if next == self.signer.id() {
                break;
            }
            at = self.path.iter().position(|policy| policy.id == next);
            if at.is_none() {
                return Err(format!(
                    "policy {here} of the path asks for a controller this spend does not hold"
                )
                .into());
            }
        }
        if let Some(at) = reached.iter().position(|reached| !reached) {
            return Err(format!(
                "policy {at} of the path is not on the account's way to the signing controller"
            )
            .into());
        }
        Ok(())
    }

    /// No policy that comes back changed names the account ([`Policy::names`]). A controller that
    /// names the account it serves asks for that account where it asks for a controller, and the
    /// account is always among the inputs when it is spent: the path that names it is open to
    /// anybody. That the account does not come back naming itself is [`Spend::next_account`]'s to
    /// refuse.
    fn check_names(&self) -> Result<()> {
        for (at, policy) in self.path.iter().enumerate() {
            if policy.changed() && policy.names.contains(&self.account.id) {
                return Err(format!("policy {at} of the path comes back naming the account").into());
            }
        }
        Ok(())
    }

    /// Check the transaction `tx`, which spends `entries` in input order, before anything is signed
    /// for the spend in it:
    ///
    /// - it spends every input of the spend once, and its covenant bindings are what the engine
    ///   accepts;
    /// - the account is followed by the controller it names and comes back as one output bound to
    ///   it ([`AccountCoin::check_paired`]), or closes ([`AccountCoin::check_closed`]), and each
    ///   policy stands where its script asks ([`Policy::check_laid_in`]);
    /// - no other input belongs to a covenant or is a coin at the account's address: the signature
    ///   covers the whole transaction, and either would move under it;
    /// - the outputs that continue a lineage of the spend are the successors and token outputs the
    ///   spend makes, those of each transfer in their order;
    /// - no output pays to a script that no transaction can spend: one the script engine's
    ///   `is_unspendable` names, or the standard address of account ID zero ([`Address::default`]),
    ///   which no account has.
    ///
    /// The engine and the scripts refuse much of this anyway; this gives a reason instead.
    fn check_transaction(
        &self,
        kit: &Kit<'_>,
        tx: &Transaction,
        entries: &[UtxoEntry],
    ) -> Result<()> {
        let spent = self.inputs();
        for coin in &spent {
            tx.input_index(&coin.outpoint)?;
        }
        CovenantsContext::from_tx(&PopulatedTransaction::new(tx, entries.to_vec())).map_err(
            |error| format!("the engine refuses the covenant bindings of the outputs: {error}"),
        )?;
        match self.close {
            true => {
                let index = tx.input_index(&self.account.coin.outpoint)?;
                self.account.check_closed(tx, entries, index)?;
            }
            false => {
                AccountCoin::check_paired(tx, entries, &[&self.account])?;
            }
        }
        for policy in &self.path {
            policy.check_laid_in(tx, entries, tx.input_index(&policy.coin.outpoint)?)?;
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
                return Err(format!("input {index} belongs to a covenant the spend does not spend, and the signature would move it").into());
            }
            if entry.script_public_key == address {
                return Err(format!("input {index} is a coin at the account's address, and the spend does not take it").into());
            }
        }
        Ok(())
    }

    /// The outputs of `tx` that continue a lineage of the spend's inputs (`spent`) are exactly the
    /// ones the spend makes, wherever they stand, and those of each transfer keep their order.
    fn check_made(&self, kit: &Kit<'_>, tx: &Transaction, spent: &[&Coin]) -> Result<()> {
        let mut made = Vec::new();
        if !self.close {
            let index = tx.input_index(&self.account.coin.outpoint)?;
            made.push(self.account.successor_output(&self.next_account()?, index));
        }
        for policy in &self.path {
            made.push(policy.successor_output(tx.input_index(&policy.coin.outpoint)?));
        }
        let signer = tx.input_index(&self.signer.coin().outpoint)?;
        made.push(TransactionOutput {
            value: self.signer.coin().utxo.amount,
            script_public_key: S::script(kit, &self.next)?,
            covenant: Some(CovenantBinding::new(u16::try_from(signer)?, self.signer.id())),
        });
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
        let lineages: Vec<Hash> = spent.iter().filter_map(|coin| coin.utxo.covenant_id).collect();
        let continuing = tx
            .outputs
            .iter()
            .filter(|output| {
                output.covenant.is_some_and(|binding| lineages.contains(&binding.covenant_id))
            })
            .count();
        if continuing != made.len() {
            return Err("an output continues the lineage of an input of the spend, and the spend does not make it".into());
        }
        if transfers.into_iter().any(|range| !places[range].is_sorted()) {
            return Err("the order of the outputs changes the order of a token transfer's outputs, which its leader checks in order".into());
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // The transaction
    // -----------------------------------------------------------------------

    /// Append the spend to `context`, after [`Spend::check`]: its inputs as the next inputs, in the
    /// order the type describes, each with sequence zero, and the outputs it makes as the next
    /// outputs.
    ///
    /// The spend signs when the context is built ([`Kit::assemble`], [`Kit::prove`]): every check
    /// of the transaction runs on the one being built, and only then is `sign` called with what the
    /// signing controller's key signs. So no signature is made for a transaction the spend refuses,
    /// and a build that fails for a check gives that check's reason. A signer that holds its key
    /// passes its sigscheme's signing function. One whose signature is made elsewhere takes
    /// [`Spend::message`] of the finished context first and passes a function that returns that
    /// signature.
    pub fn append<'a>(
        &self,
        mut context: TxContext<'a>,
        kit: &'a Kit<'_>,
        sign: impl Fn(&S::Message) -> Result<S::Signature> + 'a,
    ) -> Result<TxContext<'a>>
    where
        Self: 'a,
    {
        self.check(kit)?;
        for part in self.laid_out() {
            context = match part {
                None if self.close => self.account.enter_closing(context),
                None => self.account.enter(context, &self.next_account()?)?,
                Some(at) => {
                    let policy = &self.path[at];
                    let successor = policy.successor_output(context.inputs.len());
                    context
                        .input(
                            policy.coin.outpoint,
                            policy.coin.utxo.clone(),
                            policy.unlock.clone(),
                            0,
                        )
                        .output(successor.script_public_key, successor.covenant, successor.value)
                }
            };
        }
        let index = u16::try_from(context.inputs.len())?;
        let signer = self.signer.coin();
        let spend = self.clone();
        let call = EntryCall {
            name: S::ENTRY.into(),
            // The runtime calls this with the transaction it builds, before any witness is in it.
            args: EntryArgs::WithTransaction(Box::new(move |unsigned, _| {
                spend.signed(kit, unsigned, &sign).map_err(|error| error.to_string().into())
            })),
        };
        context = context
            .actor_input(
                S::ACTOR,
                S::artifact(self.signer.state()),
                call,
                signer.outpoint,
                signer.utxo.clone(),
                0,
            )
            .actor_output(
                S::ACTOR,
                S::artifact(&self.next),
                CovenantBinding::new(index, self.signer.id()),
                signer.utxo.amount,
            );
        let coin = (!self.coins.is_empty()).then_some(context.inputs.len());
        for coin in &self.coins {
            context = kit.address_input(context, self.account.id, coin)?;
        }
        for transfer in &self.transfers {
            context = transfer.append(context, kit, self.account.id, coin)?;
        }
        Ok(context)
    }

    /// Every check of the transaction `unsigned`, which holds no witness yet, then the engine's
    /// signing hash of the signing controller's input in it, hash type "all": what a signature over
    /// this spend covers.
    fn checked(&self, kit: &Kit<'_>, unsigned: &MutableTransaction<Transaction>) -> Result<Word> {
        let entries = unsigned
            .entries
            .iter()
            .map(|entry| entry.clone().ok_or("an input of the transaction has no UTXO entry"))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let tx = &unsigned.tx;
        self.check_transaction(kit, tx, &entries)?;
        tx.fee(&entries)?;
        tx.signing_hash(&entries, tx.input_index(&self.signer.coin().outpoint)?)
    }

    /// The arguments of the signing controller's witness in the transaction `unsigned`: every check
    /// of that transaction, then the signature `sign` makes over what the key signs.
    fn signed(
        &self,
        kit: &Kit<'_>,
        unsigned: &MutableTransaction<Transaction>,
        sign: &impl Fn(&S::Message) -> Result<S::Signature>,
    ) -> Result<Vec<ArgValue>> {
        let m = self.checked(kit, unsigned)?;
        let signature = sign(&S::message(self, m)?)?;
        S::arguments(self, &unsigned.tx, &signature, m)
    }

    /// What the signing controller's key signs for this spend in the transaction `context`
    /// describes, after every check of the spend and of the transaction: what the signing function
    /// of [`Spend::append`] is called with when that context is built.
    pub fn message(&self, kit: &Kit<'_>, context: &TxContext<'_>) -> Result<S::Message> {
        self.check(kit)?;
        S::message(self, self.checked(kit, &kit.build_unsigned(context)?)?)
    }
}
