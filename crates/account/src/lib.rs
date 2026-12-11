//! kaa-account: an account abstraction framework for Kaspa covenants.
//!
//! An account is a covenant ID, carried by one small output that holds no
//! key. That output names one other output by covenant ID, its controller,
//! and lets itself be spent only beside it. Funds sit in outputs that only
//! name the account. Everything about who may spend, and how that is
//! proven, belongs to the controller: a sigscheme or a policy that somebody
//! else wrote.
//!
//! This crate is the two scripts and nothing more. From the covenant ID of
//! a controller it gives the account's script and the witnesses that spend
//! it ([`Account`]). From an account ID it gives the address script, its
//! witness and the address ([`Address`]). Each is the covenant ID it
//! holds and its code ([`AccountCode`], [`AddressCode`]): the rules in
//! order, each written opcode by opcode beside what it checks
//! ([`AccountRule`], [`AddressRule`]). The fields are open to the caller.
//! It builds no transaction and checks none: the crate `kaa-devkit-argent`
//! does, with the controllers' crates.
//!
//! Experimental research code. See `README.md`.

mod account;
mod account_code;
mod account_rule;
mod account_update;
mod address;
mod address_code;
mod address_rule;
mod error;

pub use account::Account;
pub use account_code::AccountCode;
pub use account_rule::AccountRule;
pub use account_update::AccountUpdate;
pub use address::Address;
pub use address_code::AddressCode;
pub use address_rule::AddressRule;
pub use error::Error;
/// The network of an address, which [`Address::p2sh`] takes.
pub use kaspa_addresses::Prefix;
