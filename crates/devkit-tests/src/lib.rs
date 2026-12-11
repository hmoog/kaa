//! kaa-devkit-tests: what the tests, examples and benchmarks of the KAA
//! workspace share. No library of the workspace depends on it.
//!
//! - [`engine`]: run inputs in Rusty Kaspa's script engine, with or without
//!   a budget, assert what they do, and measure size and mass.
//! - [`coins`]: the public test keys, ordinary coins, the framework, and
//!   deposits to an account's address.
//! - [`tokens`]: the KCC-20 reference token, compiled from its source, and
//!   what a test does with it.
//! - [`witness`]: the witness of any compiled app, written without a kit,
//!   so that a test can build what the runtime would refuse to.
//!
//! Every key and UTXO here is a public test value. Never use one with real
//! funds.

mod budget;
pub mod coins;
pub mod engine;
mod measurement;
mod minter;
pub mod tokens;
pub mod witness;

pub use budget::Budget;
pub use coins::*;
pub use engine::*;
pub use measurement::Measurement;
pub use minter::Minter;
pub use tokens::*;
pub use witness::*;
