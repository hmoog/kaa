//! The token coins of the tests.

use kaa_devkit_argent::kcc20::{TokenCoin, TokenState};
use kaa_devkit_wallet::Coin;
use kaspa_consensus_core::tx::Transaction;

/// The token coins of the tests.
pub trait TokenCoinTestExt {
    /// The token output `index` of `tx`, holding `state`.
    fn from_output(tx: &Transaction, index: u32, state: TokenState) -> Self;
}

impl TokenCoinTestExt for TokenCoin {
    fn from_output(tx: &Transaction, index: u32, state: TokenState) -> Self {
        TokenCoin { coin: Coin::from_output(tx, index).unwrap(), state }
    }
}
