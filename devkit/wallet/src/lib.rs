//! kaa-devkit-wallet: what a wallet holds of a KAA account and checks before it signs, without the
//! Argent runtime.
//!
//! The account's two scripts, the account's own and its address's, are the crate
//! `kaa-core-account`, which builds nothing and checks nothing. This crate holds the guards a
//! wallet puts around them: the framework's account and address as a wallet uses them
//! ([`Framework`]) and in Kaspa's own types ([`P2sh`]), the check of an account's script
//! ([`AccountExt`]), an opened account ([`AccountCoin`]) and the checks of a transaction that
//! spends it, a coin ([`Coin`]), the [`Policy`] a policy's crate hands out, a further account in a
//! spend ([`Beside`]), and what a wallet asks of a transaction: the check of an opening, its
//! signing hash and fee, and its run in the script engine ([`TransactionExt`]). It builds no
//! transaction: kaa-devkit-argent does that, on the Argent runtime.
//!
//! Experimental research code. See `README.md`.

mod account_coin;
mod account_ext;
mod beside;
mod coin;
mod framework;
mod p2sh;
mod policy;
mod result;
mod transaction_ext;
mod word;

pub use account_coin::AccountCoin;
pub use account_ext::AccountExt;
pub use beside::Beside;
pub use coin::Coin;
pub use framework::Framework;
pub use p2sh::P2sh;
pub use policy::Policy;
pub use result::Result;
pub use transaction_ext::TransactionExt;
pub use word::Word;
