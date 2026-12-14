//! Pay to script hash, as Kaspa writes it: the script public key that holds a script's hash, and
//! the signature script that reveals the script.

use kaspa_hashes::blake2b_simd::Params;

use crate::opcodes::{OpBlake2b, OpData32, OpEqual, OpPushData1};

/// The length of a P2SH script public key: `OpBlake2b`, the push of a 32-byte hash, `OpEqual`.
pub const SCRIPT_PUBLIC_KEY_LEN: usize = 35;

/// The script public key, of version 0, that pays to the hash of `redeem_script`.
pub fn script_public_key(redeem_script: &[u8]) -> [u8; SCRIPT_PUBLIC_KEY_LEN] {
    let hash = Params::new().hash_length(32).hash(redeem_script);
    let mut script = [OpBlake2b; SCRIPT_PUBLIC_KEY_LEN];
    script[1] = OpData32;
    script[2..SCRIPT_PUBLIC_KEY_LEN - 1].copy_from_slice(hash.as_bytes());
    script[SCRIPT_PUBLIC_KEY_LEN - 1] = OpEqual;
    script
}

/// The length of the signature script of a witness of `witness` bytes and a redeem script of
/// `redeem_script` bytes, 2 to 255.
pub const fn signature_script_len(witness: usize, redeem_script: usize) -> usize {
    witness + push_len(redeem_script) + redeem_script
}

/// The signature script that spends a P2SH output of `redeem_script`, of 2 to 255 bytes: `witness`,
/// then the push of the script. `N` is its length ([`signature_script_len`]), checked.
pub fn signature_script<const N: usize>(witness: &[u8], redeem_script: &[u8]) -> [u8; N] {
    let len = redeem_script.len();
    assert_eq!(
        signature_script_len(witness.len(), len),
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

/// The length of the opcodes that push a redeem script of `len` bytes, 2 to 255: up to 75 bytes,
/// the length is the opcode; above, `OpPushData1` and the length.
const fn push_len(len: usize) -> usize {
    assert!(2 <= len && len <= 255, "a redeem script here is 2 to 255 bytes");
    if len <= 75 { 1 } else { 2 }
}
