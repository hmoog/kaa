//! Run inputs in Rusty Kaspa's script engine, and measure transactions.
//!
//! This is local execution with covenant rules on. It is not acceptance by
//! a node: mempool policy and relay are not exercised here.

use kaa_account::Result;
use kaa_devkit_argent::engine::{self, relay_fee_floor};
use kaspa_consensus_core::{
    config::params::MAINNET_PARAMS,
    mass::{MassCalculator, NonContextualMasses, ScriptUnits, transaction_estimated_serialized_size},
    tx::{Transaction, UtxoEntry},
};
use kaspa_txscript_errors::TxScriptError;
use serde::Serialize;

/// How many script units an input may use when it is executed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Budget {
    /// The budget committed in the transaction, as a node enforces it.
    Committed,
    /// No limit. Tests use this to see why a mutated script fails.
    Unlimited,
}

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
            None => return Err(TxScriptError::InvalidState("one spent UTXO entry is required per input".into())),
        },
        Budget::Unlimited => ScriptUnits(u64::MAX),
    };
    engine::execute_input(tx, entries, index, limit)
}

/// Run one input with no budget limit and return its result.
pub fn run(tx: &Transaction, entries: &[UtxoEntry], index: usize) -> std::result::Result<u64, TxScriptError> {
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

/// Size and mass of one executed transaction under mainnet parameters.
#[derive(Clone, Debug, Serialize)]
pub struct Measurement {
    pub inputs: usize,
    pub outputs: usize,
    pub estimated_tx_bytes: u64,
    pub input_script_bytes: Vec<usize>,
    pub script_units: Vec<u64>,
    pub compute_mass: u64,
    pub transient_mass: u64,
    pub storage_mass: u64,
    pub fee_sompi: u64,
    /// 100 sompi per gram of the largest normalized mass, storage included.
    pub relay_fee_floor_sompi: u64,
    /// Copies of this transaction that fit an otherwise empty block by mass.
    /// Mass is the only limit counted here.
    pub mass_only_txs_per_block: u64,
}

impl Measurement {
    /// Whether the fee reaches the default relay floor.
    pub fn check_relay_fee(&self) -> Result<()> {
        if self.fee_sompi < self.relay_fee_floor_sompi {
            return Err(format!(
                "fee of {} sompi is below the default relay floor of {} sompi",
                self.fee_sompi, self.relay_fee_floor_sompi
            )
            .into());
        }
        Ok(())
    }

    /// Execute every input of `tx` under its committed budget and measure it.
    pub fn take(tx: &Transaction, entries: &[UtxoEntry]) -> Result<Self> {
        let script_units = engine::execute(tx, entries)?;
        let calculator = MassCalculator::new_with_consensus_params(&MAINNET_PARAMS);
        let NonContextualMasses { compute_mass, transient_mass } = calculator.calc_non_contextual_masses(tx);
        let limits = MAINNET_PARAMS.block_mass_limits;
        let storage_mass = tx.storage_mass();
        let capacity = [(limits.compute, compute_mass), (limits.transient, transient_mass), (limits.storage, storage_mass)]
            .into_iter()
            .filter_map(|(limit, used)| limit.checked_div(used))
            .min()
            .unwrap_or_default();
        let spent: u64 = entries.iter().map(|entry| entry.amount).sum();
        let created: u64 = tx.outputs.iter().map(|output| output.value).sum();
        Ok(Self {
            inputs: tx.inputs.len(),
            outputs: tx.outputs.len(),
            estimated_tx_bytes: transaction_estimated_serialized_size(tx),
            input_script_bytes: tx.inputs.iter().map(|input| input.signature_script.len()).collect(),
            script_units,
            compute_mass,
            transient_mass,
            storage_mass,
            fee_sompi: spent.checked_sub(created).ok_or("outputs exceed inputs")?,
            relay_fee_floor_sompi: relay_fee_floor(tx),
            mass_only_txs_per_block: capacity,
        })
    }
}
