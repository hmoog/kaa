//! One transaction of an account, signed by a Schnorr controller: a
//! payment, or whatever else the controllers between the account and this
//! one let its key do.

use argent_runtime::{EntryCall, TxContext, args};
use kaa_account::{
    Account, AccountState, Coin, Output, Result, Step, Word, check_paired,
    framework::CONTROLLER_INPUT,
    vm::{Measurement, commit_storage_mass},
};
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    hashing::{
        sighash::{SigHashReusedValuesUnsync, calc_schnorr_signature_hash},
        sighash_type::SIG_HASH_ALL,
    },
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{CovenantBinding, PopulatedTransaction, Transaction, TransactionInput, TransactionOutput, UtxoEntry},
};
use serde::{Deserialize, Serialize};

use crate::{Keypair, SCHNORR_CONTROLLER, SIGNATURE_BYTES, SchnorrController, SchnorrKit, SchnorrState, sign};

/// The engine's signing hash of input `index` of `tx`, with hash type
/// "all": what `OpCheckSig` checks the signature against. `entries` are
/// the spent UTXOs in input order.
///
/// It does not cover the witnesses, the committed compute budgets or the
/// storage mass, so it can be taken before they are set.
pub fn signing_hash(tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Result<Word> {
    if tx.inputs.len() != entries.len() || index >= entries.len() {
        return Err("one spent UTXO entry is required per input".into());
    }
    let reused = SigHashReusedValuesUnsync::new();
    Ok(calc_schnorr_signature_hash(&PopulatedTransaction::new(tx, entries.to_vec()), index, SIG_HASH_ALL, &reused).as_bytes())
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

/// One spend: the account, the controllers between it and the one that
/// signs, the controller that signs, what the account gives up, and every
/// output after the successors.
///
/// The inputs are the account, the path, the signing controller and the
/// assets, in that order. The successors of the first three stand at the
/// outputs of the same indexes.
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
    /// step names. The crate of each makes its step. A step's own script
    /// refuses a transaction without the output it names, and
    /// [`Spend::assemble`] runs it.
    #[serde(default)]
    pub path: Vec<Step>,
    /// Whether a step may come back under another script than it has. A
    /// step that comes back changed does something lasting to a
    /// controller, perhaps to one the account does not lead to: a step's
    /// script passes wherever the output it names is among the inputs.
    /// Without this the library signs for no such step.
    #[serde(default)]
    pub repair: bool,
    /// The controller that signs.
    pub signer: SchnorrController,
    /// The controller the account names afterwards. `None` leaves the
    /// account as it is. The signature covers the account's successor
    /// either way.
    #[serde(default)]
    pub next_controller: Option<Hash>,
    /// The key the signing controller holds afterwards. It may be the key
    /// it holds now.
    pub next_key: Word,
    /// The inputs after the signing controller, in order: the account's
    /// KAS assets, each with sequence zero.
    pub assets: Vec<Coin>,
    /// The outputs after the signing controller's successor, in order.
    pub outputs: Vec<Output>,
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
    pub fn signer_next(&self) -> SchnorrState {
        SchnorrState { key: self.next_key }
    }

    /// The account and the signing controller after this spend confirms in
    /// `tx`. The successor of step `i` of the path is output `1 + i`:
    /// [`Step::successor`] reads it.
    pub fn successors(&self, tx: &Transaction) -> Result<(Account, SchnorrController)> {
        Ok((self.account.successor(&self.account_next()?, tx)?, self.signer.successor(&self.signer_next(), tx, self.signer_index())?))
    }

    /// Check what the library can read before a key signs: the account
    /// and the signing controller are the live outputs they claim to be,
    /// the account names the first controller of the path, or the signing
    /// controller when there is no path, every asset is the account's, and
    /// a step that comes back changed is signed for only in a spend that
    /// says it is a repair.
    ///
    /// The scripts refuse each of the first three, and
    /// [`Spend::assemble`] runs them. Checking here gives a reason
    /// instead of a failed execution. The last is a rule of this library
    /// alone: the scripts accept such a step.
    pub fn check(&self, kit: &SchnorrKit<'_>) -> Result<()> {
        self.account.check(kit)?;
        self.account_next()?;
        self.signer.check(kit)?;
        let named = self.path.first().map_or(self.signer.id, |step| step.id);
        if self.account.state.controller != named.as_bytes() {
            return Err(match self.path.is_empty() {
                true => "the account does not name this controller".into(),
                false => "the account does not name the first controller of the path".into(),
            });
        }
        if self.path.iter().any(Step::changed) && !self.repair {
            return Err("a step comes back changed, and the spend does not say it is a repair".into());
        }
        kit.check_assets(self.account.id, &self.assets)
    }

    /// Every input in order: the account, the path, the signing
    /// controller, then the assets.
    fn coins(&self) -> impl Iterator<Item = &Coin> {
        std::iter::once(&self.account.coin)
            .chain(self.path.iter().map(|step| &step.coin))
            .chain(std::iter::once(&self.signer.coin))
            .chain(&self.assets)
    }

    /// The spent UTXO entries in input order.
    pub fn entries(&self) -> Vec<UtxoEntry> {
        self.coins().map(|coin| coin.utxo.clone()).collect()
    }

    /// The signing controller's successor, as the signature commits to it.
    fn signer_created(&self, kit: &SchnorrKit<'_>) -> Result<Output> {
        Ok(Output {
            value: self.signer.coin.utxo.amount,
            script: kit.schnorr_controller_script(&self.signer_next())?,
            covenant: Some(CovenantBinding::new(self.signer_index() as u16, self.signer.id)),
        })
    }

    /// Every output in order: the successors first, then `outputs`.
    fn created(&self, kit: &SchnorrKit<'_>) -> Result<Vec<Output>> {
        let mut outputs = vec![self.account.created(kit, &self.account_next()?)?];
        outputs.extend(self.path.iter().enumerate().map(|(at, step)| step.created(CONTROLLER_INPUT + at)));
        outputs.push(self.signer_created(kit)?);
        outputs.extend(self.outputs.iter().cloned());
        Ok(outputs)
    }

    /// The transaction this spend makes, without witnesses, compute
    /// budgets or storage mass: what the engine's signing hash covers. The
    /// assembled transaction differs from it in those alone.
    pub fn unsigned(&self, kit: &SchnorrKit<'_>) -> Result<Transaction> {
        let inputs = self.coins().map(|coin| TransactionInput::new_with_compute_budget(coin.outpoint, vec![], 0, 0)).collect();
        let outputs = self
            .created(kit)?
            .into_iter()
            .map(|output| TransactionOutput::with_covenant(output.value, output.script, output.covenant))
            .collect();
        Ok(Transaction::new(TX_VERSION_TOCCATA, inputs, outputs, self.lock_time, SUBNETWORK_ID_NATIVE, 0, vec![]))
    }

    /// What the key signs for this spend: the engine's signing hash of the
    /// signing controller's input, hash type "all".
    ///
    /// Before that, the transaction is checked as the scripts will check
    /// it: the account is followed by the controller it names (kaa-account's
    /// `check_paired`), and each step stands where its script asks
    /// (`Step::check_laid_in`). This library lays the path out behind the
    /// account in its order, so a step that holds the input before it,
    /// as the spend path of a recoverable controller does, is refused
    /// behind a step that changes: a repair through a lower level.
    pub fn sighash(&self, kit: &SchnorrKit<'_>) -> Result<Word> {
        self.check(kit)?;
        let (tx, entries) = (self.unsigned(kit)?, self.entries());
        check_paired(&tx, &entries, &[&self.account])?;
        for (at, step) in self.path.iter().enumerate() {
            step.check_laid_in(&tx, &entries, CONTROLLER_INPUT + at)?;
        }
        signing_hash(&tx, &entries, self.signer_index())
    }

    /// [`Spend::sighash`] signed by `keypair` with [`sign`]. Whether
    /// `keypair` is the key the controller holds is for the script to
    /// say.
    pub fn sign(&self, kit: &SchnorrKit<'_>, keypair: &Keypair) -> Result<[u8; SIGNATURE_BYTES]> {
        Ok(sign(keypair, &self.sighash(kit)?))
    }

    fn context<'a>(&self, kit: &SchnorrKit<'_>, signature: [u8; SIGNATURE_BYTES], m: Word) -> Result<TxContext<'a>> {
        let signer = &self.signer;
        let next_key = self.next_key;
        // The runtime hands over the transaction before any witness is in
        // it. Its signing hash must be the `m` that was signed.
        let authorize = EntryCall::new("authorize").try_args_with(move |tx, index| {
            let entries: Vec<UtxoEntry> = tx.entries.iter().flatten().cloned().collect();
            if signing_hash(&tx.tx, &entries, index).ok() != Some(m) {
                return Err(TransactionChanged);
            }
            Ok(args![signature, next_key])
        });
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
            .actor_input(SCHNORR_CONTROLLER, signer.state.artifact(), authorize, signer.coin.outpoint, signer.coin.utxo.clone(), 0)
            .actor_output(
                SCHNORR_CONTROLLER,
                self.signer_next().artifact(),
                CovenantBinding::new(self.signer_index() as u16, signer.id),
                signer.coin.utxo.amount,
            );
        for asset in &self.assets {
            context = kit.asset_input(context, self.account.id, asset)?;
        }
        for output in &self.outputs {
            context = context.output(output.script.clone(), output.covenant, output.value);
        }
        Ok(context)
    }

    /// Build the transaction with `signature` over [`Spend::sighash`], run
    /// every input in Rusty Kaspa's script engine, and commit the measured
    /// compute budgets and storage mass. Refused if any input's script
    /// refuses, and if the transaction is not the one whose hash was
    /// signed.
    pub fn assemble(&self, kit: &SchnorrKit<'_>, signature: &[u8; SIGNATURE_BYTES]) -> Result<Transaction> {
        let m = self.sighash(kit)?;
        let mut tx = kit.build(&self.context(kit, *signature, m)?)?;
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
    pub fn prove(&self, kit: &SchnorrKit<'_>, signature: &[u8; SIGNATURE_BYTES]) -> Result<Transaction> {
        let transaction = self.assemble(kit, signature)?;
        Measurement::take(&transaction, &self.entries())?.check_relay_fee()?;
        Ok(transaction)
    }
}
