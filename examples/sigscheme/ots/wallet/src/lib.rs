//! kaa-examples-sigscheme-ots-wallet: the keys of KAA's one-time-signature sigscheme
//! (`kaa-examples-sigscheme-ots-contract`), and the journal that lets each sign once.
//!
//! A [`SigningKey`] is a one-time key: it signs in the format the opcode `OpWotsC` verifies. A
//! [`Journal`] holds a chain of such keys in one file and is what signs a spend of the sigscheme
//! ([`kaa_examples_sigscheme_ots_contract::Signer`]): it binds each key to one message on disk
//! before a signature leaves it. Whatever this crate refuses, it refuses with an [`Error`].
//!
//! Experimental research code. See `../README.md` and `../docs/journal.md`.

mod error;
mod journal;
mod result;
mod signing_key;

pub use error::Error;
pub use journal::{Authorized, Journal, SlotStatus};
pub use result::Result;
pub use signing_key::SigningKey;
