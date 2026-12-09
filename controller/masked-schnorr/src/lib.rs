//! kaa-controller-masked-schnorr: a controller for
//! [kaa-account](../kaa_account/index.html) that holds a commitment to a
//! Schnorr key.
//!
//! A [`MaskedSchnorrController`] holds `BLAKE3("KAA1/masked-schnorr/key"
//! || key)` of a BIP-340 x-only public key, not the key. It is spent by a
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
//! It is an endpoint: it names no other controller and does not know who
//! names it. An account names it directly, or a controller that holds no
//! key does. A [`Spend`] takes the controllers that stand between the
//! account and this one as a path of [`Step`](kaa_account::Step)s, which
//! the crate of each makes.
//!
//! This crate holds the script, the commitment, the signing hash and the
//! signature, and the assembly of a transaction. Keys come from the
//! caller. It fetches nothing and stores nothing.
//!
//! Experimental research code. See `README.md` and `docs/protocol.md`.

pub mod scripts;
pub mod signing;
pub mod spend;

pub use kaa_account::{Account, AccountState, Coin, Output, Result, Step, Word};
pub use scripts::{
    MASKED_SCHNORR_CONTROLLER, MaskedSchnorrController, MaskedSchnorrKit, MaskedSchnorrState, SOURCES, Scripts,
    verify_controller_genesis,
};
pub use signing::{KEY_TAG, SigningError, commitment, public_key, sign, signing_hash};
pub use spend::Spend;
