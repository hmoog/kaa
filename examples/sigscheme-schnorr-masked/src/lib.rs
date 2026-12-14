//! kaa-examples-sigscheme-schnorr-masked: a sigscheme for
//! [kaa-core-account](../kaa_core_account/index.html) that holds a commitment to a Schnorr key.
//!
//! A [`SchnorrMasked`] holds a BLAKE3 commitment, under a one-byte tag of this crate's own
//! ([`commitment`]), to a BIP-340 x-only public key, not the key. It is spent by a witness that
//! reveals the key, a signature by it over the engine's signing hash of the controller's input with
//! hash type "all", and the commitment its successor holds, which must differ from the current one.
//! So the key is not on chain while the controller sits unspent, and the key a spend reveals does
//! not control the successor. The script holds no history: a wallet that installs the commitment of
//! a key revealed earlier is not stopped. `README.md` says what that protects and what it does not.
//! No claim of post-quantum security is made.
//!
//! It is a sigscheme: it names no other controller and does not know who names it. An account names
//! it directly, or a policy does. A [`Spend`] takes the policies between the account and this
//! sigscheme as a path of [`Policy`]s, which the crate of each makes.
//!
//! This crate holds the script, the commitment and the signature, and what this controller adds to
//! kaa-core-account's spend builder ([`kaa_devkit_argent::SigScheme`] and
//! [`kaa_devkit_argent::Signer`]). Keys come from the caller. It fetches nothing and stores
//! nothing.
//!
//! Experimental research code. See `README.md`.

mod masked_signature;
mod schnorr_masked;
mod schnorr_masked_state;
pub mod scripts;
pub mod signing;
mod signing_error;
pub mod spend;

pub use kaa_core_account::{Account, Address};
pub use kaa_devkit_argent::{Controller, Kit, SigScheme, Signer};
pub use kaa_devkit_wallet::{AccountCoin, Beside, Coin, Policy, Result, Word};
pub use masked_signature::MaskedSignature;
pub use schnorr_masked::SchnorrMasked;
pub use schnorr_masked_state::SchnorrMaskedState;
pub use scripts::{SCHNORR_MASKED, SOURCES, Scripts};
pub use signing::{commitment, public_key};
pub use signing_error::SigningError;
pub use spend::Spend;
