//! The ordinary coins of the tests.

use kaa_devkit_wallet::Coin;
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, TransactionOutpoint, TransactionOutput, UtxoEntry},
};

use crate::ScriptPublicKeyTestExt;

/// The secret of the generator key, which [`ScriptPublicKeyTestExt::ordinary`] pays to: 1.
pub(crate) const GENERATOR_SECRET: [u8; 32] = {
    let mut secret = [0; 32];
    secret[31] = 1;
    secret
};

/// The ordinary coins of the tests: coins of pretended transactions, locked to
/// [`ScriptPublicKeyTestExt::ordinary`].
pub trait CoinTestExt {
    /// Output `index` of the pretended transaction `tag`.
    fn funding(tag: u8, index: u32, value: u64) -> Self;

    /// An ordinary coin of whoever builds a transaction: output 0 of the pretended transaction
    /// `tag`.
    fn ordinary(tag: u8, value: u64) -> Self;

    /// What comes back for the coin: the same value under `script`, in the lineage `id`, admitted
    /// by input `input`.
    fn back(&self, script: ScriptPublicKey, id: Hash, input: usize) -> TransactionOutput;
}

impl CoinTestExt for Coin {
    fn funding(tag: u8, index: u32, value: u64) -> Self {
        Coin {
            outpoint: TransactionOutpoint::new(Hash::from_bytes([tag; 32]), index),
            utxo: UtxoEntry::new(value, ScriptPublicKey::ordinary(), 1, false, None),
        }
    }

    fn ordinary(tag: u8, value: u64) -> Self {
        Self::funding(tag, 0, value)
    }

    fn back(&self, script: ScriptPublicKey, id: Hash, input: usize) -> TransactionOutput {
        TransactionOutput::with_covenant(
            self.utxo.amount,
            script,
            Some(CovenantBinding::new(input as u16, id)),
        )
    }
}
