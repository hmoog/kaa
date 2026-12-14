//! kaa-examples-sigscheme-schnorr: the Schnorr sigscheme for
//! [kaa-core-account](../kaa_core_account/index.html).
//!
//! A [`Schnorr`] holds one x-only public key. It is spent only under a BIP-340 signature by that
//! key over the engine's signing hash of its own input, with hash type "all", and its successor
//! holds the key the witness names: another key, or the same one.
//!
//! It is a sigscheme: it names no other controller and does not know who names it. An account names
//! it directly, or a policy does. A [`Spend`] takes the policies between the account and this
//! sigscheme as a path of [`Policy`]s, which the crate of each makes. This crate knows no policy.
//!
//! This crate holds the script, its output and opening, the signature, and what this controller
//! adds to kaa-core-account's spend builder ([`kaa_devkit_argent::SigScheme`] and
//! [`kaa_devkit_argent::Signer`]). It holds no key: keys come from the caller.
//!
//! Experimental research code. See `README.md`.

mod schnorr;
mod schnorr_state;
mod scripts;
pub mod spend;

pub use kaa_core_account::{Account, Address};
pub use kaa_devkit_argent::{Controller, Kit, SigScheme, Signer};
pub use kaa_devkit_wallet::{AccountCoin, Beside, Coin, Policy, Result, Word};
pub use schnorr::Schnorr;
pub use schnorr_state::SchnorrState;
pub use scripts::{SCHNORR, SOURCES, Scripts};
/// The key a spend signs with: a key pair of the `secp256k1` crate.
pub use secp256k1::Keypair;
pub use spend::Spend;

/// The bytes of a signature in the witness: BIP-340, without a hash type byte. The script appends
/// the byte for "all" itself.
pub const SIGNATURE_BYTES: usize = 64;
