//! kaa-devkit-wallet: what a wallet holds of a KAA account and checks before it signs, without the
//! Argent runtime.
//!
//! The account's two scripts, the account's own and its address's, are the crate
//! `kaa-core-account`. This crate holds the guards a wallet puts around them: the two scripts in
//! Kaspa's own types ([`P2sh`]), an account that names a controller, the check of its script and of
//! its opening ([`AccountExt`]), an address of an account and the check of the coins there
//! ([`AddressExt`]), one live output of a covenant ([`Live`]), which for an account carries the
//! checks of a transaction that spends it, a coin ([`Coin`]), a policy on a spend's path
//! ([`Policy`]), and what a wallet asks of a transaction: the check of an opening, its signing hash
//! and fee, and its run in the script engine ([`TransactionExt`]). Whatever it refuses, it refuses
//! with an [`Error`].
//!
//! Experimental research code. See `README.md`.

mod account_ext;
mod address_ext;
mod coin;
mod error;
mod live;
mod p2sh;
mod policy;
mod result;
mod transaction_ext;
mod word;

pub use account_ext::AccountExt;
pub use address_ext::AddressExt;
pub use coin::Coin;
pub use error::Error;
pub use live::Live;
pub use p2sh::P2sh;
pub use policy::Policy;
pub use result::Result;
pub use transaction_ext::TransactionExt;
pub use word::Word;
