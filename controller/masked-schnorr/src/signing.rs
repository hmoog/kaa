//! The commitment to a key, and the signature a spend carries.
//!
//! `contracts/masked_schnorr_controller.ag` computes the same commitment
//! from its witness and checks the same signature with `OpCheckSig`.
//! `docs/protocol.md` gives the bytes.

use kaa_account::Word;
use kaspa_consensus_core::{
    hashing::{
        sighash::{SigHashReusedValuesUnsync, calc_schnorr_signature_hash},
        sighash_type::SIG_HASH_ALL,
    },
    tx::{PopulatedTransaction, Transaction, UtxoEntry},
};

/// The domain tag of the commitment, ASCII without a terminator. It is
/// this package's own and appears nowhere else in the workspace.
pub const KEY_TAG: &[u8] = b"KAA1/masked-schnorr/key";

/// What can go wrong between a plan and its signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SigningError {
    /// One spent UTXO entry is needed per input, and the index must be one
    /// of them.
    EntryCountMismatch,
    /// 32 bytes that are no secret key of secp256k1.
    InvalidSecretKey,
    /// The transaction's signing hash is not the one that was signed.
    TransactionChanged,
}

impl std::fmt::Display for SigningError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EntryCountMismatch => write!(f, "one spent UTXO entry is required per input"),
            Self::InvalidSecretKey => write!(f, "not a secret key of secp256k1"),
            Self::TransactionChanged => write!(f, "the transaction differs from the one signed"),
        }
    }
}

impl std::error::Error for SigningError {}

/// `BLAKE3("KAA1/masked-schnorr/key" || key)`, all 32 bytes: what a
/// controller holds for the x-only public key `key`.
pub fn commitment(key: &Word) -> Word {
    let mut hasher = blake3::Hasher::new();
    hasher.update(KEY_TAG);
    hasher.update(key);
    *hasher.finalize().as_bytes()
}

/// The engine's signing hash of input `index` of `tx`, hash type "all":
/// what `OpCheckSig` checks the signature against. `entries` are the spent
/// UTXOs in input order.
///
/// It does not cover the witnesses, the committed compute budgets or the
/// storage mass, so it can be taken before they are set.
pub fn signing_hash(tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Result<Word, SigningError> {
    if tx.inputs.len() != entries.len() || index >= entries.len() {
        return Err(SigningError::EntryCountMismatch);
    }
    let reused = SigHashReusedValuesUnsync::new();
    Ok(calc_schnorr_signature_hash(&PopulatedTransaction::new(tx, entries.to_vec()), index, SIG_HASH_ALL, &reused).as_bytes())
}

fn keypair(secret: &Word) -> Result<secp256k1::Keypair, SigningError> {
    secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, secret).map_err(|_| SigningError::InvalidSecretKey)
}

/// The x-only public key of `secret`: what a spend reveals, and what
/// [`commitment`] is taken of.
pub fn public_key(secret: &Word) -> Result<Word, SigningError> {
    Ok(keypair(secret)?.x_only_public_key().0.serialize())
}

/// A BIP-340 signature of `m` by `secret`, without auxiliary randomness,
/// so that the same key and the same `m` always give the same 64 bytes.
/// The script appends the hash type byte itself.
pub fn sign(secret: &Word, m: &Word) -> Result<[u8; 64], SigningError> {
    let keypair = keypair(secret)?;
    Ok(secp256k1::SECP256K1.sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(*m), &keypair).serialize())
}
