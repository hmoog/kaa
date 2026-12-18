//! The inputs and the outputs of a transaction that is not built yet.

use kaspa_consensus_core::tx::{Transaction, TransactionOutput, UtxoEntry};

use crate::{Input, raw};

/// The inputs and the outputs of a transaction that is not built yet.
#[derive(Clone)]
pub struct Layout {
    /// The inputs, in order.
    pub inputs: Vec<Input>,
    /// The outputs, in order.
    pub outputs: Vec<TransactionOutput>,
}

impl Layout {
    /// A layout in which each input of `pairs` stands beside what comes back for it at the output
    /// of the same index.
    pub fn paired(pairs: Vec<(Input, TransactionOutput)>) -> Self {
        let (inputs, outputs) = pairs.into_iter().unzip();
        Self { inputs, outputs }
    }

    /// The transaction of the layout and its spent entries ([`raw`]).
    pub fn build(&self) -> (Transaction, Vec<UtxoEntry>) {
        raw(&self.inputs, &self.outputs)
    }
}
