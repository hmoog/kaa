//! The exact bytes a one-time key signs for this controller, and the
//! helper signature that ties them to the transaction.
//!
//! `contracts/ots_controller.ag` rebuilds the message from its witness and
//! from transaction introspection. The encodings here must match it
//! exactly. `docs/protocol.md` specifies each field.

use kaa_account::Word;

pub const SPEND_TAG: &[u8] = b"KOA1/spend";
/// The tag and five 32-byte words.
pub const MESSAGE_BYTES: usize = SPEND_TAG.len() + 5 * 32;
/// One signed message.
pub type MessageBytes = [u8; MESSAGE_BYTES];

/// The private key of the helper key: 1. It is public by design and
/// authorizes nothing. Anyone can sign with it. A helper signature only
/// shows the script that the `m` of a witness is the engine's signing hash
/// of the transaction (docs/security.md).
pub const HELPER_SECRET: Word = {
    let mut secret = [0; 32];
    secret[31] = 1;
    secret
};

/// The helper key's x-only public key, as the script holds it: the x
/// coordinate of the secp256k1 generator.
pub const HELPER_PUBLIC_KEY: Word = [
    0x79, 0xbe, 0x66, 0x7e, 0xf9, 0xdc, 0xbb, 0xac, 0x55, 0xa0, 0x62, 0x95, 0xce, 0x87, 0x0b, 0x07, 0x02, 0x9b, 0xfc, 0xdb, 0x2d,
    0xce, 0x28, 0xd9, 0x59, 0xf2, 0x81, 0x5b, 0x16, 0xf8, 0x17, 0x98,
];

/// Why [`SpendMessage::bytes`] refuses a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageError {
    ZeroWord(&'static str),
    /// The guard would stay in place. A one-time key signs once.
    GuardUnchanged,
}

impl std::fmt::Display for MessageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ZeroWord(name) => write!(f, "{name} must be nonzero"),
            Self::GuardUnchanged => write!(f, "a one-time guard cannot stay in place"),
        }
    }
}

impl std::error::Error for MessageError {}

/// The helper signature over `m`: BIP-340 by [`HELPER_SECRET`], without
/// auxiliary randomness, so the same `m` always gives the same 64 bytes.
/// The script appends the hash type byte itself. It stays a function: the
/// helper key is public and authorizes nothing, so this is a function of
/// `m` alone.
pub fn helper_signature(m: &Word) -> [u8; 64] {
    let keypair = secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, &HELPER_SECRET).expect("1 is a valid secret key");
    secp256k1::SECP256K1.sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(*m), &keypair).serialize()
}

/// The message one signature covers. Fixed length, so it needs no framing.
///
/// It names the controller that signs, the account it acts for, the guard
/// the key opens, the guard the controller holds afterwards and the
/// engine's signing hash of the controller's input. That hash covers the
/// account and every controller between the account and this one too:
/// their outpoints as inputs and their successors, scripts included, as
/// outputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpendMessage {
    /// The covenant ID of the controller that signs.
    pub controller_id: Word,
    /// The account's covenant ID.
    pub account_id: Word,
    pub guard: Word,
    /// The guard the controller's successor will hold.
    pub previous: Word,
    /// The engine's signing hash of the controller's input, hash type
    /// "all": the `m` of the witness (kaa-account's `spend::signing_hash`).
    pub sighash: Word,
}

impl SpendMessage {
    /// `"KOA1/spend" || controller || account || guard || previous || m`
    ///
    /// The signature is upstream's: over `BLAKE3("KOC2/msg" || salt ||
    /// these bytes)`, which is what [`kaspa_ots_chain::ots::SigningKey::sign_v2`]
    /// computes.
    pub fn bytes(&self) -> Result<[u8; MESSAGE_BYTES], MessageError> {
        for (word, name) in [
            (&self.controller_id, "controller ID"),
            (&self.account_id, "account ID"),
            (&self.guard, "guard"),
            (&self.previous, "successor guard"),
        ] {
            if *word == [0; 32] {
                return Err(MessageError::ZeroWord(name));
            }
        }
        if self.previous == self.guard {
            return Err(MessageError::GuardUnchanged);
        }
        let mut bytes = [0; MESSAGE_BYTES];
        let mut at = 0;
        for part in [SPEND_TAG, &self.controller_id, &self.account_id, &self.guard, &self.previous, &self.sighash] {
            bytes[at..at + part.len()].copy_from_slice(part);
            at += part.len();
        }
        debug_assert_eq!(at, MESSAGE_BYTES);
        Ok(bytes)
    }
}
