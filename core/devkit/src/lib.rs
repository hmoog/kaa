//! kaa-core-devkit: what a wallet holds of a KAA account and checks before it signs, and the
//! transactions of an account and its controllers, built with the Argent runtime.
//!
//! The account's two scripts, the account's own and its address's, are the crate
//! `kaa-core-account`. This crate holds the guards a wallet puts around them: the two scripts in
//! Kaspa's own types ([`P2sh`]), an account that names a controller, the check of its script and of
//! its opening ([`AccountExt`]), an address of an account and the check of the coins there
//! ([`AddressExt`]), one live output of a covenant ([`Live`]), which for an account carries the
//! checks of a transaction that spends it, a coin ([`Coin`]), a policy on a spend's path
//! ([`PolicyCall`]), and what a wallet asks of a transaction: the check of an opening, its signing
//! hash and fee, and its run in the script engine ([`TransactionExt`]).
//!
//! It builds the transactions with the Argent runtime: the [`Controller`] trait every controller
//! implements, the [`Policy`] trait a policy adds to it, what it adds to a compiled app
//! ([`ArtifactExt`]), the [`Spend`] every sigscheme signs, what it adds to a transaction context
//! ([`TxContextExt`]), and KCC-20 tokens ([`kcc20`]). Whatever it refuses, it refuses with an
//! [`Error`].
//!
//! Experimental research code. See `README.md`.

mod account_ext;
mod address_ext;
mod apps;
mod artifact_ext;
mod builder;
mod coin;
mod controller;
mod error;
pub mod kcc20;
mod live;
mod p2sh;
mod policy;
mod policy_call;
pub mod prelude;
mod result;
mod sig_scheme;
mod spend;
mod transaction_ext;
mod tx_context_ext;
mod word;

pub use account_ext::AccountExt;
pub use address_ext::AddressExt;
pub use artifact_ext::ArtifactExt;
pub use coin::Coin;
pub use controller::Controller;
pub use error::Error;
pub use live::Live;
pub use p2sh::P2sh;
pub use policy::Policy;
pub use policy_call::PolicyCall;
pub use result::Result;
pub use sig_scheme::SigScheme;
pub use spend::Spend;
pub use transaction_ext::TransactionExt;
pub use tx_context_ext::TxContextExt;
pub use word::Word;
