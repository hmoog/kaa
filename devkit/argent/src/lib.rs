//! kaa-devkit-argent: transactions of a KAA account and its controllers, built with the Argent
//! runtime.
//!
//! The account's two scripts, the account's own and its address's, are the crate
//! `kaa-core-account`, which builds nothing and checks nothing. What a wallet holds of an account
//! and checks, an opened account, its coins, the check of an opening, a policy as its crate hands
//! it out and the run of a transaction in the script engine, is the crate `kaa-devkit-wallet`,
//! which needs no Argent. This crate builds the transactions: the [`Kit`], the [`Controller`] trait
//! every controller implements, what the kit adds to an opened account ([`AccountCoinExt`]) and to
//! a compiled app ([`ArtifactExt`]), the [`Spend`] builder every sigscheme signs with, and KCC-20
//! tokens ([`kcc20`]). It knows no controller.
//!
//! Experimental research code. See `README.md` and `docs/controllers.md`.

mod account_coin_ext;
mod artifact_ext;
mod compiled;
mod contracts;
mod controller;
pub mod kcc20;
mod kit;
mod sig_scheme;
mod signer;
mod signing_hash;
pub mod spend;
mod transaction_changed;

pub use account_coin_ext::AccountCoinExt;
pub use artifact_ext::ArtifactExt;
pub use compiled::Compiled;
pub use contracts::Contracts;
pub use controller::Controller;
pub use kit::Kit;
pub use sig_scheme::SigScheme;
pub use signer::Signer;
pub use signing_hash::SigningHash;
pub use spend::Spend;
pub use transaction_changed::TransactionChanged;
