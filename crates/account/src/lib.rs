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
mod coin;
mod framework;
pub mod genesis;
pub mod scripts;

pub use account::{Account, AccountState};
pub use coin::Coin;
pub use framework::Framework;
/// What [`Framework::receive_address`] takes and returns.
pub use kaspa_addresses::{Address, Prefix};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// 32 bytes as a script holds them: a covenant ID, a hash or a key.
pub type Word = [u8; 32];
