//! One transaction of an account, signed by a masked Schnorr controller:
//! a payment, or whatever else the controllers between the account and
//! this one let its key do.

use argent_runtime::{EntryCall, TxContext, args};
use kaa_account::{
    Account, AccountState, Coin, Output, Result, Step, Word, check_paired,
    framework::CONTROLLER_INPUT,
    vm::{Measurement, commit_storage_mass},
};
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{CovenantBinding, Transaction, TransactionInput, TransactionOutput, UtxoEntry},
};
use serde::{Deserialize, Serialize};

use crate::{
    scripts::{MASKED_SCHNORR_CONTROLLER, MaskedSchnorrController, MaskedSchnorrKit, MaskedSchnorrState},
    signing::{SigningError, signing_hash},
};

/// One spend: the account, the controllers between it and the one that
/// signs, the controller that signs, what the account gives up, and every
/// output after the successors.
///
/// The inputs are the account, the path, the signing controller and the
/// assets, in that order. The successors of the first three stand at the
/// outputs of the same indexes, and `outputs` follow them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spend {
    pub account: Account,
    /// The controllers between the account and the one that signs, in the
    /// order the transaction spends them. The account names the first.
    /// Empty when the account names `signer` itself.
    ///
    /// This crate does not know their types, so it cannot read what a
    /// step names. The crate of each makes its step, and the signature
    /// covers each step's input and its successor as given, whether the
    /// step comes back as it was or changed ([`Step::changed`]). Which
    /// steps a wallet lets a key sign for is the wallet's decision.
    #[serde(default)]
    pub path: Vec<Step>,
    /// The controller that signs.
    pub signer: MaskedSchnorrController,
    /// The controller the account names afterwards. `None` leaves the
    /// account as it is. Whether another one is allowed is up to the path:
    /// the signature covers the account's successor either way.
    #[serde(default)]
    pub next_controller: Option<Hash>,
    /// The commitment the signing controller holds afterwards: the
    /// [`crate::commitment`] of the key that signs next. The script refuses
    /// the current one. It cannot tell an older one, so a wallet must
    /// never give the commitment of a key that has already signed.
    pub next_commitment: Word,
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
    pub fn signer_next(&self) -> MaskedSchnorrState {
        MaskedSchnorrState { commitment: self.next_commitment }
    }

    /// The account and the signing controller after this spend confirms in
    /// `tx`. The successor of step `i` of the path is output `1 + i`:
    /// [`Step::successor`] reads it.
    pub fn successors(&self, tx: &Transaction) -> Result<(Account, MaskedSchnorrController)> {
        Ok((self.account.successor(&self.account_next()?, tx)?, self.signer.successor(&self.signer_next(), tx, self.signer_index())?))
    }

    /// Check what the spend claims about the outputs it is handed: the
    /// account and the signing controller are the live outputs they claim
    /// to be, the account names the first controller of the path, or the
    /// signing controller when there is no path, and every asset is an
    /// unbound KAS asset of this account.
    pub fn check(&self, kit: &MaskedSchnorrKit<'_>) -> Result<()> {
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
        kit.check_assets(self.account.id, &self.assets)
    }

    /// Every input in order: the account, the path, the signing
    /// controller, the assets.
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
    fn signer_created(&self, kit: &MaskedSchnorrKit<'_>) -> Result<Output> {
        Ok(Output {
            value: self.signer.coin.utxo.amount,
            script: kit.controller_script(&self.signer_next())?,
            covenant: Some(CovenantBinding::new(self.signer_index() as u16, self.signer.id)),
        })
    }

    /// Every output in order: the successors first, then `outputs`.
    fn created(&self, kit: &MaskedSchnorrKit<'_>) -> Result<Vec<Output>> {
        let mut outputs = vec![self.account.created(kit, &self.account_next()?)?];
        outputs.extend(self.path.iter().enumerate().map(|(at, step)| step.created(CONTROLLER_INPUT + at)));
        outputs.push(self.signer_created(kit)?);
        outputs.extend(self.outputs.iter().cloned());
        Ok(outputs)
    }

    /// The transaction this spend makes, without witnesses, compute
    /// budgets or storage mass: what the engine's signing hash covers. The
    /// assembled transaction differs from it in those alone.
    pub fn unsigned(&self, kit: &MaskedSchnorrKit<'_>) -> Result<Transaction> {
        let inputs = self.coins().map(|coin| TransactionInput::new_with_compute_budget(coin.outpoint, vec![], 0, 0)).collect();
        let outputs = self
            .created(kit)?
            .into_iter()
            .map(|output| TransactionOutput::with_covenant(output.value, output.script, output.covenant))
            .collect();
        Ok(Transaction::new(TX_VERSION_TOCCATA, inputs, outputs, self.lock_time, SUBNETWORK_ID_NATIVE, 0, vec![]))
    }

    /// What the key signs for this spend: the engine's signing hash of the
    /// signing controller's input, hash type "all", over
    /// [`Spend::unsigned`]. Sign it with [`crate::sign`].
    ///
    /// Before that, the transaction is checked as the scripts will check
    /// it: the account is followed by the controller it names (kaa-account's
    /// `check_paired`), and each step stands where its script asks
    /// (`Step::check_laid_in`). This library lays the path out behind the
    /// account in its order, so a step that holds the input before it,
    /// as the spend path of a recoverable controller does, is refused
    /// behind a step that changes: a repair through a lower level.
    pub fn signing_hash(&self, kit: &MaskedSchnorrKit<'_>) -> Result<Word> {
        self.check(kit)?;
        let (tx, entries) = (self.unsigned(kit)?, self.entries());
        check_paired(&tx, &entries, &[&self.account])?;
        for (at, step) in self.path.iter().enumerate() {
            step.check_laid_in(&tx, &entries, CONTROLLER_INPUT + at)?;
        }
        Ok(signing_hash(&tx, &entries, self.signer_index())?)
    }

    fn context<'a>(&self, kit: &MaskedSchnorrKit<'_>, key: Word, signature: [u8; 64], m: Word) -> Result<TxContext<'a>> {
        let signer = &self.signer;
        let next = self.next_commitment;
        // The runtime hands over the transaction before any witness is in
        // it. Its signing hash must be the `m` that was signed.
        let sign = EntryCall::new("authorize").try_args_with(move |tx, index| {
            if signing_hash(&tx.tx, &tx.entries.iter().flatten().cloned().collect::<Vec<_>>(), index)? != m {
                return Err(SigningError::TransactionChanged);
            }
            Ok::<_, SigningError>(args![key, signature, next])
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
            .actor_input(MASKED_SCHNORR_CONTROLLER, signer.state.artifact(), sign, signer.coin.outpoint, signer.coin.utxo.clone(), 0)
            .actor_output(
                MASKED_SCHNORR_CONTROLLER,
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

    /// Build the transaction with the x-only public key `key` and
    /// `signature` over [`Spend::signing_hash`], run every input in Rusty
    /// Kaspa's script engine, and commit the measured compute budgets and
    /// storage mass. Refused unless the signing hash of the final
    /// transaction is the one signed, and unless every input passes.
    pub fn assemble(&self, kit: &MaskedSchnorrKit<'_>, key: &Word, signature: &[u8; 64]) -> Result<Transaction> {
        let m = self.signing_hash(kit)?;
        let mut tx = kit.build(&self.context(kit, *key, *signature, m)?)?;
        let entries = self.entries();
        commit_storage_mass(&mut tx, &entries)?;
        if signing_hash(&tx, &entries, self.signer_index())? != m {
            return Err(SigningError::TransactionChanged.into());
        }
        Ok(tx)
    }

    /// Assemble and require what a node's mempool would: every script
    /// passes under its committed budget, mass is within limits, and the
    /// fee reaches the default relay floor. That is this library's own
    /// arithmetic, not a node's.
    pub fn prove(&self, kit: &MaskedSchnorrKit<'_>, key: &Word, signature: &[u8; 64]) -> Result<Transaction> {
        let transaction = self.assemble(kit, key, signature)?;
        Measurement::take(&transaction, &self.entries())?.check_relay_fee()?;
        Ok(transaction)
    }
}
