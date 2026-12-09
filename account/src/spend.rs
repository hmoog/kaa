//! One transaction of an account, signed by an endpoint: the spend builder
//! every signing library of this workspace shares.
//!
//! A [`Spend`] is started from the account ([`Account::spend`]) with the
//! endpoint that signs and what that endpoint holds afterwards. The
//! caller adds the steps between the account and the endpoint, the repair
//! switch, the assets, the outputs, the token transfers and the lock time,
//! and finishes it into an unsigned transaction, a signing hash, a message
//! to sign, a signed and assembled transaction, or a proven one. Every
//! check of the library runs before anything is signed.
//!
//! What differs from one endpoint to another is small, and is the
//! [`Endpoint`] trait: what its key signs, given the engine's signing hash
//! of its input, the arguments of its witness, and what it refuses beyond
//! the checks here. An endpoint whose key the caller holds directly
//! implements [`Signer`] as well, and a spend then signs with it.

use std::fmt::Debug;

use argent_runtime::{ArgValue, EntryCall, TxContext};
use kaspa_consensus_core::{
    Hash,
    constants::{MAX_SOMPI, TX_VERSION_TOCCATA},
    hashing::{
        sighash::{SigHashReusedValuesUnsync, calc_schnorr_signature_hash},
        sighash_type::SIG_HASH_ALL,
    },
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{CovenantBinding, PopulatedTransaction, Transaction, TransactionInput, TransactionOutput, UtxoEntry},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    Account, AccountState, Coin, Controller, Kit, Output, Result, Step, Word,
    kcc20::{self, Transfer},
    vm::{Measurement, commit_storage_mass},
};

/// The engine's signing hash of input `index` of `tx`, with hash type
/// "all": what `OpCheckSig` checks a signature against.
/// `calc_schnorr_signature_hash` of kaspa-consensus-core with
/// `SIG_HASH_ALL`. `entries` are the spent UTXOs in input order.
///
/// It does not cover the witnesses, the committed compute budgets or the
/// storage mass, so it can be taken before they are set. It stays a
/// function: it is a hash of a transaction, which is not a type of this
/// crate, and it signs nothing.
pub fn signing_hash(tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Result<Word> {
    if tx.inputs.len() != entries.len() || index >= entries.len() {
        return Err("one spent UTXO entry is required per input".into());
    }
    let reused = SigHashReusedValuesUnsync::new();
    Ok(calc_schnorr_signature_hash(&PopulatedTransaction::new(tx, entries.to_vec()), index, SIG_HASH_ALL, &reused).as_bytes())
}

/// Sompi the inputs of `tx` hold beyond its outputs: the miner's fee.
/// Refused for a transaction no node would accept: an outpoint spent
/// twice, an amount out of range, or outputs beyond the inputs. It stays a
/// function for the reason [`signing_hash`] does.
pub fn fee(tx: &Transaction, entries: &[UtxoEntry]) -> Result<u64> {
    fn total(values: impl Iterator<Item = u64>) -> Result<u64> {
        let mut sum = 0u64;
        for value in values {
            if value == 0 || value > MAX_SOMPI {
                return Err("an amount is zero or exceeds the Kaspa supply".into());
            }
            sum = sum.checked_add(value).filter(|sum| *sum <= MAX_SOMPI).ok_or("an amount is zero or exceeds the Kaspa supply")?;
        }
        Ok(sum)
    }
    if tx.inputs.len() != entries.len() {
        return Err("one spent UTXO entry is required per input".into());
    }
    for (index, input) in tx.inputs.iter().enumerate() {
        if tx.inputs[..index].iter().any(|earlier| earlier.previous_outpoint == input.previous_outpoint) {
            return Err(format!("outpoint {} appears twice", input.previous_outpoint).into());
        }
    }
    let spent = total(entries.iter().map(|entry| entry.amount))?;
    let created = total(tx.outputs.iter().map(|output| output.value))?;
    spent.checked_sub(created).ok_or_else(|| "outputs exceed inputs".into())
}

/// The transaction being assembled is not the one whose signing hash was
/// signed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransactionChanged;

impl std::fmt::Display for TransactionChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the transaction differs from the one signed")
    }
}

impl std::error::Error for TransactionChanged {}

/// The engine's signing hash of the endpoint's input in a spend that
/// passed every check of [`Spend`]. Only a spend makes one, so a library
/// that signs nothing but this signs nothing the builder has not checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SigningHash(Word);

impl SigningHash {
    /// The 32 bytes a signature is made over.
    pub fn bytes(&self) -> Word {
        self.0
    }
}

/// A controller that decides by itself and signs a spend: the one the
/// account's path ends in. Its crate says what its key signs, what its
/// witness carries, and what it refuses beyond the builder's own checks.
pub trait Endpoint: Controller + Clone + Debug + PartialEq + Eq + Serialize + DeserializeOwned {
    /// What its key signs for a spend.
    type Message;

    /// What its witness carries of a signature.
    type Signature;

    /// The entry of its script that a spend calls.
    const ENTRY: &'static str;

    /// What the endpoint refuses in `spend` beyond what the builder checks:
    /// its own successor, and inputs its key cannot afford. The builder
    /// runs it before anything is signed.
    fn check_spend(spend: &Spend<Self>, kit: &Kit<'_>) -> Result<()>;

    /// What its key signs for `spend`, whose signing hash is `m`.
    fn message(spend: &Spend<Self>, m: SigningHash) -> Result<Self::Message>;

    /// The arguments of [`Endpoint::ENTRY`] for `spend`, carrying
    /// `signature` over the message whose signing hash is `m`.
    fn arguments(spend: &Spend<Self>, signature: &Self::Signature, m: Word) -> Result<Vec<ArgValue>>;
}

/// An endpoint whose key the caller holds and signs with directly. The
/// one-time-signature controller is none: its keys sign through a journal
/// that binds each key to one message.
pub trait Signer: Endpoint {
    /// The key, as the caller holds it.
    type Key: ?Sized;

    /// `message` signed by `key`.
    fn sign(key: &Self::Key, message: &Self::Message) -> Result<Self::Signature>;
}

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
///
/// The fields are public: a spend is a plan, which a journal stores and
/// reads back. The methods named after them set them one by one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound = "")]
pub struct Spend<E: Endpoint> {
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
    /// The library of the endpoint does not know their types, so it cannot
    /// read what a step names. The crate of each makes its step. A step's
    /// script passes wherever the output it names is among the inputs,
    /// whether or not the account leads to it. What the builder can read
    /// is whether a step comes back as it was: see `repair`.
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
    pub signer: E,
    /// What the signing controller holds afterwards.
    pub next: E::State,
    /// The controller the account names afterwards. `None` leaves the
    /// account as it is. Whether another one is allowed is up to the path:
    /// the signature covers the account's successor either way.
    #[serde(default)]
    pub next_controller: Option<Hash>,
    /// The inputs after the signing controller, in order. The account's
    /// KAS assets, each with sequence zero.
    #[serde(default)]
    pub assets: Vec<Coin>,
    /// The outputs after the signing controller's successor, in order.
    #[serde(default)]
    pub outputs: Vec<Output>,
    /// KCC-20 transfers of tokens the account holds, at most one per token.
    /// Their inputs follow the assets and their outputs follow `outputs`,
    /// and the signature covers them like every other input and output.
    #[serde(default)]
    pub transfers: Vec<Transfer>,
    #[serde(default)]
    pub lock_time: u64,
}

/// What stands before the signing controller, in input order.
#[derive(Clone, Copy)]
enum Part<'s> {
    Account,
    Step(&'s Step),
}

impl<E: Endpoint> Spend<E> {
    /// A spend of `account` that `signer` signs and leaves holding `next`,
    /// with no path, no assets, no outputs, no transfers and lock time 0.
    /// [`Account::spend`] starts the same.
    pub fn new(account: Account, signer: E, next: E::State) -> Self {
        Self {
            account,
            path: vec![],
            repair: false,
            signer,
            next,
            next_controller: None,
            assets: vec![],
            outputs: vec![],
            transfers: vec![],
            lock_time: 0,
        }
    }

    /// The steps between the account and the signer.
    pub fn path(mut self, path: Vec<Step>) -> Self {
        self.path = path;
        self
    }

    /// Whether a step may come back changed.
    pub fn repair(mut self, repair: bool) -> Self {
        self.repair = repair;
        self
    }

    /// The controller the account names afterwards, if it changes.
    pub fn next_controller(mut self, next_controller: Option<Hash>) -> Self {
        self.next_controller = next_controller;
        self
    }

    /// The account's KAS assets the spend takes.
    pub fn assets(mut self, assets: Vec<Coin>) -> Self {
        self.assets = assets;
        self
    }

    /// The outputs after the successors.
    pub fn outputs(mut self, outputs: Vec<Output>) -> Self {
        self.outputs = outputs;
        self
    }

    /// The KCC-20 transfers of the account's tokens.
    pub fn transfers(mut self, transfers: Vec<Transfer>) -> Self {
        self.transfers = transfers;
        self
    }

    /// The lock time.
    pub fn lock_time(mut self, lock_time: u64) -> Self {
        self.lock_time = lock_time;
        self
    }

    // -----------------------------------------------------------------------
    // Where everything stands
    // -----------------------------------------------------------------------

    /// Whether step `at` of the path stands in front of the account: in a
    /// spend that changes a step, every step after the first that comes
    /// back as it was.
    fn leads(&self, at: usize, step: &Step) -> bool {
        at > 0 && !step.changed() && self.path.iter().any(Step::changed)
    }

    /// What stands before the signing controller, in input order: the
    /// steps in front of the account, the account, the other steps.
    fn parts(&self) -> Vec<Part<'_>> {
        let leading = |(at, step): &(usize, &Step)| self.leads(*at, step);
        let mut parts: Vec<Part<'_>> = self.path.iter().enumerate().filter(leading).map(|(_, step)| Part::Step(step)).collect();
        parts.push(Part::Account);
        parts.extend(self.path.iter().enumerate().filter(|pair| !leading(pair)).map(|(_, step)| Part::Step(step)));
        parts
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

    /// Where the token inputs sit, and the asset that stands for the
    /// account's address when a token is held there.
    fn token_layout(&self) -> kcc20::Layout {
        let first = self.first_free();
        kcc20::Layout { first_input: first + self.assets.len(), asset: (!self.assets.is_empty()).then_some(first) }
    }

    /// What the account holds after this spend.
    pub fn account_next(&self) -> Result<AccountState> {
        self.account.next(self.next_controller)
    }

    /// The account and the signing controller after this spend confirms in
    /// `tx`. The successor of step `i` of the path is the output with index
    /// `step_indexes()[i]`: [`Step::successor`] reads it.
    pub fn successors(&self, tx: &Transaction) -> Result<(Account, E)> {
        Ok((
            self.account.successor(&self.account_next()?, tx, self.account_index())?,
            self.signer.successor(&self.next, tx, self.signer_index())?,
        ))
    }

    // -----------------------------------------------------------------------
    // Checks
    // -----------------------------------------------------------------------

    /// Check what a signer must know is true before it uses a key: the
    /// account and the signing controller are the live outputs they claim
    /// to be, the account names the first controller of the path, or the
    /// signing controller when there is no path, every step carries its
    /// covenant ID, no controller stands twice, a step that comes back
    /// changed is signed for only in a spend that says it is a repair,
    /// every further input is an asset or a token of this account, the
    /// token's own rules will accept each transfer, and the endpoint has
    /// no objection of its own ([`Endpoint::check_spend`]).
    ///
    /// The scripts enforce all of this but the repair switch. Checking
    /// here gives a signer a reason instead of a failed execution.
    ///
    /// What a step of the path names is not checked here, because a
    /// step's type is not known here. The step's own script refuses a
    /// transaction without the output it names, and [`Spend::assemble`]
    /// runs it. That run does not show that the account leads to the
    /// step: a step passes wherever the output it names is among the
    /// inputs. So a step that comes back changed is refused here unless
    /// the spend says it is a repair. Without one, no controller but the
    /// one that signs is any different afterwards.
    pub fn check(&self, kit: &Kit<'_>) -> Result<()> {
        self.account.check(kit)?;
        self.account_next()?;
        self.signer.check(kit)?;
        let mut seen = vec![self.account.id, self.signer.id()];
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
        let named = self.path.first().map_or(self.signer.id(), |step| step.id);
        if self.account.state.controller != named.as_bytes() {
            return Err(match self.path.is_empty() {
                true => "the account does not name this controller".into(),
                false => "the account does not name the first controller of the path".into(),
            });
        }
        kit.check_assets(self.account.id, &self.assets)?;
        Transfer::check_all(kit, self.account.id, &self.transfers, !self.assets.is_empty())?;
        E::check_spend(self, kit)
    }

    /// Check the laid-out transaction before anything is signed: the
    /// account is followed by the controller it names and comes back at
    /// its own index ([`Account::check_paired`]), the account stands where
    /// the builder says ([`Account::check_input`]), and each step stands
    /// where its script asks ([`Step::check_laid_in`]). The scripts refuse
    /// the rest anyway; this gives a reason instead.
    fn check_layout(&self, tx: &Transaction, entries: &[UtxoEntry]) -> Result<()> {
        Account::check_paired(tx, entries, &[&self.account])?;
        self.account.check_input(tx, self.account_index())?;
        for (index, step) in self.laid_out() {
            step.check_laid_in(tx, entries, index)?;
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // The transaction
    // -----------------------------------------------------------------------

    /// Every input in order: what stands before the signing controller,
    /// the signing controller, the assets, then the token outputs the
    /// transfers spend.
    fn coins(&self) -> Vec<&Coin> {
        let mut coins: Vec<&Coin> = self
            .parts()
            .into_iter()
            .map(|part| match part {
                Part::Account => &self.account.coin,
                Part::Step(step) => &step.coin,
            })
            .collect();
        coins.push(self.signer.coin());
        coins.extend(&self.assets);
        coins.extend(Transfer::coins(&self.transfers));
        coins
    }

    /// The spent UTXO entries in input order.
    pub fn entries(&self) -> Vec<UtxoEntry> {
        self.coins().into_iter().map(|coin| coin.utxo.clone()).collect()
    }

    /// The signing controller's successor, as the signature commits to it.
    fn signer_created(&self, kit: &Kit<'_>) -> Result<Output> {
        Ok(Output {
            value: self.signer.coin().utxo.amount,
            script: E::script(kit, &self.next)?,
            covenant: Some(CovenantBinding::new(self.signer_index() as u16, self.signer.id())),
        })
    }

    /// Every output in order: the successors first, then `outputs`, then
    /// the token outputs.
    fn created(&self, kit: &Kit<'_>) -> Result<Vec<Output>> {
        let next = self.account_next()?;
        let mut outputs = Vec::new();
        for (index, part) in self.parts().into_iter().enumerate() {
            outputs.push(match part {
                Part::Account => self.account.created(kit, &next, index)?,
                Part::Step(step) => step.created(index),
            });
        }
        outputs.push(self.signer_created(kit)?);
        outputs.extend(self.outputs.iter().cloned());
        outputs.extend(Transfer::created(kit, &self.transfers, self.token_layout())?);
        Ok(outputs)
    }

    /// The transaction this spend makes, without witnesses, compute
    /// budgets or storage mass: what the engine's signing hash covers. The
    /// assembled transaction differs from it in those alone.
    pub fn unsigned(&self, kit: &Kit<'_>) -> Result<Transaction> {
        let inputs =
            self.coins().into_iter().map(|coin| TransactionInput::new_with_compute_budget(coin.outpoint, vec![], 0, 0)).collect();
        let outputs = self
            .created(kit)?
            .into_iter()
            .map(|output| TransactionOutput::with_covenant(output.value, output.script, output.covenant))
            .collect();
        Ok(Transaction::new(TX_VERSION_TOCCATA, inputs, outputs, self.lock_time, SUBNETWORK_ID_NATIVE, 0, vec![]))
    }

    /// Every check, then the engine's signing hash of the signing
    /// controller's input over [`Spend::unsigned`].
    fn checked(&self, kit: &Kit<'_>) -> Result<Word> {
        self.check(kit)?;
        let (tx, entries) = (self.unsigned(kit)?, self.entries());
        self.check_layout(&tx, &entries)?;
        fee(&tx, &entries)?;
        signing_hash(&tx, &entries, self.signer_index())
    }

    /// The engine's signing hash of the signing controller's input, hash
    /// type "all", over [`Spend::unsigned`], after every check: what a
    /// signature over this spend covers.
    pub fn signing_hash(&self, kit: &Kit<'_>) -> Result<Word> {
        self.checked(kit)
    }

    /// What the signing controller's key signs for this spend, after every
    /// check.
    pub fn message(&self, kit: &Kit<'_>) -> Result<E::Message> {
        E::message(self, SigningHash(self.checked(kit)?))
    }

    fn context<'a>(&self, kit: &Kit<'_>, signature: &E::Signature, m: Word) -> Result<TxContext<'a>> {
        let arguments = E::arguments(self, signature, m)?;
        // The runtime hands over the transaction before any witness is in
        // it. Its signing hash must be the `m` that was signed.
        let call = EntryCall::new(E::ENTRY).try_args_with(move |tx, index| {
            let entries: Vec<UtxoEntry> = tx.entries.iter().flatten().cloned().collect();
            if signing_hash(&tx.tx, &entries, index).ok() != Some(m) {
                return Err(TransactionChanged);
            }
            Ok(arguments.clone())
        });
        let next = self.account_next()?;
        let mut context = TxContext::new().lock_time(self.lock_time);
        for (index, part) in self.parts().into_iter().enumerate() {
            context = match part {
                Part::Account => self.account.enter(context, &next, index)?,
                Part::Step(step) => {
                    let created = step.created(index);
                    context.input(step.coin.outpoint, step.coin.utxo.clone(), step.unlock.clone(), 0).output(
                        created.script,
                        created.covenant,
                        created.value,
                    )
                }
            };
        }
        let signer = self.signer.coin();
        context = context
            .actor_input(E::ACTOR, E::artifact(self.signer.state()), call, signer.outpoint, signer.utxo.clone(), 0)
            .actor_output(
                E::ACTOR,
                E::artifact(&self.next),
                CovenantBinding::new(self.signer_index() as u16, self.signer.id()),
                signer.utxo.amount,
            );
        for asset in &self.assets {
            context = kit.asset_input(context, self.account.id, asset)?;
        }
        context = Transfer::append_inputs(context, kit, self.account.id, &self.transfers, self.token_layout())?;
        for output in &self.outputs {
            context = context.output(output.script.clone(), output.covenant, output.value);
        }
        Transfer::append_outputs(context, kit, &self.transfers, self.token_layout())
    }

    /// Build the transaction with `signature` over [`Spend::message`], run
    /// every input in Rusty Kaspa's script engine, and commit the measured
    /// compute budgets and storage mass. Refused if any input's script
    /// refuses, and with [`TransactionChanged`] if the transaction is not
    /// the one whose signing hash was signed.
    pub fn assemble(&self, kit: &Kit<'_>, signature: &E::Signature) -> Result<Transaction> {
        let m = self.checked(kit)?;
        let mut tx = kit.build(&self.context(kit, signature, m)?)?;
        let entries = self.entries();
        commit_storage_mass(&mut tx, &entries)?;
        if signing_hash(&tx, &entries, self.signer_index())? != m {
            return Err(TransactionChanged.into());
        }
        Ok(tx)
    }

    /// Assemble with `signature` and require what a node's mempool would:
    /// every script passes under its committed budget, mass is within
    /// limits, and the fee reaches the default relay floor. This is the
    /// library's own arithmetic, not a node's.
    pub fn prove(&self, kit: &Kit<'_>, signature: &E::Signature) -> Result<Transaction> {
        let transaction = self.assemble(kit, signature)?;
        Measurement::take(&transaction, &self.entries())?.check_relay_fee()?;
        Ok(transaction)
    }
}

impl<E: Signer> Spend<E> {
    /// [`Spend::message`] signed by `key`. Whether `key` is the one the
    /// controller holds is for the script to say.
    pub fn sign(&self, kit: &Kit<'_>, key: &E::Key) -> Result<E::Signature> {
        E::sign(key, &self.message(kit)?)
    }
}
