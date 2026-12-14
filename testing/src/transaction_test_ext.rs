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
use kaspa_txscript_errors::TxScriptError;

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
