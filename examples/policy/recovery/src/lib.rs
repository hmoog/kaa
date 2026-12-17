//! kaa-examples-policy-recovery: the recovery policy, a policy for
//! [kaa-core-account](../kaa_core_account/index.html).
//!
//! A recovery policy names a *spend controller* and a *recovery controller* by covenant ID, holds
//! no key and checks no signature. Its live output is a [`Recoverable`]. It has one path for each
//! name:
//!
//! - on its **spend path** it asks the spend controller, for a caller that is only spent, and comes
//!   back as it was: an account that names it keeps naming it;
//! - on its **recovery path** it asks the recovery controller, for any caller, and comes back
//!   holding the two names its witness gives.
//!
//! The caller is the account or the policy that names it, and its request is what every entry takes
//! first ([`kaa_core_account::Request`]).
//!
//! Either slot takes a sigscheme or another recovery policy, which gives chains of recovery. The
//! recovery slot may also name no recovery controller ([`Recovery`]): not yet, and then it holds
//! the spend controller's ID, which opens both paths, or never, and then it holds zero, which opens
//! nothing. [`Recoverable::spend_policy`] and [`Recoverable::recovery_policy`] hand it out as a
//! [`kaa_devkit_wallet::Policy`] for the spend builder of kaa-devkit-argent, which the library of
//! whatever signs uses.
//!
//! This crate approves nothing, signs nothing and knows no sigscheme. Experimental research code:
//! see `README.md`.

mod recoverable;
mod recoverable_state;
mod recovery;

pub use recoverable::Recoverable;
pub use recoverable_state::RecoverableState;
pub use recovery::Recovery;
