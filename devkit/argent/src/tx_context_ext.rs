//! What the kit reads off an Argent transaction context.

use argent_runtime::{ContextInput, TxContext};
use kaspa_consensus_core::tx::UtxoEntry;

/// What the kit reads off a [`TxContext`].
pub trait TxContextExt {
    /// The UTXO entries the context spends, in input order: what the script engine runs its
    /// transaction against.
    fn entries(&self) -> Vec<UtxoEntry>;
}

impl TxContextExt for TxContext<'_> {
    fn entries(&self) -> Vec<UtxoEntry> {
        self.inputs
            .iter()
            .map(|input| match input {
                ContextInput::Actor(input) | ContextInput::UnboundActor(input) => {
                    input.utxo.clone()
                }
                ContextInput::Ordinary(input) => input.utxo.clone(),
            })
            .collect()
    }
}
