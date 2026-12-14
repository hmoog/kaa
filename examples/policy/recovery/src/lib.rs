//! kaa-examples-policy-recovery: the recovery policy, a policy for
//! [kaa-core-account](../kaa_core_account/index.html).
//!
//! A recovery policy names a *spend controller* and a *recovery controller* by covenant ID, holds
//! no key and checks no signature. Its live output is a [`Recoverable`]. It has one path for each
//! name:
//!
//! - on its **spend path** it is spent beside the spend controller and comes back as it was, and so
//!   does the input right before it, where the account that names it stands;
//! - on its **recovery path** it is spent beside the recovery controller and comes back holding two
//!   new names.
//!
//! Either slot takes a sigscheme or another recovery policy, which gives chains of recovery. The
//! recovery slot may also name no recovery controller ([`Recovery`]): not yet, and then it holds
//! the spend controller's ID, which opens both paths, or never, and then it holds zero, which opens
//! nothing. [`Recoverable::spend_policy`] and [`Recoverable::recovery_policy`] hand it out as a
//! [`Policy`] for the spend builder of kaa-devkit-argent, which the library of whatever signs uses.
//!
//! This crate approves nothing, signs nothing and knows no sigscheme. Experimental research code:
//! see `README.md`.

mod recoverable;
mod recoverable_state;
mod recovery;
mod scripts;

pub use kaa_core_account::{Account, Address};
pub use kaa_devkit_argent::{Controller, Kit};
pub use kaa_devkit_wallet::{AccountCoin, Coin, Policy, Result, Word};
pub use recoverable::Recoverable;
pub use recoverable_state::RecoverableState;
pub use recovery::Recovery;
pub use scripts::{RECOVERABLE, SOURCES, Scripts};

/// Where a recovery policy stands beside an account at input 0: the account asks for the controller
/// it names at the input right after it. The policy's script fixes no input index and no output
/// index: its successor is the one output bound to its input, wherever it stands.
pub const BESIDE_ACCOUNT: usize = 1;
