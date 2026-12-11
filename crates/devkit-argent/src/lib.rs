//! kaa-devkit-argent: transactions of a KAA account and its controllers, built with
//! the Argent runtime.
//!
//! The account itself, its two scripts, its address and the checks of its
//! transactions, is the crate `kaa-account`, which builds nothing. This
//! crate holds what a controller's crate builds transactions from: the
//! [`Kit`], the [`Controller`] trait every controller implements, the
//! [`Policy`] a policy's crate hands out, what it adds to an account
//! ([`AccountExt`]), the [`Spend`] builder every sigscheme signs with,
//! KCC-20 tokens ([`kcc20`]), and the run of a finished transaction in the
//! script engine ([`engine`]). It knows no controller.
//!
//! Experimental research code. See `README.md` and `docs/controllers.md`.

pub mod controller;
pub mod engine;
pub mod kcc20;
pub mod kit;
pub mod spend;

pub use controller::Controller;
pub use kit::{ACCOUNT_INPUT, ACCOUNT_OUTPUT, AccountExt, CONTROLLER_INPUT, Kit, Output, Policy};
pub use spend::{Beside, SigScheme, Signer, SigningHash, Spend, TransactionChanged};
