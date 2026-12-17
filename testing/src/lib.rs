//! kaa-testing: what the tests, walkthroughs and benchmarks of the KAA workspace share. No library
//! of the workspace depends on it.
//!
//! - [`TransactionTestExt`]: run a transaction's inputs in Rusty Kaspa's script engine, with or
//!   without a [`Budget`], assert what they do, and sign an ordinary input. [`Measurement`]
//!   measures size and mass.
//! - [`ScriptPublicKeyTestExt`], [`CoinTestExt`], [`InputSigScriptTestExt`] and [`KitTestExt`]: the
//!   public test keys, ordinary coins and their witness, and deposits to an account's address.
//! - [`TokenTestExt`], [`TokenStateTestExt`], [`TokenOutputTestExt`], [`TokenCoinTestExt`],
//!   [`MutableTransactionTestExt`] and [`Minter`]: the KCC-20 reference token, compiled from its
//!   source, and what a test does with it.
//! - [`Plan`]: a transaction made of one spend, with the outputs a test adds, laid out one way.
//! - [`WithoutRule`]: the account's script, the address script, or a kit's, without one rule, for a
//!   test that shows what the rule stops, and [`IsStandard`], which tells such a script apart.
//!
//! Every key and UTXO here is a public test value. Never use one with real funds.

mod amounts;
mod budget;
mod coin_test_ext;
mod input_sig_script_test_ext;
mod is_standard;
mod kit_test_ext;
mod measurement;
mod minter;
mod mutable_transaction_test_ext;
mod plan;
mod script_public_key_test_ext;
mod token_coin_test_ext;
mod token_output_test_ext;
mod token_state_test_ext;
mod token_test_ext;
mod transaction_test_ext;
mod without_rule;

pub use amounts::{FEE, KAS, RESERVE};
pub use budget::Budget;
pub use coin_test_ext::CoinTestExt;
pub use input_sig_script_test_ext::InputSigScriptTestExt;
pub use is_standard::IsStandard;
pub use kit_test_ext::KitTestExt;
pub use measurement::Measurement;
pub use minter::Minter;
pub use mutable_transaction_test_ext::MutableTransactionTestExt;
pub use plan::Plan;
pub use script_public_key_test_ext::ScriptPublicKeyTestExt;
pub use token_coin_test_ext::TokenCoinTestExt;
pub use token_output_test_ext::TokenOutputTestExt;
pub use token_state_test_ext::TokenStateTestExt;
pub use token_test_ext::TokenTestExt;
pub use transaction_test_ext::TransactionTestExt;
pub use without_rule::WithoutRule;
