//! The witness of an ordinary coin.

use argent_runtime::InputSigScript;
use kaspa_consensus_core::{hashing::sighash_type::SIG_HASH_ALL, sign::sign_input};

use crate::coin_test_ext::GENERATOR_SECRET;

/// The witness of an ordinary coin, for the Argent runtime.
pub trait InputSigScriptTestExt {
    /// A signature by the generator key over the whole transaction: what spends
    /// [`crate::CoinTestExt::ordinary`].
    fn ordinary() -> Self;
}

impl InputSigScriptTestExt for InputSigScript<'static> {
    fn ordinary() -> Self {
        InputSigScript::with_transaction(|tx, index| {
            sign_input(&tx.as_verifiable(), index, &GENERATOR_SECRET, SIG_HASH_ALL)
        })
    }
}
