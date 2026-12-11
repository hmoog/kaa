//! kaa-devkit-tests: what the tests, examples and benchmarks of the KAA
//! workspace share. No library of the workspace depends on it.
//!
//! - [`engine`]: run inputs in Rusty Kaspa's script engine, with or without
//!   a budget, assert what they do, and measure size and mass.
//! - [`coins`]: the public test keys, ordinary coins, and deposits to an
//!   account's address.
//! - [`tokens`]: the KCC-20 reference token, compiled from its source, and
//!   what a test does with it.
//! - [`witness`]: the witness of any compiled app, written without a kit,
//!   so that a test can build what the runtime would refuse to.
//! - [`WithoutRule`]: the account's script, the address script, or a kit's,
//!   without one rule, for a test that shows what the rule stops, and
//!   [`IsStandard`], which tells such a script apart.
//!
//! Every key and UTXO here is a public test value. Never use one with real
//! funds.

mod budget;
pub mod coins;
pub mod engine;
mod is_standard;
mod measurement;
mod minter;
pub mod tokens;
mod without_rule;
pub mod witness;

pub use budget::Budget;
pub use coins::*;
pub use engine::*;
pub use is_standard::IsStandard;
pub use measurement::Measurement;
pub use minter::Minter;
pub use tokens::*;
pub use without_rule::WithoutRule;
pub use witness::*;
