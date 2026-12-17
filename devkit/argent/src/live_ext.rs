//! What the kit adds to one live output of a controller.

use kaa_devkit_wallet::{Live, Result};
use kaspa_consensus_core::tx::Transaction;

use crate::{Controller, Kit};

/// What the kit adds to a [`Live`] output of a controller.
pub trait LiveExt<C>: Sized {
    /// Whether this is the live output it claims to be: it carries its covenant ID and holds its
    /// script with its state.
    fn check(&self, kit: &Kit<'_>) -> Result<()>;

    /// The controller after the transaction `tx` that spent it and leaves it holding `next`: its
    /// successor is the one output bound to its input under its covenant ID, wherever it stands.
    fn successor(&self, next: &C, tx: &Transaction) -> Result<Self>;
}

impl<C: Controller> LiveExt<C> for Live<C> {
    fn check(&self, kit: &Kit<'_>) -> Result<()> {
        self.coin.check_live(self.id, &self.state.script_public_key(kit)?, C::NAME)
    }

    fn successor(&self, next: &C, tx: &Transaction) -> Result<Self> {
        let coin = self.coin.successor(tx, self.id, C::NAME)?;
        Ok(Live { id: self.id, coin, state: next.clone() })
    }
}
