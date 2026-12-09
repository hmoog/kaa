//! kaa-controller-ots: a one-time-signature controller for kaa-account.
//!
//! An [`OtsController`] holds a hash chain of one-time keys, and one
//! signature of the next key covers the exact transaction. The signature
//! scheme, its verifier and its key chain are kaspa-ots-chain's, used
//! unchanged.
//!
//! It is an endpoint: it names no other controller and does not know who
//! names it. An account names it directly, and then its key signs
//! everything the account does. Or a controller that holds no key names
//! it, and then it signs whatever that controller lets it. This crate
//! knows no such controller. A [`Spend`] takes the controllers that stand
//! between the account and this one as a path of
//! [`Step`](kaa_account::Step)s, which the crate of each makes.
//!
//! This crate holds the script, the bytes a signature covers, what this
//! controller adds to kaa-account's spend builder ([`kaa_account::Endpoint`])
//! and a signing journal for the keys.
//!
//! Experimental research code. See `docs/type.md` and `docs/protocol.md`.

pub mod message;
pub mod scripts;
pub mod spend;
pub mod wallet;

pub use kaa_account::{Account, AccountState, Beside, Coin, Controller, Endpoint, Kit, Output, Result, Step, Word, kcc20};
pub use kaspa_ots_chain::ots::{Signature, SigningKey, link};
pub use message::{MessageBytes, MessageError, SpendMessage};
pub use scripts::{OTS_CONTROLLER, OtsController, OtsState, Scripts};
pub use spend::Spend;
pub use wallet::{Authorized, SlotStatus, Wallet};
