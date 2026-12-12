//! Pay to script hash, as Kaspa writes it: the script public key that holds a script's hash, and
//! the signature script that reveals the script.

use kaa_asm::opcodes::{OpBlake2b, OpData32, OpEqual, OpPushData1};
use kaspa_hashes::blake2b_simd::Params;

/// The length of a P2SH script public key: `OpBlake2b`, the push of a 32-byte hash, `OpEqual`.
pub(crate) const LEN: usize = 35;

/// The script public key, of version 0, that pays to the hash of `redeem_script`.
pub(crate) fn pay_to_script_hash(redeem_script: &[u8]) -> [u8; LEN] {
    let hash = Params::new().hash_length(32).hash(redeem_script);
    let mut script = [OpBlake2b; LEN];
    script[1] = OpData32;
    script[2..LEN - 1].copy_from_slice(hash.as_bytes());
    script[LEN - 1] = OpEqual;
    script
}

/// The signature script that spends a P2SH output of `redeem_script`, of 2 to 255 bytes: `witness`,
/// then the push of the script. `N` is its length, checked.
pub(crate) fn signature_script<const N: usize>(witness: &[u8], redeem_script: &[u8]) -> [u8; N] {
    // Up to 75 bytes, the length is the opcode of the push; above, `OpPushData1` takes it.
    let len = redeem_script.len();
    assert!((2..=255).contains(&len), "a redeem script here is 2 to 255 bytes");
    let push = [OpPushData1, len as u8];
    let push = if len <= 75 { &push[1..] } else { &push[..] };

    let mut script = [0; N];
    let mut end = 0;
    for part in [witness, push, redeem_script] {
        script[end..end + part.len()].copy_from_slice(part);
        end += part.len();
    }
    assert_eq!(end, N, "a signature script is as long as its parts");
    script
}
