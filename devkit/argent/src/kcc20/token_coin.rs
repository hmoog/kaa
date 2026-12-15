//! A token output a spend consumes.

use kaa_devkit_wallet::{Coin, Result};
use kaspa_consensus_core::Hash;

use crate::kcc20::TokenState;

/// A token output and the state it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenCoin {
    /// The token output.
    pub coin: Coin,
    /// The KCC-20 state it holds.
    pub state: TokenState,
}

impl TokenCoin {
    /// The token this output belongs to: the covenant ID of its lineage.
    pub fn token_id(&self) -> Result<Hash> {
        self.coin
            .utxo
            .covenant_id
            .filter(|id| *id != Hash::default())
            .ok_or_else(|| "a token output carries a covenant ID".into())
    }
}
