//! kaa-devkit: what a wallet holds of a KAA account and checks before it signs, and the
//! transactions of an account and its controllers, built with the Argent runtime.
//!
//! The account's two scripts, the account's own and its address's, are the crate
//! `kaa-core-account`. What a wallet holds of an account and checks, an opened account, its coins,
//! the check of an opening, a policy as its crate hands it out and the run of a transaction in the
//! script engine, is the module [`wallet`], which uses nothing of Argent. The rest of the crate
//! builds the transactions: the [`Controller`] trait every controller implements, what it adds to a
//! controller's live output ([`LiveExt`]) and to a compiled app ([`ArtifactExt`]), the [`Spend`]
//! every sigscheme signs, what it adds to a transaction context ([`TxContextExt`]), and KCC-20
//! tokens ([`kcc20`]). Whatever it refuses, it refuses with an [`Error`].
//!
//! Experimental research code. See `README.md`.

mod apps;
mod artifact_ext;
mod builder;
mod controller;
mod error;
pub mod kcc20;
mod live_ext;
mod result;
mod sig_scheme;
mod spend;
mod tx_context_ext;
pub mod wallet;

pub use artifact_ext::ArtifactExt;
pub use controller::Controller;
pub use error::Error;
pub use live_ext::LiveExt;
pub use result::Result;
pub use sig_scheme::SigScheme;
pub use spend::Spend;
pub use tx_context_ext::TxContextExt;
