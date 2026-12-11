//! Run inputs in Rusty Kaspa's script engine, and measure transactions.
//!
//! This is local execution with covenant rules on. It is not acceptance by a node: mempool policy
//! and relay are not exercised here.

use kaa_devkit_argent::engine;
use kaspa_consensus_core::{
    mass::ScriptUnits,
    tx::{Transaction, UtxoEntry},
};
use kaspa_txscript_errors::TxScriptError;

use crate::Budget;

/// Execute one input in Rusty Kaspa's script engine and return the units used.
pub fn execute_input(
    tx: &Transaction,
    entries: &[UtxoEntry],
    index: usize,
    budget: Budget,
) -> std::result::Result<u64, TxScriptError> {
    let limit = match budget {
        Budget::Committed => match tx.inputs.get(index) {
            Some(input) => input.compute_commit.allowed_script_units(),
            None => {
                return Err(TxScriptError::InvalidState(
                    "one spent UTXO entry is required per input".into(),
                ));
            }
        },
        Budget::Unlimited => ScriptUnits(u64::MAX),
    };
    engine::execute_input(tx, entries, index, limit)
}

/// Run one input with no budget limit and return its result.
pub fn run(
    tx: &Transaction,
    entries: &[UtxoEntry],
    index: usize,
) -> std::result::Result<u64, TxScriptError> {
    execute_input(tx, entries, index, Budget::Unlimited)
}

/// Assert that input `index` passes.
pub fn assert_passes(tx: &Transaction, entries: &[UtxoEntry], index: usize) {
    if let Err(error) = run(tx, entries, index) {
        panic!("input {index} failed: {error}");
    }
}

/// Assert that every input passes.
pub fn assert_accepted(tx: &Transaction, entries: &[UtxoEntry]) {
    for index in 0..entries.len() {
        assert_passes(tx, entries, index);
    }
}
