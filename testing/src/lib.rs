//! kaa-testing: what the tests, walkthroughs and benchmarks of the KAA workspace share. No library
//! of the workspace depends on it.
//!
//! - [`TransactionTestExt`]: run a transaction's inputs in Rusty Kaspa's script engine, assert what
//!   they do, and sign an ordinary input. [`Measurement`] measures size and mass.
//! - [`assert_refused!`]: a call was refused, and with the error a pattern says.
//! - [`KAS`], [`RESERVE`], [`FEE`] and [`TOKEN_FEE`]: the amounts of the tests.
//!   [`GENERATOR_SECRET`], [`ALICE`], [`BOB`] and [`THIEF`]: their secret keys.
//! - [`ScriptPublicKeyTestExt`], [`CoinTestExt`] and [`InputSigScriptTestExt`]: the public test
//!   keys, ordinary coins and their witness. [`pay()`] is an ordinary payment.
//! - [`fund()`] and [`fund_account`]: a controller and an account funded for a test. [`deposit()`],
//!   [`deposit_tx`] and [`change_at`] are deposits to an account's address and change back to it.
//!   [`build()`] and [`build_unsigned`] build a transaction laid out by hand, [`genesis()`] funds
//!   one output under any script, and [`script_of`] is the script of an actor of a given app.
//!   [`LiveTestExt`] is what comes back for a controller and whether an account names it, and
//!   [`ControllerTestExt`] the length of a controller's script.
//! - [`TokenTestExt`], [`TokenStateTestExt`], [`TokenOutputTestExt`], [`TokenCoinTestExt`],
//!   [`MutableTransactionTestExt`] and [`Minter`]: the KCC-20 reference token, compiled from its
//!   source, and what a test does with it. [`key_transfer()`] and [`key_transfer_with`] move it for
//!   a key holder. [`tokens_created`], [`token_coins`] and [`left_over`] are the token outputs, the
//!   token coins and the change of a transaction's transfers.
//! - [`Plan`]: a transaction made of one spend, with the outputs a test adds, laid out one way.
//!   [`AT_ACCOUNT`], [`AT_CONTROLLER`] and [`FIRST_FREE`] are where its parts stand when the
//!   account names the signing controller directly.
//! - [`Input`], [`raw`], [`raw_with`] and [`Layout`]: a transaction laid out by hand, input by
//!   input. [`caller_at`], [`ONLY_SPENT`] and [`CHANGED`] are references to a caller in its
//!   controller's witness, and [`orders()`] is every order of a number of things. [`push()`] is the
//!   push of data in such a witness, and [`replace_push`] puts one push in the place of another.
//! - [`Contracts`]: the Argent sources of a controller's crate, compiled as they are or as an
//!   edited copy. [`assert_generated_current`]: the Silverscript and the artifact a crate checks in
//!   are what the compiler writes for them.
//! - [`open`]: the open controller, which checks nothing, and transactions of an account beside it.
//!
//! Every key and UTXO here is a public test value. Never use one with real funds.

mod amounts;
mod assert_refused;
mod build;
mod caller_refs;
mod coin_test_ext;
mod contracts;
mod controller_test_ext;
mod funding;
mod generated;
mod input;
mod input_sig_script_test_ext;
mod key_transfer;
mod layout;
mod live_test_ext;
mod measurement;
mod minter;
mod mutable_transaction_test_ext;
pub mod open;
mod orders;
mod pay;
mod places;
mod plan;
mod push;
mod script_public_key_test_ext;
mod secrets;
mod token_coin_test_ext;
mod token_output_test_ext;
mod token_state_test_ext;
mod token_test_ext;
mod transaction_test_ext;
mod transfers;

pub use amounts::{FEE, KAS, RESERVE, TOKEN_FEE};
pub use build::{build, build_unsigned, genesis, script_of};
pub use caller_refs::{CHANGED, ONLY_SPENT, caller_at};
pub use coin_test_ext::CoinTestExt;
pub use contracts::Contracts;
pub use controller_test_ext::ControllerTestExt;
pub use funding::{change_at, deposit, deposit_tx, fund, fund_account};
pub use generated::assert_generated_current;
pub use input::{Input, raw, raw_with};
pub use input_sig_script_test_ext::InputSigScriptTestExt;
pub use key_transfer::{key_transfer, key_transfer_with};
pub use layout::Layout;
pub use live_test_ext::LiveTestExt;
pub use measurement::Measurement;
pub use minter::Minter;
pub use mutable_transaction_test_ext::MutableTransactionTestExt;
pub use orders::orders;
pub use pay::pay;
pub use places::{AT_ACCOUNT, AT_CONTROLLER, FIRST_FREE};
pub use plan::Plan;
pub use push::{push, replace_push};
pub use script_public_key_test_ext::ScriptPublicKeyTestExt;
pub use secrets::{ALICE, BOB, GENERATOR_SECRET, THIEF};
pub use token_coin_test_ext::TokenCoinTestExt;
pub use token_output_test_ext::TokenOutputTestExt;
pub use token_state_test_ext::TokenStateTestExt;
pub use token_test_ext::TokenTestExt;
pub use transaction_test_ext::TransactionTestExt;
pub use transfers::{left_over, token_coins, tokens_created};
