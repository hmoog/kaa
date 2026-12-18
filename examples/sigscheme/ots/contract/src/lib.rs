//! kaa-examples-sigscheme-ots-contract: the one-time-signature sigscheme of KAA, as it stands on
//! chain.
//!
//! An [`Ots`] holds the public key of a one-time key, and one signature of that key covers the
//! exact transaction and names the key that signs next. The signature is WOTS+C, which the script
//! engine verifies with the opcode `OpWotsC`.
//!
//! It is a sigscheme: it names no other controller and does not know who names it. An account names
//! it directly, and then its key signs everything the account does. Or a policy names it, and then
//! it signs whatever that policy lets it. A [`kaa_devkit_argent::Spend`] takes the policies between
//! the account and this sigscheme as a path of [`kaa_devkit_wallet::Policy`]s, which the crate of
//! each makes.
//!
//! This crate holds what is public: the script, the format of a signature ([`Signature`]), what
//! this sigscheme adds to a [`kaa_devkit_argent::Spend`] ([`kaa_devkit_argent::SigScheme`]), and
//! what it asks of whatever holds its keys ([`Signer`]). It holds no key and makes no signature:
//! `kaa-examples-sigscheme-ots-wallet` does. Whatever it refuses, it refuses with an [`Error`].
//!
//! Experimental research code. See `../README.md` and `../docs/protocol.md`.

mod error;
mod ots;
mod signature;
mod signer;
mod signing_request;

pub use error::Error;
pub use ots::Ots;
pub use signature::Signature;
pub use signer::Signer;
pub use signing_request::SigningRequest;
