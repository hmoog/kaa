//! Run transactions in Rusty Kaspa's script engine and measure them.
//!
//! This is local execution with covenant rules on. It is not acceptance by
//! a node: mempool policy and relay are not exercised here.

use kaspa_consensus_core::{
    config::params::MAINNET_PARAMS,
    hashing::sighash::SigHashReusedValuesUnsync,
    mass::{ContextualMasses, Mass, MassCalculator, NonContextualMasses, ScriptUnits, transaction_estimated_serialized_size},
    tx::{PopulatedTransaction, Transaction, UtxoEntry},
};
use kaspa_txscript::{EngineCtx, EngineFlags, TxScriptEngine, caches::Cache, covenants::CovenantsContext};
use kaspa_txscript_errors::TxScriptError;
use serde::Serialize;

use crate::Result;

/// Compute and commit the contextual storage mass, then finalize the ID.
pub fn commit_storage_mass(tx: &mut Transaction, entries: &[UtxoEntry]) -> Result<()> {
    let calculator = MassCalculator::new_with_consensus_params(&MAINNET_PARAMS);
    let storage = calculator
        .calc_contextual_masses(&PopulatedTransaction::new(tx, entries.to_vec()))
        .ok_or("invalid storage mass")?
        .storage_mass;
    if storage > MAINNET_PARAMS.block_mass_limits.storage {
        return Err("transaction exceeds the storage mass limit".into());
    }
    tx.set_storage_mass(storage);
    tx.finalize();
    Ok(())
}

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
    if tx.inputs.len() != entries.len() || index >= entries.len() {
        return Err(TxScriptError::InvalidState("one spent UTXO entry is required per input".into()));
    }
    let cache = Cache::new(0);
    let reused = SigHashReusedValuesUnsync::new();
    let populated = PopulatedTransaction::new(tx, entries.to_vec());
    let covenants = CovenantsContext::from_tx(&populated).map_err(TxScriptError::from)?;
    let input = &tx.inputs[index];
    let limit = match budget {
        Budget::Committed => input.compute_commit.allowed_script_units(),
        Budget::Unlimited => ScriptUnits(u64::MAX),
    };
    let mut vm = TxScriptEngine::from_transaction_input_with_script_units_limit(
        &populated,
        input,
        index,
        &entries[index],
        EngineCtx::new(&cache).with_reused(&reused).with_covenants_ctx(&covenants),
        EngineFlags::default(),
        limit,
    );
    vm.execute()?;
    Ok(vm.used_script_units().0)
}

/// Execute every input under its committed budget.
pub fn execute(tx: &Transaction, entries: &[UtxoEntry]) -> std::result::Result<Vec<u64>, TxScriptError> {
    (0..entries.len()).map(|index| execute_input(tx, entries, index, Budget::Committed)).collect()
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

    /// Execute every input of `tx` and measure it.
    pub fn take(tx: &Transaction, entries: &[UtxoEntry]) -> Result<Self> {
        let script_units = execute(tx, entries)?;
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
        let masses = Mass::new(NonContextualMasses { compute_mass, transient_mass }, ContextualMasses::new(storage_mass));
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
            relay_fee_floor_sompi: masses.normalized_max(&limits.cofactors()) * 100,
            mass_only_txs_per_block: capacity,
        })
    }
}
