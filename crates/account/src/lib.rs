//! kaa-account: an account abstraction framework for Kaspa covenants.
//!
//! An account is a covenant ID, carried by one small output that holds no
//! key. That output names one other output by covenant ID, its controller,
//! and lets itself be spent only beside it. Funds sit in outputs that only
//! name the account. Everything about who may spend, and how that is
//! proven, belongs to the controller: a sigscheme or a policy that somebody
//! else wrote.
//!
//! This crate holds the two scripts that are fixed for the life of an
//! account, the derivations a wallet needs for them, and the parts a
//! controller's own crate builds transactions from: the kit, the
//! [`Controller`] trait every controller implements, the [`Policy`] a
//! policy's crate hands out, and the [`Spend`] builder every sigscheme
//! signs with. It knows no controller.
//!
//! Experimental research code. See `README.md` and `docs/controllers.md`.

pub mod controller;
pub mod framework;
pub mod genesis;
pub mod kcc20;
pub mod scripts;
pub mod spend;
pub mod vm;

pub use controller::Controller;
pub use framework::{Account, AccountState, Coin, Framework, Kit, Output, Policy};
/// What [`Kit::receive_address`] takes and returns.
pub use kaspa_addresses::{Address, Prefix};
pub use spend::{Beside, SigScheme, Signer, SigningHash, Spend, TransactionChanged};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// 32 bytes as a script holds them: a covenant ID, a hash or a key.
pub type Word = [u8; 32];
