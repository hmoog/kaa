//! The opening of an account: what a wallet checks before it relies on an account ID.
//!
//! A script does not run when its output is funded, so nothing on chain checks an opening. The
//! wallet does: the funding transaction starts a lineage with one output, and that output holds the
//! account's script naming the controller the wallet expects.
//!
//! Every controller here is an open controller of kaa-testing, a test fixture that checks nothing.
//! Nothing is submitted anywhere.

use argent_runtime::InputSigScript;
use kaa_core_account::{Account, Address};
use kaa_devkit_argent::Kit;
use kaa_devkit_wallet::{AccountExt, AddressExt, Coin};
use kaa_testing::{open::*, *};
use kaspa_consensus_core::{Hash, tx::Transaction};

/// The funding transaction of an account that names `controller`.
fn account_genesis(kit: &Kit<'_>, tag: u8, controller: Hash) -> Transaction {
    kit.account_genesis(
        &Coin::funding(tag, 3, RESERVE + FEE),
        InputSigScript::ordinary(),
        &Account::try_new(controller).unwrap(),
        RESERVE,
        &[],
    )
    .unwrap()
}

#[test]
fn genesis_creates_one_verified_account() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x11);

    // The account ID is the covenant ID consensus derived for the output.
    assert_eq!(account.coin.utxo.covenant_id, Some(account.id));
    assert_ne!(account.id, Hash::default());
    assert_ne!(account.id, controller.id);
    // Its state is the controller's ID and nothing else.
    assert_eq!(account.state, Account::try_new(controller.id).unwrap());
    assert_eq!(account.coin.utxo.amount, RESERVE);
    account.check().unwrap();

    // The same funding with another outpoint is another account.
    let other = kit.open_account(0x12, controller.id);
    assert_ne!(other.id, account.id);
    assert_eq!(other.state, account.state);
}

#[test]
fn genesis_verification_rejects_wrong_state_and_ambiguous_lineages() {
    let kit = kit();
    let controller = OpenController::open(&kit, 0x11);
    let opening = account_genesis(&kit, 0x11, controller.id);
    let account = Account::try_new(controller.id).unwrap().verify_genesis(&opening).unwrap();

    // The account names another controller than the verifier expects.
    let other = OpenController::open(&kit, 0x12);
    assert!(Account::try_new(other.id).unwrap().verify_genesis(&opening).is_err());
    // An account names an output. Zero is the covenant ID of every coin, and the library makes no
    // account that names it.
    assert!(Account::try_new(Hash::default()).is_err());

    // A second output under the same ID: the lineage would not be a singleton, and "an input with
    // the account's ID" would not be one output.
    let mut twins = opening.clone();
    twins.outputs.push(twins.outputs[0].clone());
    twins.finalize();
    assert!(Account::try_new(controller.id).unwrap().verify_genesis(&twins).is_err());

    // The ID commits to the output it starts with.
    let mut richer = opening.clone();
    richer.outputs[0].value += 1;
    richer.finalize();
    assert!(Account::try_new(controller.id).unwrap().verify_genesis(&richer).is_err());

    // A controller's genesis is no account.
    let not_an_account = kit
        .genesis(
            &Coin::funding(0x14, 1, RESERVE + FEE),
            InputSigScript::ordinary(),
            controller.coin.utxo.script_public_key.clone(),
            RESERVE,
            &[],
        )
        .unwrap();
    assert!(Account::try_new(controller.id).unwrap().verify_genesis(&not_an_account).is_err());

    // Ordinary change beside the account is fine.
    let change = [pay(KAS)];
    let with_change = kit
        .account_genesis(
            &Coin::funding(0x15, 3, RESERVE + KAS + FEE),
            InputSigScript::ordinary(),
            &Account::try_new(controller.id).unwrap(),
            RESERVE,
            &change,
        )
        .unwrap();
    let second = Account::try_new(controller.id).unwrap().verify_genesis(&with_change).unwrap();
    assert_ne!(second.id, account.id);
}

#[test]
fn the_scripts_take_zero_and_the_wallet_layer_refuses_it() {
    // kaa-core-account writes any covenant ID, as the scripts take any. kaa-devkit-wallet, the
    // wallet layer, refuses zero as a controller and as an account ID.
    assert_eq!(Account::new(Hash::default()), Account::default());
    assert_eq!(Address::new(Hash::default()), Address::default());
    assert!(Account::try_new(Hash::default()).is_err());
    assert!(Address::try_new(Hash::default()).is_err());
}
