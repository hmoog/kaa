//! Shared fixtures. Every key and UTXO here is a public test value.
//!
//! The controllers in these tests are open controllers, of kaa-testing's `open`, whose script
//! checks nothing. Whatever a test shows with such a controller is enforced by the account and the
//! coin alone.
#![allow(dead_code)]

use argent_runtime::{InputSigScript, covenant_engine_flags};
use kaa_core_account::{Account, RedeemScript};
use kaa_devkit_argent::Kit;
use kaa_devkit_wallet::{AccountExt, Coin, Live, P2sh};
/// What every crate's tests share: the engine runner, test keys and coins, deposits, the
/// reference token, and the open controller.
pub use kaa_testing::{open::*, *};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, Transaction, TransactionOutput},
};
use kaspa_txscript::{opcodes::codes::OpData32, pay_to_script_hash_signature_script_with_flags};

/// The funding transaction of an account that names `controller`.
pub fn account_genesis(kit: &Kit<'_>, tag: u8, controller: Hash) -> Transaction {
    kit.account_genesis(
        &Coin::funding(tag, 3, RESERVE + FEE),
        InputSigScript::ordinary(),
        &Account::try_new(controller).unwrap(),
        RESERVE,
        &[],
    )
    .unwrap()
}

/// The account spent with `pushes` for a witness, whatever they are.
pub fn account_pushing(account: &Live<Account>, pushes: Vec<u8>) -> Extra {
    let redeem = account.state.redeem_script().to_vec();
    Extra {
        signature_script: pay_to_script_hash_signature_script_with_flags(
            redeem,
            pushes,
            covenant_engine_flags(),
        )
        .unwrap(),
        coin: account.coin.clone(),
    }
}

/// The pushes of an account's witness that names `next`.
pub fn naming(next: Hash) -> Vec<u8> {
    [&[OpData32][..], &next.as_bytes()].concat()
}

/// An account naming zero as an output under `id`, bound to input `input`, holding [`RESERVE`].
pub fn zero_output(id: Hash, input: u16) -> TransactionOutput {
    TransactionOutput::with_covenant(
        RESERVE,
        Account::default().script_public_key(),
        Some(CovenantBinding::new(input, id)),
    )
}

/// `coin`, an account naming zero, spent with `pushes`.
pub fn zero_pushing(coin: Coin, pushes: Vec<u8>) -> Extra {
    let redeem = Account::default().redeem_script().to_vec();
    Extra {
        signature_script: pay_to_script_hash_signature_script_with_flags(
            redeem,
            pushes,
            covenant_engine_flags(),
        )
        .unwrap(),
        coin,
    }
}
