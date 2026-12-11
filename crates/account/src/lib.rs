//! kaa-account: an account abstraction framework for Kaspa covenants.
//!
//! An account is a covenant ID, carried by one small output that holds no
//! key. That output names one other output by covenant ID, its controller,
//! and lets itself be spent only beside it. Funds sit in outputs that only
//! name the account. Everything about who may spend, and how that is
//! proven, belongs to the controller: a sigscheme or a policy that somebody
//! else wrote.
//!
//! This crate is the account and nothing more: its two scripts, which are
//! fixed for the life of an account ([`scripts`]), what an account holds,
//! its witnesses, its address, the check of its opening ([`genesis`]), and
//! the checks of a transaction that spends it. It knows no controller and
//! builds no transaction. The crate `kaa-devkit-argent` builds transactions of an
//! account with the controllers' crates.
//!
//! Experimental research code. See `README.md`.

mod account;
mod account_state;
mod coin;
mod framework;
pub mod genesis;
mod result;
pub mod scripts;
mod word;

pub use account::Account;
pub use account_state::AccountState;
pub use coin::Coin;
pub use framework::Framework;
/// What [`Framework::receive_address`] takes and returns.
pub use kaspa_addresses::{Address, Prefix};
pub use result::Result;
pub use word::Word;
