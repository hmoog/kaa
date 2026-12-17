//! kaa-core-account: an account abstraction framework for Kaspa covenants.
//!
//! An account is a covenant ID, carried by one small output that holds no key. That output names
//! one other output by covenant ID, its controller, and lets itself be spent only beside it. Funds
//! sit in outputs that only name the account. Everything about who may spend, and how that is
//! proven, belongs to the controller: a sigscheme or a policy.
//!
//! This crate is the two scripts. From the covenant ID of a controller it gives the account's
//! script and the witness that spends it ([`Account`]) for what the spend does to the account
//! ([`AccountOperation`]). From an account ID it gives the address script and its witness
//! ([`Address`]). Each is its script ([`RedeemScript`]): a push of the covenant ID it holds, then
//! the rules laid out as the script runs them, each written opcode by opcode beside what it checks
//! ([`AccountRule`], [`AddressRule`]). Every field is public, and [`Account::new`] and
//! [`Address::new`] take any covenant ID, zero included.
//!
//! It runs without `std` and allocates nothing, so it builds for a zkVM too: every script it writes
//! is held in place, in a size fixed at compile time.
//!
//! Experimental research code. See `README.md`.

#![no_std]

mod account;
mod account_operation;
mod account_rule;
mod address;
mod address_rule;
mod caller_ref;

pub use account::Account;
pub use account_operation::AccountOperation;
pub use account_rule::AccountRule;
pub use address::Address;
pub use address_rule::AddressRule;
pub use caller_ref::CallerRef;
pub use kaa_core_txscript::RedeemScript;
