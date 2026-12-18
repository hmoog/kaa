//! kaa-examples-sigscheme-schnorr-masked-contract: a sigscheme for
//! [kaa-core-account](../kaa_core_account/index.html) that holds a commitment to a Schnorr key.
//!
//! A [`SchnorrMasked`] holds a BLAKE3 commitment, under a one-byte tag of this crate's own
//! ([`SchnorrMasked::commitment`]), to a BIP-340 x-only public key, not the key. It is spent by a
//! witness that reveals the key, a signature by it over the engine's signing hash of the
//! controller's input with hash type "all", and the commitment its successor holds, which must
//! differ from the current one. So the key is not on chain while the controller sits unspent, and
//! the key a spend reveals does not control the successor. The script holds no history: a wallet
//! that installs the commitment of a key revealed earlier is not stopped. `README.md` says what
//! that protects and what it does not. No claim of post-quantum security is made.
//!
//! It is a sigscheme: it names no other controller and does not know who names it. An account names
//! it directly, or a policy does. A [`kaa_devkit_argent::Spend`] takes the policies between the
//! account and this sigscheme as a path of [`kaa_devkit_wallet::Policy`]s, which the crate of each
//! makes.
//!
//! This crate holds the script, the commitment and the signature ([`MaskedSignature`]), and what
//! this controller adds to a [`kaa_devkit_argent::Spend`] ([`kaa_devkit_argent::SigScheme`]). Keys
//! come from the caller. A commitment the library refuses, it refuses with an [`Error`].
//!
//! Experimental research code. See `README.md`.

mod error;
mod masked_signature;
mod schnorr_masked;

pub use error::Error;
pub use masked_signature::MaskedSignature;
pub use schnorr_masked::SchnorrMasked;
