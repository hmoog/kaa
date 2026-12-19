//! kaa-examples-policy-recovery-contract: the recovery policy, a policy for
//! [kaa-core-account](../kaa_core_account/index.html).
//!
//! A recovery policy names a *spend controller* and a *recovery controller* by covenant ID, holds
//! no key and checks no signature. A [`RecoveryPolicy`] is what it holds. It has one path for each
//! name:
//!
//! - on its **spend path** it asks the spend controller, for a caller that is only spent, and comes
//!   back as it was: an account that names it keeps naming it;
//! - on its **recovery path** it asks the recovery controller, for any caller, and comes back
//!   holding the two names its witness gives.
//!
//! The caller is the account or the policy that names it, and the reference to it is what every
//! entry takes first ([`kaa_core_account::CallerRef`]).
//!
//! Either slot takes a sigscheme or another recovery policy, which gives chains of recovery. The
//! recovery slot may also name no recovery controller ([`Recovery`]): not yet, and then it holds
//! the spend controller's ID, which opens both paths, or never, and then it holds zero, which opens
//! nothing. It is a [`kaa_core_devkit::Policy`], and a [`RecoveryCall`] names one of its two paths:
//! [`kaa_core_devkit::Live::call`] hands a live recovery policy out, taken through one, as a
//! [`kaa_core_devkit::PolicyCall`] for a [`kaa_core_devkit::Spend`], which the library of whatever
//! signs builds. Names and a path the library refuses, it refuses with an [`Error`].
//!
//! Experimental research code. See `README.md`.

mod error;
mod recovery;
mod recovery_call;
mod recovery_policy;

pub use error::Error;
pub use recovery::Recovery;
pub use recovery_call::RecoveryCall;
pub use recovery_policy::RecoveryPolicy;
