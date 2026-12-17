//! A script that outputs pay to by its hash, as Kaspa writes pay to script hash: the script public
//! key that holds the script's hash, and the signature script that reveals the script.

use kaspa_hashes::blake2b_simd::Params;

use crate::opcodes::{OpBlake2b, OpData32, OpEqual, OpPushData1};

/// A script that outputs pay to by its hash.
pub trait RedeemScript {
    /// The script's bytes.
    fn redeem_script(&self) -> &[u8];

    /// The script's hash: what a P2SH script public key holds of it.
    fn script_hash(&self) -> [u8; SCRIPT_HASH_LEN] {
        let hash = Params::new().hash_length(SCRIPT_HASH_LEN).hash(self.redeem_script());
        let mut bytes = [0; SCRIPT_HASH_LEN];
        bytes.copy_from_slice(hash.as_bytes());
        bytes
    }

    /// The script public key, of version 0, that pays to the script's hash.
    fn pay_to_script_hash_script(&self) -> [u8; SCRIPT_PUBLIC_KEY_LEN] {
        let mut script = [OpBlake2b; SCRIPT_PUBLIC_KEY_LEN];
        script[1] = OpData32;
        script[2..SCRIPT_PUBLIC_KEY_LEN - 1].copy_from_slice(&self.script_hash());
        script[SCRIPT_PUBLIC_KEY_LEN - 1] = OpEqual;
        script
    }

    /// The signature script that spends a P2SH output of the script, of 2 to 255 bytes: `witness`,
    /// then the push of the script. `N` is its length
    /// ([`pay_to_script_hash_signature_script_len`]), checked.
    fn pay_to_script_hash_signature_script<const N: usize>(&self, witness: &[u8]) -> [u8; N] {
        let redeem_script = self.redeem_script();
        let len = redeem_script.len();
        assert_eq!(
            pay_to_script_hash_signature_script_len(witness.len(), len),
            N,
            "a signature script is as long as its parts"
        );
        let push = [OpPushData1, len as u8];
        let push = &push[push.len() - push_len(len)..];

        let mut script = [0; N];
        let mut end = 0;
        for part in [witness, push, redeem_script] {
            script[end..end + part.len()].copy_from_slice(part);
            end += part.len();
        }
        script
    }
}

impl RedeemScript for [u8] {
    fn redeem_script(&self) -> &[u8] {
        self
    }
}

/// The length of the signature script that spends a P2SH output with a witness of `witness` bytes
/// and a redeem script of `redeem_script` bytes, 2 to 255.
pub const fn pay_to_script_hash_signature_script_len(
    witness: usize,
    redeem_script: usize,
) -> usize {
    witness + push_len(redeem_script) + redeem_script
}

/// The length of the opcodes that push a redeem script of `len` bytes, 2 to 255: up to 75 bytes,
/// the length is the opcode; above, `OpPushData1` and the length.
const fn push_len(len: usize) -> usize {
    assert!(2 <= len && len <= 255, "a redeem script here is 2 to 255 bytes");
    if len <= 75 { 1 } else { 2 }
}

/// The length of a script's hash.
const SCRIPT_HASH_LEN: usize = 32;

/// The length of a P2SH script public key: `OpBlake2b`, the push of the hash, `OpEqual`.
const SCRIPT_PUBLIC_KEY_LEN: usize = 3 + SCRIPT_HASH_LEN;
