//! kaa-examples-sigscheme-ots: the one-time-signature sigscheme of KAA.
//!
//! An [`Ots`] holds the guard of a chain of one-time keys, and one signature of the next key covers
//! the exact transaction. The signature is WOTS+C, which the script engine verifies with the opcode
//! `OpWotsC`: `src/one_time_signature.rs` signs in its format. The key chain is kaspa-ots-chain's,
//! with tags of this crate's own.
//!
//! It is a sigscheme: it names no other controller and does not know who names it. An account names
//! it directly, and then its key signs everything the account does. Or a policy names it, and then
//! it signs whatever that policy lets it. A [`kaa_devkit_argent::Spend`] takes the policies between
//! the account and this sigscheme as a path of [`kaa_devkit_wallet::Policy`]s, which the crate of
//! each makes.
//!
//! This crate holds the script, the bytes a signature covers, what this sigscheme adds to a
//! [`kaa_devkit_argent::Spend`] ([`kaa_devkit_argent::SigScheme`]) and a signing journal for the
//! keys. Whatever it refuses, it refuses with an [`Error`].
//!
//! Experimental research code. See `README.md` and `docs/protocol.md`.

mod error;
mod one_time_signature;
mod ots;
mod result;
mod spend_message;
mod wallet;

pub use error::Error;
pub use one_time_signature::{Signature, SigningKey};
pub use ots::Ots;
pub use result::Result;
pub use spend_message::SpendMessage;
pub use wallet::{Authorized, SlotStatus, Wallet};
