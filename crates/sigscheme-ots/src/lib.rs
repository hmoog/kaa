//! kaa-sigscheme-ots: a one-time-signature sigscheme for kaa-account.
//!
//! An [`Ots`] holds a hash chain of one-time keys, and one signature of the
//! next key covers the exact transaction. The signature scheme, its
//! verifier and its key chain are copied from kaspa-ots-chain, with tags of
//! this package's own: [`ots`] and `contracts/ots.ag`.
//!
//! It is a sigscheme: it names no other controller and does not know who
//! names it. An account names it directly, and then its key signs
//! everything the account does. Or a policy names it, and then it signs
//! whatever that controller lets it. This crate knows no such controller. A
//! [`Spend`] takes the controllers that stand between the account and this
//! one as a path of [`Policy`](kaa_account::Policy)s, which the crate of
//! each makes.
//!
//! This crate holds the script, the bytes a signature covers, what this
//! controller adds to kaa-account's spend builder
//! ([`kaa_account::SigScheme`]) and a signing journal for the keys.
//!
//! Experimental research code. See `docs/type.md` and `docs/protocol.md`.

pub mod message;
pub mod ots;
pub mod scripts;
pub mod spend;
pub mod wallet;

pub use kaa_account::{Account, AccountState, Beside, Coin, Controller, Kit, Output, Policy, Result, SigScheme, Word, kcc20};
pub use message::{MessageBytes, MessageError, SpendMessage};
pub use ots::{Signature, SigningKey, link};
pub use scripts::{OTS, Ots, OtsState, Scripts};
pub use spend::Spend;
pub use wallet::{Authorized, SlotStatus, Wallet};
