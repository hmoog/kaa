//! Commit a transaction's storage mass, and run it in Rusty Kaspa's script
//! engine before anything is handed out.
//!
//! This is local execution with covenant rules on. It is not acceptance by
//! a node: mempool policy and relay are not exercised here.

use kaspa_consensus_core::{
    config::params::MAINNET_PARAMS,
    hashing::sighash::SigHashReusedValuesUnsync,
    mass::{ContextualMasses, Mass, MassCalculator, ScriptUnits},
    tx::{PopulatedTransaction, Transaction, UtxoEntry},
};
use kaspa_txscript::{
    EngineCtx, EngineFlags, TxScriptEngine, caches::Cache, covenants::CovenantsContext,
};
use kaspa_txscript_errors::TxScriptError;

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

/// Execute input `index` in Rusty Kaspa's script engine with at most
/// `limit` script units, and return the units used.
pub fn execute_input(
    tx: &Transaction,
    entries: &[UtxoEntry],
    index: usize,
    limit: ScriptUnits,
) -> std::result::Result<u64, TxScriptError> {
    if tx.inputs.len() != entries.len() || index >= entries.len() {
        return Err(TxScriptError::InvalidState(
            "one spent UTXO entry is required per input".into(),
        ));
    }
    let cache = Cache::new(0);
    let reused = SigHashReusedValuesUnsync::new();
    let populated = PopulatedTransaction::new(tx, entries.to_vec());
    let covenants = CovenantsContext::from_tx(&populated).map_err(TxScriptError::from)?;
    let input = &tx.inputs[index];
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

/// Execute every input under the budget committed in the transaction, as a
/// node enforces it, and return the units each used.
pub fn execute(
    tx: &Transaction,
    entries: &[UtxoEntry],
) -> std::result::Result<Vec<u64>, TxScriptError> {
    (0..entries.len())
        .map(|index| {
            execute_input(
                tx,
                entries,
                index,
                tx.inputs[index].compute_commit.allowed_script_units(),
            )
        })
        .collect()
}

/// The default relay floor of `tx` under mainnet parameters: 100 sompi per
/// gram of its largest normalized mass, the committed storage mass
/// included.
pub fn relay_fee_floor(tx: &Transaction) -> u64 {
    let calculator = MassCalculator::new_with_consensus_params(&MAINNET_PARAMS);
    let masses = Mass::new(
        calculator.calc_non_contextual_masses(tx),
        ContextualMasses::new(tx.storage_mass()),
    );
    masses.normalized_max(&MAINNET_PARAMS.block_mass_limits.cofactors()) * 100
}

/// What a node's mempool would require of `tx`, which spends `entries` in
/// input order: every script passes under its committed budget, and the
/// fee reaches the default relay floor. This is the library's own
/// arithmetic, not a node's.
pub fn check_relay(tx: &Transaction, entries: &[UtxoEntry]) -> Result<()> {
    execute(tx, entries)?;
    let spent: u64 = entries.iter().map(|entry| entry.amount).sum();
    let created: u64 = tx.outputs.iter().map(|output| output.value).sum();
    let paid = spent.checked_sub(created).ok_or("outputs exceed inputs")?;
    let floor = relay_fee_floor(tx);
    if paid < floor {
        return Err(format!(
            "fee of {paid} sompi is below the default relay floor of {floor} sompi"
        )
        .into());
    }
    Ok(())
}
