//! kaa-devkit-argent: transactions of a KAA account and its controllers, built with
//! the Argent runtime.
//!
//! The account's two scripts, the account's own and its address's, are
//! the crate `kaa-account`, which builds nothing and checks nothing. This
//! crate holds what a controller's crate builds transactions from: the
//! [`Kit`], an opened account ([`AccountCoin`]) and the checks of a
//! transaction that spends it, the check of an opening ([`genesis`]), the
//! [`Controller`] trait every controller implements, the [`Policy`] a
//! policy's crate hands out, what it adds to an account ([`AccountExt`]),
//! the [`Spend`] builder every sigscheme signs with, KCC-20 tokens
//! ([`kcc20`]), and the run of a finished transaction in the script engine
//! ([`engine`]). It knows no controller.
//!
//! Experimental research code. See `README.md` and `docs/controllers.md`.

mod account_coin;
mod account_ext;
mod beside;
mod coin;
mod controller;
pub mod engine;
pub mod genesis;
pub mod kcc20;
mod kit;
mod policy;
mod result;
mod sig_scheme;
mod signer;
mod signing_hash;
pub mod spend;
mod transaction_changed;
mod word;

pub use account_coin::AccountCoin;
pub use account_ext::{ACCOUNT_INPUT, ACCOUNT_OUTPUT, AccountExt, CONTROLLER_INPUT};
pub use beside::Beside;
pub use coin::Coin;
pub use controller::Controller;
pub use kit::Kit;
pub use policy::Policy;
pub use result::Result;
pub use sig_scheme::SigScheme;
pub use signer::Signer;
pub use signing_hash::SigningHash;
pub use spend::Spend;
pub use transaction_changed::TransactionChanged;
pub use word::Word;
