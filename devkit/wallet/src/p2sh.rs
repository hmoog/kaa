//! The scripts of kaa-core-account in Kaspa's own types.

use kaa_core_account::{Account, Address};
use kaspa_addresses::Prefix;
use kaspa_consensus_core::tx::ScriptPublicKey;
use kaspa_txscript::{extract_script_pub_key_address, script_class::ScriptClass};

/// A script of kaa-core-account as an output that pays to its hash: its script public key and its
/// address, in Kaspa's types.
pub trait P2sh {
    /// The script public key that pays to the script's hash.
    fn script_public_key(&self) -> ScriptPublicKey;

    /// The address of [`P2sh::script_public_key`] on the network of `prefix`.
    fn p2sh(&self, prefix: Prefix) -> kaspa_addresses::Address {
        extract_script_pub_key_address(&self.script_public_key(), prefix)
            .expect("a P2SH script has an address")
    }
}

impl P2sh for Account {
    fn script_public_key(&self) -> ScriptPublicKey {
        ScriptPublicKey::from_vec(
            ScriptClass::ScriptHash.version(),
            self.pay_to_script_hash().to_vec(),
        )
    }
}

impl P2sh for Address {
    fn script_public_key(&self) -> ScriptPublicKey {
        ScriptPublicKey::from_vec(
            ScriptClass::ScriptHash.version(),
            self.pay_to_script_hash().to_vec(),
        )
    }
}
