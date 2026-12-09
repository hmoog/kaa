//! The exact bytes a one-time key signs for this controller, and the
//! helper signature that ties them to the transaction.
//!
//! `contracts/ots_controller.ag` rebuilds the message from its witness and
//! from transaction introspection. The encodings here must match it
//! exactly. `docs/protocol.md` specifies each field.

use kaa_account::Word;
use kaspa_consensus_core::{
    constants::MAX_SOMPI,
    hashing::{
        sighash::{SigHashReusedValuesUnsync, calc_schnorr_signature_hash},
        sighash_type::SIG_HASH_ALL,
    },
    tx::{PopulatedTransaction, Transaction, TransactionOutpoint, UtxoEntry},
};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageError {
    DuplicateInput(TransactionOutpoint),
    AmountOutOfRange,
    /// Inputs do not cover outputs, so no valid transaction spends them.
    Overspend,
    EntryCountMismatch,
    ZeroWord(&'static str),
    /// The guard would stay in place. A one-time key signs once.
    GuardUnchanged,
    /// The transaction's signing hash is not the one that was signed.
    TransactionChanged,
}

impl std::fmt::Display for MessageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateInput(point) => write!(f, "outpoint {point} appears twice"),
            Self::AmountOutOfRange => write!(f, "an amount is zero or exceeds the Kaspa supply"),
            Self::Overspend => write!(f, "outputs exceed inputs"),
            Self::EntryCountMismatch => write!(f, "one spent UTXO entry is required per input"),
            Self::ZeroWord(name) => write!(f, "{name} must be nonzero"),
            Self::GuardUnchanged => write!(f, "a one-time guard cannot stay in place"),
            Self::TransactionChanged => write!(f, "the transaction differs from the one signed"),
        }
    }
}

impl std::error::Error for MessageError {}

/// The engine's signing hash of input `index` of `tx`, with hash type
/// "all": what `OpCheckSig` checks the helper signature against, and so
/// the `m` of the witness. `entries` are the spent UTXOs in input order.
///
/// It does not cover the witnesses, the committed compute budgets or the
/// storage mass, so it can be taken before they are set.
pub fn signing_hash(tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Result<Word, MessageError> {
    if tx.inputs.len() != entries.len() || index >= entries.len() {
        return Err(MessageError::EntryCountMismatch);
    }
    let reused = SigHashReusedValuesUnsync::new();
    Ok(calc_schnorr_signature_hash(&PopulatedTransaction::new(tx, entries.to_vec()), index, SIG_HASH_ALL, &reused).as_bytes())
}

/// The helper signature over `m`: BIP-340 by [`HELPER_SECRET`], without
/// auxiliary randomness, so the same `m` always gives the same 64 bytes.
/// The script appends the hash type byte itself.
pub fn helper_signature(m: &Word) -> [u8; 64] {
    let keypair = secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, &HELPER_SECRET).expect("1 is a valid secret key");
    secp256k1::SECP256K1.sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(*m), &keypair).serialize()
}

/// Sompi the inputs of `tx` hold beyond its outputs: the miner's fee.
/// Refused for a transaction no node would accept: an outpoint spent
/// twice, an amount out of range, or outputs beyond the inputs.
pub fn fee(tx: &Transaction, entries: &[UtxoEntry]) -> Result<u64, MessageError> {
    fn total(values: impl Iterator<Item = u64>) -> Result<u64, MessageError> {
        let mut sum = 0u64;
        for value in values {
            if value == 0 || value > MAX_SOMPI {
                return Err(MessageError::AmountOutOfRange);
            }
            sum = sum.checked_add(value).filter(|sum| *sum <= MAX_SOMPI).ok_or(MessageError::AmountOutOfRange)?;
        }
        Ok(sum)
    }
    if tx.inputs.len() != entries.len() {
        return Err(MessageError::EntryCountMismatch);
    }
    for (index, input) in tx.inputs.iter().enumerate() {
        if tx.inputs[..index].iter().any(|earlier| earlier.previous_outpoint == input.previous_outpoint) {
            return Err(MessageError::DuplicateInput(input.previous_outpoint));
        }
    }
    let spent = total(entries.iter().map(|entry| entry.amount))?;
    let created = total(tx.outputs.iter().map(|output| output.value))?;
    spent.checked_sub(created).ok_or(MessageError::Overspend)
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
    /// "all": the `m` of the witness ([`signing_hash`]).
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
