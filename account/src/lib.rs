//! kaa-account: an account abstraction framework for Kaspa covenants.
//!
//! An account is a covenant ID, carried by one small output that holds no
//! key. That output names one other output by covenant ID, its controller,
//! and lets itself be spent only beside it. Funds sit in outputs that only
//! name the account. Everything about who may spend, and how that is
//! proven, belongs to the controller: the live output of an account type
//! that somebody else wrote.
//!
//! This crate holds the two scripts that are fixed for the life of an
//! account, the derivations a wallet needs for them, and the parts an
//! account type's own code builds transactions from. It knows no type.
//!
//! Experimental research code. See `docs/account.md` and `docs/types.md`.

pub mod framework;
pub mod genesis;
pub mod kcc20;
pub mod vm;

pub use framework::{Account, AccountState, Coin, Framework, Kit, Output, Step, check_live, check_paired, continued};
/// What [`Kit::asset_address`] takes and returns.
pub use kaspa_addresses::{Address, Prefix};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// 32 bytes as a script holds them: a covenant ID, a hash or a key.
pub type Word = [u8; 32];
