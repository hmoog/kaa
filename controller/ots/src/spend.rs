//! One transaction of an account, signed by a one-time-signature
//! controller: a payment, or whatever else the controllers between the
//! account and this one let its key do.

use argent_runtime::{EntryCall, TxContext, args};
use kaa_account::{
    Account, AccountState, Coin, Output, Result, Step, Word,
    framework::CONTROLLER_INPUT,
    kcc20::{self, Transfer},
    vm::{Measurement, commit_storage_mass},
};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, Transaction, UtxoEntry},
};
use kaspa_ots_chain::ots::Signature;
use serde::{Deserialize, Serialize};

use crate::{
    message::{Effects, SpendMessage, SpentInput},
    scripts::{OTS_CONTROLLER, OtsController, OtsKit, OtsState},
};

/// One spend: the account, the controllers between it and the one that
/// signs, the controller that signs, what the account gives up, and every
/// output after the successors.
///
/// The inputs are the account, the path, the signing controller, the
/// assets and then the token outputs, in that order. The successors of
/// the first three stand at the outputs of the same indexes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spend {
    pub account: Account,
    /// The controllers between the account and the one that signs, in the
    /// order the transaction spends them. The account names the first,
    /// each is meant to name the next, and the last to name `signer`.
    /// Empty when the account names `signer` itself.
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

impl Spend {
    /// Where the signing controller stands, and its successor: behind the
    /// account and the path.
    pub fn signer_index(&self) -> usize {
        CONTROLLER_INPUT + self.path.len()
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
    /// `tx`. The successor of step `i` of the path is output `1 + i`:
    /// [`Step::successor`] reads it.
    pub fn successors(&self, tx: &Transaction) -> Result<(Account, OtsController)> {
        Ok((self.account.successor(&self.account_next()?, tx)?, self.signer.successor(&self.signer_next(), tx, self.signer_index())?))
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

    /// Every input in order: the account, the path, the signing
    /// controller, the assets, then the token outputs the transfers spend.
    fn coins(&self) -> impl Iterator<Item = &Coin> {
        std::iter::once(&self.account.coin)
            .chain(self.path.iter().map(|step| &step.coin))
            .chain(std::iter::once(&self.signer.coin))
            .chain(&self.assets)
            .chain(kcc20::coins(&self.transfers))
    }

    /// The signing controller's successor, as the signature commits to it.
    fn signer_created(&self, kit: &OtsKit<'_>) -> Result<Output> {
        Ok(Output {
            value: self.signer.coin.utxo.amount,
            script: kit.ots_controller_script(&self.signer_next())?,
            covenant: Some(CovenantBinding::new(self.signer_index() as u16, self.signer.id)),
        })
    }

    /// The complete effects: every input, and every output with the
    /// successors first.
    pub fn effects(&self, kit: &OtsKit<'_>) -> Result<Effects> {
        let spent = |coin: &Coin| SpentInput { outpoint: coin.outpoint, value: coin.utxo.amount, sequence: 0 };
        let inputs = self.coins().map(spent).collect();
        let mut outputs = vec![self.account.created(kit, &self.account_next()?)?];
        outputs.extend(self.path.iter().enumerate().map(|(at, step)| step.created(CONTROLLER_INPUT + at)));
        outputs.push(self.signer_created(kit)?);
        outputs.extend(self.outputs.iter().cloned());
        outputs.extend(kcc20::created(kit, &self.transfers, self.layout())?);
        Ok(Effects { lock_time: self.lock_time, inputs, outputs })
    }

    /// The message the owner signs for this spend.
    pub fn message(&self, kit: &OtsKit<'_>) -> Result<SpendMessage> {
        self.check(kit)?;
        Ok(SpendMessage {
            controller_id: self.signer.id.as_bytes(),
            account_id: self.account.id.as_bytes(),
            guard: self.signer.state.guard,
            previous: self.previous,
            effects: self.effects(kit)?.commitment(kit.bounds())?,
        })
    }

    /// The spent UTXO entries in input order.
    pub fn entries(&self) -> Vec<UtxoEntry> {
        self.coins().map(|coin| coin.utxo.clone()).collect()
    }

    fn context<'a>(&self, kit: &OtsKit<'_>, signature: &Signature) -> Result<TxContext<'a>> {
        let signer = &self.signer;
        let sign = EntryCall::new("authorize").args(args![self.previous, signature.salt, signature.proof.clone()]);
        let mut context = self.account.begin(&self.account_next()?).lock_time(self.lock_time);
        for (at, step) in self.path.iter().enumerate() {
            let created = step.created(CONTROLLER_INPUT + at);
            context = context.input(step.coin.outpoint, step.coin.utxo.clone(), step.unlock.clone(), 0).output(
                created.script,
                created.covenant,
                created.value,
            );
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

    /// Build the transaction, run every input in Rusty Kaspa's VM, and commit
    /// the measured compute budgets and storage mass.
    pub fn assemble(&self, kit: &OtsKit<'_>, signature: &Signature) -> Result<Transaction> {
        let mut tx = kit.build(&self.context(kit, signature)?)?;
        let entries = self.entries();
        if Effects::of_transaction(&tx, &entries, kit.bounds())? != self.effects(kit)? {
            return Err("assembled transaction differs from the signed effects".into());
        }
        commit_storage_mass(&mut tx, &entries)?;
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
