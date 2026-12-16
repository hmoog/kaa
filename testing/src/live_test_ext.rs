//! What comes back for a controller in a transaction built by hand.

use kaa_devkit_argent::{Controller, Kit, Live};
use kaspa_consensus_core::tx::TransactionOutput;

use crate::CoinTestExt;

/// What comes back for a controller in a transaction built by hand.
pub trait LiveTestExt<C: Controller> {
    /// The controller's successor holding `state`: its value under the script of `state`, in its
    /// lineage, admitted by input `input`.
    fn back(&self, kit: &Kit<'_>, state: &C, input: usize) -> TransactionOutput;
}

impl<C: Controller> LiveTestExt<C> for Live<C> {
    fn back(&self, kit: &Kit<'_>, state: &C, input: usize) -> TransactionOutput {
        self.coin.back(state.script(kit).unwrap(), self.id, input)
    }
}
