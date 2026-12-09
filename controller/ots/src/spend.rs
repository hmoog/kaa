//! One transaction of an account, signed by a one-time-signature
//! controller: a payment, or whatever else the controllers between the
//! account and this one let its key do.

use argent_runtime::{EntryCall, TxContext, args};
use kaa_account::{
    Account, AccountState, Coin, Output, Result, Step, Word, check_paired,
    kcc20::{self, Transfer},
    vm::{Measurement, commit_storage_mass},
};
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{CovenantBinding, Transaction, TransactionInput, TransactionOutput, UtxoEntry},
};
use kaspa_ots_chain::ots::Signature;
use serde::{Deserialize, Serialize};

use crate::{
    message::{MessageError, SpendMessage, fee, helper_signature, signing_hash},
    scripts::{OTS_CONTROLLER, OtsController, OtsKit, OtsState},
};

/// One spend: the account, the controllers between it and the one that
/// signs, the controller that signs, what the account gives up, and every
/// output after the successors.
///
/// The inputs are, in this order: the account, the path, the signing
/// controller, the assets and then the token outputs. So the account is
/// input 0 and the controller it names input 1. A spend that changes a
/// step of the path puts every later step that comes back as it was in
/// front of the account instead, from input 0 on, in the order of the
/// path. Every successor stands at the output with the index of its
/// input.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spend {
    pub account: Account,
    /// The controllers between the account and the one that signs. The
    /// account names the first, each is meant to name the next, and the
    /// last to name `signer`. Empty when the account names `signer`
    /// itself.
    ///
    /// The account's script puts the first right after the account. A
    /// later step that comes back as it was may require that the input
    /// right before it comes back with the script it had, as the spend
    /// path of kaa-controller-recoverable does. In a spend that changes no
    /// step every input before it does. In one that changes a step, every
    /// such step stands in front of the account, at input 0 or right
    /// after another such step. [`Spend::step_indexes`] says where each
    /// one stands.
    ///
    /// This crate does not know their types, so it cannot read what a
    /// step names. The crate of each makes its step. A step's script
    /// passes wherever the output it names is among the inputs, whether
    /// or not the account leads to it. What this crate can read is
    /// whether a step comes back as it was: see `repair`.
    #[serde(default)]
    pub path: Vec<Step>,
    /// Whether a step may come back under another script than it has. A
    /// step that comes back as it was leaves its controller exactly as
    /// the transaction found it, so a spend without this changes no
    /// controller but the one that signs, and the account only as
    /// `next_controller` says. A step that changes what its controller
    /// holds is a repair, of this account's controller or of somebody
    /// else's that names `signer`, and the key signs for it only when
    /// the spend says so.
    #[serde(default)]
    pub repair: bool,
    /// The controller that signs.
    pub signer: OtsController,
    /// The controller the account names afterwards. `None` leaves the
    /// account as it is. Whether another one is allowed is up to the path:
    /// the signature covers the account's successor either way.
    #[serde(default)]
    pub next_controller: Option<Hash>,
    /// The guard the signing controller holds afterwards: the commitment
    /// to the key that signs next, or the head of a fresh chain when this
    /// signature uses a chain's last key. The wallet chooses it.
    pub previous: Word,
    /// The inputs after the signing controller, in order. The account's
    /// KAS assets, each with sequence zero.
    pub assets: Vec<Coin>,
    /// The outputs after the signing controller's successor, in order.
    pub outputs: Vec<Output>,
    /// KCC-20 transfers of tokens the account holds, at most one per token.
    /// Their inputs follow the assets and their outputs follow `outputs`,
    /// and the signature covers them like every other input and output.
    #[serde(default)]
    pub transfers: Vec<Transfer>,
    pub lock_time: u64,
}

/// Whether `account_input`, the index a one-time-signature controller's
/// witness carries, points at `account` in `tx`. The script reads the
/// account ID at that input and the signature covers it, so a wrong index
/// fails there. A transaction laid out by hand, such as one with several
/// accounts, checks it here first. [`Spend`] does for every spend.
pub fn check_account_input(tx: &Transaction, account: &Account, account_input: usize) -> Result<()> {
    if tx.inputs.get(account_input).map(|input| input.previous_outpoint) != Some(account.coin.outpoint) {
        return Err(format!("the witness points at input {account_input}, and the account it acts for is not there").into());
    }
    Ok(())
}

impl Spend {
    /// Whether step `at` of the path stands in front of the account: in a
    /// spend that changes a step, every step after the first that comes
    /// back as it was.
    fn leads(&self, at: usize, step: &Step) -> bool {
        at > 0 && !step.changed() && self.path.iter().any(Step::changed)
    }

    /// Where the account stands, and its successor: behind the steps that
    /// stand in front of it. Input 0 unless the spend changes a step and
    /// has a later step that comes back as it was: a repair through a
    /// lower level.
    pub fn account_index(&self) -> usize {
        self.path.iter().enumerate().filter(|(at, step)| self.leads(*at, step)).count()
    }

    /// Where each step of the path stands, and its successor, in the order
    /// of the path. The steps in front of the account stand from input 0
    /// on, the others from the input right after the account on, each
    /// group in the order of the path.
    pub fn step_indexes(&self) -> Vec<usize> {
        let (mut front, mut behind) = (0, self.account_index() + 1);
        let next = |slot: &mut usize| {
            *slot += 1;
            *slot - 1
        };
        self.path
            .iter()
            .enumerate()
            .map(|(at, step)| if self.leads(at, step) { next(&mut front) } else { next(&mut behind) })
            .collect()
    }

    /// The steps in the order the transaction spends them, each with its
    /// input index.
    fn laid_out(&self) -> Vec<(usize, &Step)> {
        let mut steps: Vec<(usize, &Step)> = self.step_indexes().into_iter().zip(&self.path).collect();
        steps.sort_by_key(|(index, _)| *index);
        steps
    }

    /// Where the signing controller stands, and its successor: behind the
    /// account and every step.
    pub fn signer_index(&self) -> usize {
        self.path.len() + 1
    }

    /// The first input and the first output after the account, the path
    /// and the signing controller.
    pub fn first_free(&self) -> usize {
        self.signer_index() + 1
    }

    /// What the account holds after this spend.
    pub fn account_next(&self) -> Result<AccountState> {
        self.account.next(self.next_controller)
    }

    /// What the signing controller holds after this spend.
    pub fn signer_next(&self) -> OtsState {
        OtsState { guard: self.previous }
    }

    /// The account and the signing controller after this spend confirms in
    /// `tx`. The successor of step `i` of the path is the output with index
    /// `step_indexes()[i]`: [`Step::successor`] reads it.
    pub fn successors(&self, tx: &Transaction) -> Result<(Account, OtsController)> {
        Ok((
            self.account.successor_at(&self.account_next()?, tx, self.account_index())?,
            self.signer.successor(&self.signer_next(), tx, self.signer_index())?,
        ))
    }

    /// Check what a signer must know is true before it uses a key: the
    /// account names the first controller of the path, or the signing
    /// controller when there is no path, every further input is an asset
    /// or a token of this account, the token's own rules will accept each
    /// transfer, and the guard moves on.
    ///
    /// The scripts enforce the same rules. Checking here gives a signer a
    /// reason instead of a failed execution.
    ///
    /// What a step of the path names is not checked here, because a
    /// step's type is not known here. The step's own script refuses a
    /// transaction without the output it names, and
    /// [`crate::Wallet::authorize`] runs it before it binds a key. That
    /// run does not show that the account leads to the step: a step
    /// passes wherever the output it names is among the inputs. So a
    /// step that comes back changed is refused here unless the spend
    /// says it is a repair. Without one, no controller but the one that
    /// signs is any different afterwards.
    pub fn check(&self, kit: &OtsKit<'_>) -> Result<()> {
        self.account.check(kit)?;
        self.account_next()?;
        self.signer.check(kit)?;
        let mut seen = vec![self.account.id, self.signer.id];
        for step in &self.path {
            if step.id == Hash::default() || step.coin.utxo.covenant_id != Some(step.id) {
                return Err("a step of the path does not carry its covenant ID".into());
            }
            if seen.contains(&step.id) {
                return Err("a controller stands in the transaction once".into());
            }
            if step.changed() && !self.repair {
                return Err("a step comes back changed, and the spend does not say it is a repair".into());
            }
            seen.push(step.id);
        }
        let named = self.path.first().map_or(self.signer.id, |step| step.id);
        if self.account.state.controller != named.as_bytes() {
            return Err(match self.path.is_empty() {
                true => "the account does not name this controller".into(),
                false => "the account does not name the first controller of the path".into(),
            });
        }
        let next = self.signer_next();
        next.check()?;
        if next.guard == self.signer.state.guard {
            return Err("a one-time guard cannot stay in place".into());
        }
        kit.check_assets(self.account.id, &self.assets)?;
        kcc20::check(kit, self.account.id, &self.transfers, !self.assets.is_empty())?;
        // A key that signs once cannot afford an input that anyone may
        // replace before the transaction confirms.
        kcc20::check_closed_to_borrowing(kit, self.account.id, &self.transfers)
    }

    /// Where the token inputs sit, and the asset that stands for the
    /// account's address when a token is held there.
    fn layout(&self) -> kcc20::Layout {
        let first = self.first_free();
        kcc20::Layout { first_input: first + self.assets.len(), asset: (!self.assets.is_empty()).then_some(first) }
    }

    /// Every input in order: the steps in front of the account, the
    /// account, the other steps, the signing controller, the assets, then
    /// the token outputs the transfers spend.
    fn coins(&self) -> Vec<&Coin> {
        let steps = self.laid_out();
        let account = self.account_index();
        let mut coins: Vec<&Coin> = steps[..account].iter().map(|(_, step)| &step.coin).collect();
        coins.push(&self.account.coin);
        coins.extend(steps[account..].iter().map(|(_, step)| &step.coin));
        coins.push(&self.signer.coin);
        coins.extend(&self.assets);
        coins.extend(kcc20::coins(&self.transfers));
        coins
    }

    /// The signing controller's successor, as the signature commits to it.
    fn signer_created(&self, kit: &OtsKit<'_>) -> Result<Output> {
        Ok(Output {
            value: self.signer.coin.utxo.amount,
            script: kit.ots_controller_script(&self.signer_next())?,
            covenant: Some(CovenantBinding::new(self.signer_index() as u16, self.signer.id)),
        })
    }

    /// Every output in order: the successors first, then `outputs`, then
    /// the token outputs.
    fn created(&self, kit: &OtsKit<'_>) -> Result<Vec<Output>> {
        let account = self.account_index();
        let mut outputs: Vec<Output> = self.laid_out().into_iter().take(account).map(|(at, step)| step.created(at)).collect();
        outputs.push(self.account.created_at(kit, &self.account_next()?, account)?);
        outputs.extend(self.laid_out().into_iter().skip(account).map(|(at, step)| step.created(at)));
        outputs.push(self.signer_created(kit)?);
        outputs.extend(self.outputs.iter().cloned());
        outputs.extend(kcc20::created(kit, &self.transfers, self.layout())?);
        Ok(outputs)
    }

    /// The transaction this spend makes, without witnesses, compute
    /// budgets or storage mass: what the engine's signing hash covers. The
    /// assembled transaction differs from it in those alone.
    pub fn unsigned(&self, kit: &OtsKit<'_>) -> Result<Transaction> {
        let inputs =
            self.coins().into_iter().map(|coin| TransactionInput::new_with_compute_budget(coin.outpoint, vec![], 0, 0)).collect();
        let outputs = self
            .created(kit)?
            .into_iter()
            .map(|output| TransactionOutput::with_covenant(output.value, output.script, output.covenant))
            .collect();
        Ok(Transaction::new(TX_VERSION_TOCCATA, inputs, outputs, self.lock_time, SUBNETWORK_ID_NATIVE, 0, vec![]))
    }

    /// Check the laid-out transaction before anything is signed: the
    /// account is followed by the controller it names, the witness points
    /// at the account, and each step stands where its script asks. The
    /// scripts refuse the rest anyway; this gives a reason instead.
    fn check_layout(&self, tx: &Transaction, entries: &[UtxoEntry]) -> Result<()> {
        check_paired(tx, entries, &[&self.account])?;
        check_account_input(tx, &self.account, self.account_index())?;
        for (index, step) in self.laid_out() {
            step.check_laid_in(tx, entries, index)?;
        }
        Ok(())
    }

    /// The message the owner signs for this spend.
    pub fn message(&self, kit: &OtsKit<'_>) -> Result<SpendMessage> {
        self.check(kit)?;
        let tx = self.unsigned(kit)?;
        let entries = self.entries();
        self.check_layout(&tx, &entries)?;
        fee(&tx, &entries)?;
        Ok(SpendMessage {
            controller_id: self.signer.id.as_bytes(),
            account_id: self.account.id.as_bytes(),
            guard: self.signer.state.guard,
            previous: self.previous,
            sighash: signing_hash(&tx, &entries, self.signer_index())?,
        })
    }

    /// The spent UTXO entries in input order.
    pub fn entries(&self) -> Vec<UtxoEntry> {
        self.coins().into_iter().map(|coin| coin.utxo.clone()).collect()
    }

    fn context<'a>(&self, kit: &OtsKit<'_>, signature: &Signature, m: Word) -> Result<TxContext<'a>> {
        let signer = &self.signer;
        let account = self.account_index();
        let account_input = i64::try_from(account)?;
        let (previous, salt, proof) = (self.previous, signature.salt, signature.proof.clone());
        // The runtime hands over the transaction before any witness is in
        // it. Its signing hash must be the `m` that was signed.
        let sign = EntryCall::new("authorize").try_args_with(move |tx, index| {
            if signing_hash(&tx.tx, &tx.entries.iter().flatten().cloned().collect::<Vec<_>>(), index)? != m {
                return Err(MessageError::TransactionChanged);
            }
            Ok::<_, MessageError>(args![account_input, previous, salt, proof.clone(), m, helper_signature(&m)])
        });
        let step = |context: TxContext<'a>, at: usize, step: &Step| {
            let created = step.created(at);
            context.input(step.coin.outpoint, step.coin.utxo.clone(), step.unlock.clone(), 0).output(
                created.script,
                created.covenant,
                created.value,
            )
        };
        let mut context = TxContext::new().lock_time(self.lock_time);
        for (at, laid) in self.laid_out().into_iter().take(account) {
            context = step(context, at, laid);
        }
        context = self.account.enter(context, &self.account_next()?, account)?;
        for (at, laid) in self.laid_out().into_iter().skip(account) {
            context = step(context, at, laid);
        }
        context = context
            .actor_input(OTS_CONTROLLER, signer.state.artifact(), sign, signer.coin.outpoint, signer.coin.utxo.clone(), 0)
            .actor_output(
                OTS_CONTROLLER,
                self.signer_next().artifact(),
                CovenantBinding::new(self.signer_index() as u16, signer.id),
                signer.coin.utxo.amount,
            );
        for asset in &self.assets {
            context = kit.asset_input(context, self.account.id, asset)?;
        }
        context = kcc20::append_inputs(context, kit, self.account.id, &self.transfers, self.layout())?;
        for output in &self.outputs {
            context = context.output(output.script.clone(), output.covenant, output.value);
        }
        kcc20::append_outputs(context, kit, &self.transfers, self.layout())
    }

    /// Build the transaction with `signature` over [`Spend::message`], run
    /// every input in Rusty Kaspa's VM, and commit the measured compute
    /// budgets and storage mass. The witness carries the signed `m` and the
    /// helper signature over it. Refused unless the signing hash of the
    /// final transaction is that `m`.
    pub fn assemble(&self, kit: &OtsKit<'_>, signature: &Signature) -> Result<Transaction> {
        let m = self.message(kit)?.sighash;
        let mut tx = kit.build(&self.context(kit, signature, m)?)?;
        let entries = self.entries();
        commit_storage_mass(&mut tx, &entries)?;
        if signing_hash(&tx, &entries, self.signer_index())? != m {
            return Err(MessageError::TransactionChanged.into());
        }
        Ok(tx)
    }

    /// Assemble with `signature` and require what a node's mempool would:
    /// every script passes under its committed budget, mass is within
    /// limits, and the fee reaches the default relay floor.
    pub fn prove(&self, kit: &OtsKit<'_>, signature: &Signature) -> Result<Transaction> {
        let transaction = self.assemble(kit, signature)?;
        Measurement::take(&transaction, &self.entries())?.check_relay_fee()?;
        Ok(transaction)
    }
}
