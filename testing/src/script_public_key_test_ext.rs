//! The ordinary scripts of the tests.

use kaspa_addresses::{Address, Prefix, Version};
use kaspa_consensus_core::tx::ScriptPublicKey;
use kaspa_txscript::pay_to_address_script;

/// The ordinary scripts of the tests: public keys whose secrets everyone knows.
pub trait ScriptPublicKeyTestExt {
    /// The script of the well-known secp256k1 generator key. Anyone can spend it.
    fn ordinary() -> Self;

    /// A second ordinary script, distinct from [`ScriptPublicKeyTestExt::ordinary`]: the key of
    /// twice the generator.
    fn other() -> Self;
}

impl ScriptPublicKeyTestExt for ScriptPublicKey {
    fn ordinary() -> Self {
        let key = hex::decode("79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798")
            .unwrap();
        pay_to_address_script(&Address::new(Prefix::Testnet, Version::PubKey, &key))
    }

    fn other() -> Self {
        let key = hex::decode("c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5")
            .unwrap();
        pay_to_address_script(&Address::new(Prefix::Testnet, Version::PubKey, &key))
    }
}
