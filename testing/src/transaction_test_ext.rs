//! What a test does with a transaction: run its inputs in Rusty Kaspa's script engine, and sign an
//! ordinary input.
//!
//! This is local execution with covenant rules on. It is not acceptance by a node: mempool policy
//! and relay are not exercised here.

use kaa_devkit_wallet::TransactionExt;
use kaspa_consensus_core::{
    hashing::sighash_type::SIG_HASH_ALL,
    mass::ScriptUnits,
    sign::sign_input,
    tx::{PopulatedTransaction, Transaction, UtxoEntry},
};
use kaspa_txscript::covenants::CovenantsContext;
use kaspa_txscript_errors::{CovenantsError, TxScriptError};

use crate::{Budget, coin_test_ext::GENERATOR_SECRET};

/// What a test does with a transaction: run its inputs in Rusty Kaspa's script engine, and sign an
/// ordinary input.
pub trait TransactionTestExt {
    /// Run input `index` under `budget` and return the script units it used.
    fn run_with(
        &self,
        entries: &[UtxoEntry],
        index: usize,
        budget: Budget,
    ) -> Result<u64, TxScriptError>;

    /// Run input `index` with no budget limit and return the script units it used.
    fn run(&self, entries: &[UtxoEntry], index: usize) -> Result<u64, TxScriptError>;

    /// Assert that input `index` passes.
    fn assert_passes(&self, entries: &[UtxoEntry], index: usize);

    /// Assert that every input passes.
    fn assert_accepted(&self, entries: &[UtxoEntry]);

    /// Whether the covenant bindings of the transaction are well formed: every bound output
    /// continues the covenant of the input that admits it, or starts one. A transaction that is not
    /// well bound runs no script at all, so its failure says nothing about any script.
    fn well_bound(&self, entries: &[UtxoEntry]) -> Result<(), String>;

    /// Assert that the transaction is well bound ([`TransactionTestExt::well_bound`]).
    fn assert_well_bound(&self, entries: &[UtxoEntry]);

    /// Assert that input `index` is rejected by its own script: a failed `require`, or a read of an
    /// input or an output the transaction does not have. The transaction has to be well bound, so
    /// that a script ran.
    fn assert_rejected(&self, entries: &[UtxoEntry], index: usize);

    /// Assert that exactly the inputs in `refusing` are rejected by their own scripts and that
    /// every other input passes. This is how a test says which script refuses a transaction.
    fn assert_refused_by(&self, entries: &[UtxoEntry], refusing: &[usize]);

    /// Sign input `index`, which spends [`crate::ScriptPublicKeyTestExt::ordinary`], over the whole
    /// transaction.
    fn sign_ordinary(&mut self, entries: &[UtxoEntry], index: usize);
}

impl TransactionTestExt for Transaction {
    fn run_with(
        &self,
        entries: &[UtxoEntry],
        index: usize,
        budget: Budget,
    ) -> Result<u64, TxScriptError> {
        let limit = match budget {
            Budget::Committed => match self.inputs.get(index) {
                Some(input) => input.compute_commit.allowed_script_units(),
                None => {
                    return Err(TxScriptError::InvalidState(
                        "one spent UTXO entry is required per input".into(),
                    ));
                }
            },
            Budget::Unlimited => ScriptUnits(u64::MAX),
        };
        self.execute_input(entries, index, limit)
    }

    fn run(&self, entries: &[UtxoEntry], index: usize) -> Result<u64, TxScriptError> {
        self.run_with(entries, index, Budget::Unlimited)
    }

    fn assert_passes(&self, entries: &[UtxoEntry], index: usize) {
        if let Err(error) = self.run(entries, index) {
            panic!("input {index} failed: {error}");
        }
    }

    fn assert_accepted(&self, entries: &[UtxoEntry]) {
        for index in 0..entries.len() {
            self.assert_passes(entries, index);
        }
    }

    fn well_bound(&self, entries: &[UtxoEntry]) -> Result<(), String> {
        CovenantsContext::from_tx(&PopulatedTransaction::new(self, entries.to_vec()))
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn assert_well_bound(&self, entries: &[UtxoEntry]) {
        if let Err(error) = self.well_bound(entries) {
            panic!("the transaction is not well bound, so no script runs: {error}");
        }
    }

    fn assert_rejected(&self, entries: &[UtxoEntry], index: usize) {
        self.assert_well_bound(entries);
        match self.run(entries, index) {
            Ok(_) => panic!("input {index} unexpectedly passed"),
            Err(error) => assert!(
                matches!(
                    error,
                    TxScriptError::VerifyError
                        | TxScriptError::EvalFalse
                        | TxScriptError::InvalidInputIndex(..)
                        | TxScriptError::InvalidOutputIndex(..)
                        | TxScriptError::CovenantsError(
                            CovenantsError::InvalidAuthCovOutIndex(..)
                                | CovenantsError::InvalidCovInIndex(..)
                                | CovenantsError::InvalidCovOutIndex(..)
                        )
                ),
                "input {index} failed for an unexpected reason: {error}"
            ),
        }
    }

    fn assert_refused_by(&self, entries: &[UtxoEntry], refusing: &[usize]) {
        assert!(
            !refusing.is_empty() && refusing.iter().all(|index| *index < entries.len()),
            "name the inputs that refuse"
        );
        for index in 0..entries.len() {
            if refusing.contains(&index) {
                self.assert_rejected(entries, index);
            } else {
                self.assert_passes(entries, index);
            }
        }
    }

    fn sign_ordinary(&mut self, entries: &[UtxoEntry], index: usize) {
        let script = sign_input(
            &PopulatedTransaction::new(self, entries.to_vec()),
            index,
            &GENERATOR_SECRET,
            SIG_HASH_ALL,
        );
        self.inputs[index].signature_script = script;
        self.finalize();
    }
}
