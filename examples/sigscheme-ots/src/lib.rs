//! kaa-examples-sigscheme-ots: the one-time-signature sigscheme of KAA.
//!
//! An [`Ots`] holds the guard of a chain of one-time keys, and one signature of the next key covers
//! the exact transaction. The signature scheme, its verifier and its key chain are copied from
//! kaspa-ots-chain, with tags of this crate's own: [`one_time_signature`] and `contracts/ots.ag`.
//!
//! It is a sigscheme: it names no other controller and does not know who names it. An account names
//! it directly, and then its key signs everything the account does. Or a policy names it, and then
//! it signs whatever that policy lets it. This crate knows no policy. A [`Spend`] takes the
//! policies between the account and this sigscheme as a path of [`Policy`]s, which the crate of
//! each makes.
//!
//! This crate holds the script, the bytes a signature covers, what this sigscheme adds to
//! kaa-core-account's spend builder ([`kaa_devkit_argent::SigScheme`]) and a signing journal for
//! the keys.
//!
//! Experimental research code. See `README.md` and `docs/protocol.md`.

pub mod message;
pub mod one_time_signature;
mod ots;
mod ots_state;
pub mod scripts;
pub mod spend;
pub mod wallet;

pub use kaa_core_account::{Account, Address};
pub use kaa_devkit_argent::{Controller, Kit, SigScheme, kcc20};
pub use kaa_devkit_wallet::{AccountCoin, Beside, Coin, Policy, Result, Word};
pub use message::{MessageBytes, MessageError, SpendMessage};
pub use one_time_signature::{Signature, SigningKey, link};
pub use ots::Ots;
pub use ots_state::OtsState;
pub use scripts::{OTS, Scripts};
pub use spend::Spend;
pub use wallet::{Authorized, SlotStatus, Wallet};
