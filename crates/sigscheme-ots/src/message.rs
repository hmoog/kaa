//! The exact bytes a one-time key signs for this sigscheme, and the
//! helper signature that ties them to the transaction.
//!
//! `contracts/sigscheme.ag` rebuilds the message from its witness and from
//! transaction introspection. The encodings here must match it exactly.
//! `docs/protocol.md` specifies each field.

use kaa_devkit_argent::Word;

mod message_bytes;
mod message_error;
mod spend_message;

pub use message_bytes::MessageBytes;
pub use message_error::MessageError;
pub use spend_message::SpendMessage;

/// Five 32-byte words.
pub const MESSAGE_BYTES: usize = 5 * 32;

/// The private key of the helper key: 1. It is public by design and
/// approves nothing. Anyone can sign with it. A helper signature only
/// shows the script that the `m` of a witness is the engine's signing hash
/// of the transaction (docs/protocol.md).
pub const HELPER_SECRET: Word = {
    let mut secret = [0; 32];
    secret[31] = 1;
    secret
};

/// The helper key's x-only public key, as the script holds it: the x
/// coordinate of the secp256k1 generator.
pub const HELPER_PUBLIC_KEY: Word = [
    0x79, 0xbe, 0x66, 0x7e, 0xf9, 0xdc, 0xbb, 0xac, 0x55, 0xa0, 0x62, 0x95, 0xce, 0x87, 0x0b, 0x07,
    0x02, 0x9b, 0xfc, 0xdb, 0x2d, 0xce, 0x28, 0xd9, 0x59, 0xf2, 0x81, 0x5b, 0x16, 0xf8, 0x17, 0x98,
];

/// The helper signature over `m`: BIP-340 by [`HELPER_SECRET`], without
/// auxiliary randomness, so the same `m` always gives the same 64 bytes.
/// The script appends the hash type byte itself. It stays a function: the
/// helper key is public and approves nothing, so this is a function of
/// `m` alone.
pub fn helper_signature(m: &Word) -> [u8; 64] {
    let keypair = secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, &HELPER_SECRET)
        .expect("1 is a valid secret key");
    secp256k1::SECP256K1
        .sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(*m), &keypair)
        .serialize()
}
