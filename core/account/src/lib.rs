//! kaa-core-account: an account abstraction framework for Kaspa covenants.
//!
//! An account is a covenant ID, carried by one small output that holds no key. That output names
//! one other output by covenant ID, its controller, and lets itself be spent only beside it. Funds
//! sit in outputs that only name the account. Everything about who may spend, and how that is
//! proven, belongs to the controller: a sigscheme or a policy that somebody else wrote.
//!
//! This crate is the two scripts and nothing more. From the covenant ID of a controller it gives
//! the account's script and the witnesses that spend it ([`Account`]). From an account ID it gives
//! the address script and its witness ([`Address`]). Each is its script: a push of the covenant ID
//! it holds, then the rules laid out as the script runs them, each written opcode by opcode beside
//! what it checks ([`AccountRule`], [`AddressRule`]). The bytes are open to the caller, and the
//! crate guards nothing: it takes any covenant ID, as the scripts do. It builds no transaction and
//! checks none: the crates `kaa-devkit-wallet` and `kaa-devkit-argent` do, with the controllers'
//! crates, and refuse what a wallet must not build.
//!
//! It runs without `std` and allocates nothing, so it builds for a zkVM too: every script it writes
//! has a fixed size. Kaspa's own types for these scripts, the script public key and the address,
//! are `kaa-devkit-wallet`'s.
//!
//! Experimental research code. See `README.md`.

#![no_std]

mod account;
mod account_rule;
mod address;
mod address_rule;
mod request;

pub use account::Account;
pub use account_rule::AccountRule;
pub use address::Address;
pub use address_rule::AddressRule;
pub use request::Request;
