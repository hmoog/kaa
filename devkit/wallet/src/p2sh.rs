//! Pay to script hash in Kaspa's own types.

use kaa_core_account::RedeemScript;
use kaspa_addresses::Prefix;
use kaspa_consensus_core::tx::ScriptPublicKey;
use kaspa_txscript::{extract_script_pub_key_address, script_class::ScriptClass};

/// A script as an output that pays to its hash: its script public key and its address, in Kaspa's
/// types.
pub trait P2sh: RedeemScript {
    /// The script public key that pays to the script's hash.
    fn script_public_key(&self) -> ScriptPublicKey {
        let script = self.pay_to_script_hash_script().to_vec();
        ScriptPublicKey::from_vec(ScriptClass::ScriptHash.version(), script)
    }

    /// The address of [`P2sh::script_public_key`] on the network of `prefix`.
    fn p2sh_address(&self, prefix: Prefix) -> kaspa_addresses::Address {
        extract_script_pub_key_address(&self.script_public_key(), prefix)
            .expect("a P2SH script has an address")
    }
}

impl<T: RedeemScript + ?Sized> P2sh for T {}
