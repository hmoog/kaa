//! kaa-sigscheme-schnorr-masked: a sigscheme for
//! [kaa-account](../kaa_account/index.html) that holds a commitment to a
//! Schnorr key.
//!
//! A [`SchnorrMasked`] holds a BLAKE3 commitment, under a one-byte tag of
//! this package's own ([`commitment`]), to a BIP-340 x-only public key,
//! not the key. It is spent by a
//! witness that reveals the key, a signature by it over the engine's
//! signing hash of the controller's input with hash type "all", and the
//! commitment its successor holds, which must differ from the current
//! one. So the key is not on chain while the controller sits unspent, and
//! the key a spend reveals does not control the successor. The script
//! holds no history: a wallet that installs the commitment of a key
//! revealed earlier is not stopped. `docs/security.md` says what that
//! protects and what it does not. No claim of post-quantum security is
//! made.
//!
//! It is a sigscheme: it names no other controller and does not know who
//! names it. An account names it directly, or a controller that holds no
//! key does. A [`Spend`] takes the controllers that stand between the
//! account and this one as a path of [`Policy`](kaa_account::Policy)s,
//! which the crate of each makes.
//!
//! This crate holds the script, the commitment and the signature, and what
//! this controller adds to kaa-account's spend builder
//! ([`kaa_account::SigScheme`] and [`kaa_account::Signer`]). Keys come from
//! the caller. It fetches nothing and stores nothing.
//!
//! Experimental research code. See `README.md` and `docs/protocol.md`.

pub mod scripts;
pub mod signing;
pub mod spend;

pub use kaa_account::{Account, AccountState, Beside, Coin, Controller, Kit, Output, Policy, Result, SigScheme, Signer, Word};
pub use scripts::{SCHNORR_MASKED, SOURCES, SchnorrMasked, SchnorrMaskedState, Scripts};
pub use signing::{MaskedSignature, SigningError, commitment, public_key};
pub use spend::Spend;
