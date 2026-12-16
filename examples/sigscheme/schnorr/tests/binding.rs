//! The script does not read the account, and the signature binds it all the same.
//!
//! The script checks one signature against the engine's signing hash of its own input, hash type
//! "all". That hash covers every input by its outpoint and every output by its value, its script
//! and its covenant binding. So it covers the account's input and the account's successor without
//! the script naming the account. These tests show both sides: the script passes with no account in
//! the transaction, and a signature for one account is good for no other account, no other
//! controller and no other successor of the account.
//!
//! Every transaction runs in Rusty Kaspa's script engine with covenant rules on. That is local
//! execution, not acceptance by a node.

mod common;

use common::*;
use kaa_devkit_argent::Controller;
use kaa_devkit_wallet::{AccountCoin, Coin};
use kaa_examples_sigscheme_schnorr::SchnorrState;
use kaspa_consensus_core::tx::{ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry};

/// `plan` built by hand, input for input and output for output what the library would build, with
/// `signature` in the controller's witness whatever it was made for. Nothing is run.
fn built_with(scene: &Scene, plan: &Plan, signature: &[u8]) -> (Transaction, Vec<UtxoEntry>) {
    let kit = &scene.kit;
    let mut tx = plan.unsigned(kit).unwrap();
    let entries = plan.entries();
    let next = plan.next_account().unwrap();
    let coins: Vec<(usize, _)> =
        (plan.first_free()..entries.len()).map(|at| (at, plan.account.id)).collect();
    put_framework_witnesses(
        kit,
        &mut tx,
        &entries,
        Some((&plan.account, next.controller)),
        &coins,
        &[],
    );
    put_signature(kit, &mut tx, plan.signer_index(), &plan.signer, signature, plan.next.key);
    (tx, entries)
}

/// A second account that names the controller of `scene`, with a coin of the same value.
fn second_account(scene: &Scene, tag: u8) -> (AccountCoin, Coin) {
    let account = open_account_naming(&scene.kit, tag, scene.controller.id);
    let coin = scene.kit.deposit(account.id, tag, DEPOSIT);
    (account, coin)
}

#[test]
fn the_same_signature_beside_another_account_that_names_the_same_controller_is_refused() {
    // Shows: two accounts name one controller. The owner signs a payment of the first. The same
    // signature, in the same payment from the second account with its own coin, is refused by the
    // controller and by nothing else: the account and the coin of the second account pass, because
    // it does name this controller. The owner's key signs for the second account as well when it is
    // asked to.
    let scene = scene(0x31);
    let kit = &scene.kit;
    let plan = scene.payment();
    let signature = plan.sign(kit, &scene.owner).unwrap();
    let (tx, entries) = built_with(&scene, &plan, &signature);
    tx.assert_accepted(&entries);

    let (second, coin) = second_account(&scene, 0x32);
    let theirs = plan.clone().account(second.clone()).coins(vec![coin]);
    let (tx, entries) = built_with(&scene, &theirs, &signature);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    // The script reads neither account, and the witness names neither.
    assert_eq!(
        tx.inputs[AT_CONTROLLER].signature_script,
        built_with(&scene, &plan, &signature).0.inputs[AT_CONTROLLER].signature_script
    );
    assert_ne!(theirs.signing_hash(kit).unwrap(), plan.signing_hash(kit).unwrap());

    let own = theirs.sign(kit, &scene.owner).unwrap();
    let tx = theirs.prove(kit, &own).unwrap();
    tx.assert_accepted(&theirs.entries());
}

#[test]
fn the_same_signature_does_not_serve_another_controller_with_the_same_key() {
    // Shows: two controllers hold one key, and an account names each. A signature for a payment of
    // the first does not serve the same payment of the second: the second controller refuses. And a
    // controller the account does not name is refused by the account, not by this script, whose
    // signature is good.
    let scene = scene(0x33);
    let kit = &scene.kit;
    let twin = open_controller(kit, 0x34, scene.controller.state.key);
    assert_eq!(twin.coin.utxo.script_public_key, scene.controller.coin.utxo.script_public_key);
    let account = open_account_naming(kit, 0x34, twin.id);
    let coin = kit.deposit(account.id, 0x34, DEPOSIT);
    let plan = scene.payment();
    let signature = plan.sign(kit, &scene.owner).unwrap();
    let theirs = plan.clone().account(account).signer(twin.clone()).coins(vec![coin]);
    let (tx, entries) = built_with(&scene, &theirs, &signature);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    // The twin beside the first account, signed by the key over exactly that transaction.
    let mut tx = plan.clone().signer(twin.clone()).unsigned(kit).unwrap();
    let entries = plan.clone().signer(twin.clone()).entries();
    put_framework_witnesses(
        kit,
        &mut tx,
        &entries,
        Some((&scene.account, scene.account.account.controller)),
        &[(AT_COIN, scene.account.id)],
        &[],
    );
    sign_exactly(kit, &mut tx, &entries, AT_CONTROLLER, &twin, &scene.owner, twin.state.key);
    tx.assert_refused_by(&entries, &[AT_ACCOUNT]);
}

#[test]
fn only_the_key_changes_the_accounts_successor() {
    // Shows: the account's successor at output 0, and with it the controller the account names
    // next, is fixed by the signature. Somebody who holds the signed payment changes it to name
    // another controller: with the account's witness as it was, the account and the controller
    // refuse. With the account's witness changed to match, the account asks about a change, and the
    // request in the controller's witness says it is only spent: both still refuse. No signature
    // covers that request, so the same somebody rewrites it too. Then the account passes and the
    // controller refuses: its signature covers the account's successor. When the key signs that
    // change, every input passes, and the account names the other controller from then on.
    let scene = scene(0x35);
    let kit = &scene.kit;
    let elsewhere = open_controller(kit, 0x36, public(0x36));
    let moved = kit.framework.account(elsewhere.id).unwrap();
    let (tx, entries) = scene.signed(&scene.payment());
    let mut renamed = tx.clone();
    renamed.outputs[AT_ACCOUNT] = account_output(&scene.account, &moved);
    renamed.finalize();
    renamed.assert_refused_by(&entries, &[AT_ACCOUNT, AT_CONTROLLER]);
    put_framework_witnesses(
        kit,
        &mut renamed,
        &entries,
        Some((&scene.account, moved.controller)),
        &[],
        &[],
    );
    renamed.assert_refused_by(&entries, &[AT_ACCOUNT, AT_CONTROLLER]);
    assert_eq!(renamed.inputs[AT_CONTROLLER].signature_script[..3], *ONLY_SPENT.script());
    renamed.inputs[AT_CONTROLLER].signature_script[..3].copy_from_slice(CHANGED.script());
    renamed.assert_refused_by(&entries, &[AT_CONTROLLER]);

    let plan = scene.payment().next_controller(Some(elsewhere.id));
    let (tx, entries) = scene.signed(&plan);
    tx.assert_accepted(&entries);
    let (account, controller) = plan.successors(&tx).unwrap();
    assert_eq!(account.id, scene.account.id);
    elsewhere.check_named_by(kit, &account).unwrap();
    assert!(controller.check_named_by(kit, &account).is_err());

    // The other controller's key pays from the account. The old key's controller is no longer
    // named: the library refuses, and built by hand the account refuses.
    let change = Coin::from_output(&tx, AT_CHANGE as u32).unwrap();
    let next = plan
        .clone()
        .account(account.clone())
        .signer(elsewhere.clone())
        .next(SchnorrState { key: elsewhere.state.key })
        .coins(vec![change.clone()])
        .outputs(vec![paid_out(change.utxo.amount - FEE)]);
    let (paid, entries) =
        (next.prove(kit, &next.sign(kit, &key(0x36)).unwrap()).unwrap(), next.entries());
    paid.assert_accepted(&entries);
    let stale = next.signer(controller.clone()).next(SchnorrState { key: controller.state.key });
    assert!(stale.signing_hash(kit).is_err());
    let mut tx = stale.unsigned(kit).unwrap();
    let entries = stale.entries();
    put_framework_witnesses(
        kit,
        &mut tx,
        &entries,
        Some((&account, account.account.controller)),
        &[(AT_COIN, account.id)],
        &[],
    );
    sign_exactly(
        kit,
        &mut tx,
        &entries,
        AT_CONTROLLER,
        &controller,
        &scene.owner,
        controller.state.key,
    );
    tx.assert_refused_by(&entries, &[AT_ACCOUNT]);
}

#[test]
fn the_script_reads_no_account() {
    // Shows: the script passes where no account is. The controller at input 0 beside an ordinary
    // coin, and an ordinary coin at input 0 with the controller at input 1: each signed by the key,
    // and every input passes. Nothing of an account moves in either. A coin of the account in such
    // a transaction refuses: the account's rules are the framework's, and this script does not
    // repeat them.
    let scene = scene(0x37);
    let kit = &scene.kit;
    let controller = &scene.controller;
    let coin = Coin::funding(0x38, 0, KAS);
    let change = || TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary());

    let (mut first, entries) = unsigned(
        &[&controller.coin, &coin],
        vec![controller_output(kit, controller, controller.state.key, 0), change()],
    );
    sign_exactly(kit, &mut first, &entries, 0, controller, &scene.owner, controller.state.key);
    first.sign_ordinary(&entries, 1);
    first.assert_accepted(&entries);

    let (mut second, entries) = unsigned(
        &[&coin, &controller.coin],
        vec![change(), controller_output(kit, controller, controller.state.key, 1)],
    );
    sign_exactly(kit, &mut second, &entries, 1, controller, &scene.owner, controller.state.key);
    second.sign_ordinary(&entries, 0);
    second.assert_accepted(&entries);

    // The account's coin beside the controller, without the account.
    let (mut third, entries) = unsigned(
        &[&coin, &controller.coin, &scene.coin],
        vec![
            change(),
            controller_output(kit, controller, controller.state.key, 1),
            TransactionOutput::new(DEPOSIT, ScriptPublicKey::ordinary()),
        ],
    );
    put_framework_witnesses(kit, &mut third, &entries, None, &[(AT_COIN, scene.account.id)], &[]);
    sign_exactly(kit, &mut third, &entries, 1, controller, &scene.owner, controller.state.key);
    third.sign_ordinary(&entries, 0);
    third.assert_refused_by(&entries, &[AT_COIN]);
}
