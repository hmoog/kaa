//! kaa-devkit-wallet: what a wallet holds of a KAA account and checks before it signs, without the
//! Argent runtime.
//!
//! The account's two scripts, the account's own and its address's, are the crate
//! `kaa-core-account`, which builds nothing and checks nothing. This crate holds the guards a
//! wallet puts around them: the framework's account and address as a wallet uses them
//! ([`Framework`]) and in Kaspa's own types ([`P2sh`]), an opened account ([`AccountCoin`]) and the
//! checks of a transaction that spends it, a coin ([`Coin`]), the check of an opening
//! ([`genesis`]), the [`Policy`] a policy's crate hands out, a further account in a spend
//! ([`Beside`]), and the run of a finished transaction in the script engine ([`engine`]). It builds
//! no transaction: kaa-devkit-argent does that, on the Argent runtime.
//!
//! Experimental research code. See `README.md`.

mod account_coin;
mod beside;
mod coin;
pub mod engine;
mod framework;
pub mod genesis;
mod p2sh;
mod policy;
mod result;
mod word;

pub use account_coin::{AccountCoin, check_names_a_controller};
pub use beside::Beside;
pub use coin::Coin;
pub use framework::Framework;
pub use p2sh::P2sh;
pub use policy::Policy;
pub use result::Result;
pub use word::Word;
