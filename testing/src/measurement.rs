//! What a transaction costs: its size, its mass and its relay fee floor.

use kaa_devkit_wallet::{Result, TransactionExt};
use kaspa_consensus_core::{
    config::params::MAINNET_PARAMS,
    mass::{MassCalculator, NonContextualMasses, transaction_estimated_serialized_size},
    tx::{Transaction, UtxoEntry},
};
use serde::Serialize;

/// Size and mass of one executed transaction under mainnet parameters.
#[derive(Clone, Debug, Serialize)]
pub struct Measurement {
    /// The inputs of the transaction.
    pub inputs: usize,
    /// The outputs of the transaction.
    pub outputs: usize,
    /// Its estimated serialized size in bytes.
    pub estimated_tx_bytes: u64,
    /// The length of each input's signature script, in input order.
    pub input_script_bytes: Vec<usize>,
    /// The script units each input used, in input order.
    pub script_units: Vec<u64>,
    /// Its compute mass.
    pub compute_mass: u64,
    /// Its transient mass.
    pub transient_mass: u64,
    /// Its storage mass.
    pub storage_mass: u64,
    /// What its inputs hold beyond its outputs: the fee.
    pub fee_sompi: u64,
    /// 100 sompi per gram of the largest normalized mass, storage included.
    pub relay_fee_floor_sompi: u64,
    /// Copies of this transaction that fit an otherwise empty block by mass. Mass is the only
    /// limit counted here.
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
        let script_units = tx.execute(entries)?;
        let calculator = MassCalculator::new_with_consensus_params(&MAINNET_PARAMS);
        let NonContextualMasses { compute_mass, transient_mass } =
            calculator.calc_non_contextual_masses(tx);
        let limits = MAINNET_PARAMS.block_mass_limits;
        let storage_mass = tx.storage_mass();
        let capacity = [
            (limits.compute, compute_mass),
            (limits.transient, transient_mass),
            (limits.storage, storage_mass),
        ]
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
            input_script_bytes: tx
                .inputs
                .iter()
                .map(|input| input.signature_script.len())
                .collect(),
            script_units,
            compute_mass,
            transient_mass,
            storage_mass,
            fee_sompi: spent.checked_sub(created).ok_or("outputs exceed inputs")?,
            relay_fee_floor_sompi: tx.relay_fee_floor(),
            mass_only_txs_per_block: capacity,
        })
    }
}
