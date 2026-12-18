//! A signature is for one transaction of one account under one sigscheme while it holds one public
//! key, and only the key with that public key signs. Which key signs next is what that key signs:
//! the script fixes no order. The account names the one-time-signature sigscheme directly here.
//!
//! What the chain cannot prevent, and the wallet's signing journal must: one key signing two
//! different transactions before either confirms. The script sees one transaction at a time, and
//! each of the two is valid on its own. Two signatures under one key reveal more chain values than
//! one, and can be enough to forge a third. The last test here shows the script accepting both.
//!
//! Inputs are run in Rusty Kaspa's script engine. Nothing is submitted anywhere, and every key here
//! is a public test value. One-time keys sign raw, with no journal.

use kaa_core_account::Address;
use kaa_devkit_argent::Controller;
use kaa_devkit_wallet::{AddressExt, Live, P2sh};
use kaa_examples_sigscheme_ots_contract::{Ots, Signature};
use kaa_examples_sigscheme_ots_testing::*;
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, TransactionOutpoint},
};

/// The outpoints a layout spends, in order.
fn outpoints(raw: &Raw) -> Vec<TransactionOutpoint> {
    raw.unsigned().inputs.iter().map(|input| input.previous_outpoint).collect()
}

#[test]
fn a_signature_is_useless_after_the_public_key_moves() {
    let kit = kit();
    let chain = Chain::new(0x10, 3);
    let (account, sigscheme) = open_account(&kit, 0x71, chain.head());
    let first = spend(
        &account,
        &sigscheme,
        chain.after(0),
        vec![kit.deposit(account.id, 0x72, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &first);
    let signature = chain.key(0).sign(&raw.sighash());
    let tx = raw.build(&kit, &signature);
    tx.assert_accepted(&raw.entries());
    let (account, sigscheme) = first.successors(&tx).unwrap();

    // The same payment again, from a fresh deposit of the same size, with the old witness presented
    // to the controller's successor.
    let again = spend(
        &account,
        &sigscheme,
        chain.after(1),
        vec![kit.deposit(account.id, 0x73, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let replay = Raw::honest(&kit, &again);
    replay.build(&kit, &signature).assert_rejected(&replay.entries(), AT_CONTROLLER);

    // The old witness with the public key it actually signed for the successor. The controller
    // holds that public key now: the public key of the next key, under which the old signature does
    // not verify.
    let mut stale = replay.clone();
    stale.next_public_key = chain.after(0);
    stale.outputs[AT_CONTROLLER].script_public_key =
        Ots { public_key: chain.after(0) }.script_public_key(&kit).unwrap();
    stale.build(&kit, &signature).assert_rejected(&stale.entries(), AT_CONTROLLER);

    // The next key does sign it.
    (replay.owner_signed(&kit, chain.key(1))).assert_accepted(&replay.entries());
}

#[test]
fn a_signature_cannot_be_used_on_another_controller_with_the_same_public_key() {
    let kit = kit();
    let chain = Chain::new(0x10, 2);
    // An owner who wrongly opens two accounts from one key chain. Each has a controller of its own,
    // and both controllers hold the same public key.
    let (first, first_sigscheme) = open_account(&kit, 0x71, chain.head());
    let (second, second_sigscheme) = open_account(&kit, 0x72, chain.head());
    assert_eq!(first_sigscheme.state, second_sigscheme.state);
    assert_eq!(
        first_sigscheme.coin.utxo.script_public_key,
        second_sigscheme.coin.utxo.script_public_key
    );
    assert_ne!(first.id, second.id);
    assert_ne!(first_sigscheme.id, second_sigscheme.id);

    let plan = spend(
        &first,
        &first_sigscheme,
        chain.after(0),
        vec![kit.deposit(first.id, 0x73, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &plan);
    let signature = chain.key(0).sign(&raw.sighash());
    raw.build(&kit, &signature).assert_accepted(&raw.entries());

    let other = spend(
        &second,
        &second_sigscheme,
        chain.after(0),
        vec![kit.deposit(second.id, 0x74, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let replay = Raw::honest(&kit, &other);
    replay.build(&kit, &signature).assert_rejected(&replay.entries(), AT_CONTROLLER);
    // The key fits that public key too, so only the journal keeps it from signing for both. Raw, in
    // a test, it does.
    (replay.owner_signed(&kit, chain.key(0))).assert_accepted(&replay.entries());
}

#[test]
fn the_controller_id_alone_separates_otherwise_identical_transactions() {
    let kit = kit();
    let chain = Chain::new(0x10, 2);
    let (account, sigscheme) = open_account(&kit, 0x71, chain.head());
    let plan = spend(
        &account,
        &sigscheme,
        chain.after(0),
        vec![kit.deposit(account.id, 0x72, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &plan);
    let signature = chain.key(0).sign(&raw.sighash());
    raw.build(&kit, &signature).assert_accepted(&raw.entries());

    // A fabricated twin: the same outpoints, values, public key and scripts under another
    // controller ID. The controller ID reaches the signature inside the engine's signing hash, as
    // the covenant ID of output 1.
    let twin_id = Hash::from_bytes([0x44; 32]);
    let mut twin = raw.clone();
    twin.sigscheme = Live { id: twin_id, ..raw.sigscheme.clone() };
    twin.sigscheme.coin.utxo.covenant_id = Some(twin_id);
    twin.outputs[AT_CONTROLLER].covenant =
        Some(CovenantBinding::new(AT_CONTROLLER as u16, twin_id));
    assert_eq!(outpoints(&twin), outpoints(&raw));
    assert_ne!(twin.sighash(), raw.sighash());

    twin.build(&kit, &signature).assert_rejected(&twin.entries(), AT_CONTROLLER);
    // The twin's key holder could sign it: the controller has no objection of its own. The account
    // has one. It still names the real controller, and no input carries that ID.
    let tx = twin.owner_signed(&kit, chain.key(0));
    tx.run(&twin.entries(), AT_CONTROLLER).unwrap();
    tx.assert_rejected(&twin.entries(), AT_ACCOUNT);
}

#[test]
fn a_signature_cannot_be_used_for_another_account_that_names_the_same_controller() {
    let kit = kit();
    let chain = Chain::new(0x10, 2);
    // Two accounts name one controller. Nothing in a script forbids it: an account names whatever
    // its opener chose.
    let (first, sigscheme) = open_account(&kit, 0x71, chain.head());
    let second = kit.open_account(0x72, sigscheme.id);
    assert_ne!(first.id, second.id);
    assert_eq!(first.state, second.state);

    // The owner signs a payment out of the first.
    let plan = spend(
        &first,
        &sigscheme,
        chain.after(0),
        vec![kit.deposit(first.id, 0x73, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &plan);
    let signature = chain.key(0).sign(&raw.sighash());
    raw.build(&kit, &signature).assert_accepted(&raw.entries());

    // Before it confirms, somebody presents the same witness with the second account in front: the
    // same controller output, the same public key, the same payee and amount, and the second
    // account's deposit of the same size.
    let other = spend(
        &second,
        &sigscheme,
        chain.after(0),
        vec![kit.deposit(second.id, 0x74, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let replay = Raw::honest(&kit, &other);
    // The signing hash differs: it covers the outpoint of the account, and the controller's
    // outpoint is the only one the two transactions share.
    assert_ne!(replay.sighash(), raw.sighash());
    let (first_inputs, second_inputs) = (outpoints(&raw), outpoints(&replay));
    assert_ne!(second_inputs[AT_ACCOUNT], first_inputs[AT_ACCOUNT]);
    assert_eq!(second_inputs[AT_CONTROLLER], first_inputs[AT_CONTROLLER]);
    let tx = replay.build(&kit, &signature);
    // The second account finds the controller it names, with the reference to that account. The
    // controller does not see what it signed.
    tx.run(&replay.entries(), AT_ACCOUNT).unwrap();
    tx.assert_rejected(&replay.entries(), AT_CONTROLLER);
    // The owner could sign it. The layout itself is fine.
    (replay.owner_signed(&kit, chain.key(0))).assert_accepted(&replay.entries());
}

#[test]
fn the_account_id_alone_separates_otherwise_identical_transactions() {
    let kit = kit();
    let chain = Chain::new(0x10, 2);
    let (account, sigscheme) = open_account(&kit, 0x71, chain.head());
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    let plan =
        spend(&account, &sigscheme, chain.after(0), vec![coin.clone()], vec![pay(10 * KAS - FEE)]);
    let raw = Raw::honest(&kit, &plan);
    let signature = chain.key(0).sign(&raw.sighash());
    raw.build(&kit, &signature).assert_accepted(&raw.entries());

    // A fabricated twin: the same outpoints, values, controller, public key and output scripts
    // under a different account ID. The account ID reaches the signature inside the engine's
    // signing hash, as the covenant ID of the account's successor.
    let twin_id = Hash::from_bytes([0x33; 32]);
    let mut twin = raw.clone();
    twin.account = Live { id: twin_id, ..raw.account.clone() };
    twin.account.coin.utxo.covenant_id = Some(twin_id);
    twin.outputs[AT_ACCOUNT].covenant = Some(CovenantBinding::new(AT_ACCOUNT as u16, twin_id));
    let mut twin_coin = coin;
    twin_coin.utxo.script_public_key = Address::try_new(twin_id).unwrap().script_public_key();
    twin.extras = vec![Input::address(twin_id, twin_coin)];
    assert_ne!(twin.sighash(), raw.sighash());
    assert_eq!(outpoints(&twin), outpoints(&raw));

    twin.build(&kit, &signature).assert_rejected(&twin.entries(), AT_CONTROLLER);
    // The twin's own key holder could sign it. The layout itself is fine.
    (twin.owner_signed(&kit, chain.key(0))).assert_accepted(&twin.entries());
}

#[test]
fn a_signature_names_the_outputs_it_spends_and_not_only_the_public_key() {
    let kit = kit();
    let chain = Chain::new(0x10, 3);
    let (account, sigscheme) = open_account(&kit, 0x71, chain.head());
    let deposits =
        [kit.deposit(account.id, 0x72, 10 * KAS), kit.deposit(account.id, 0x73, 10 * KAS)];

    // Two ways the first spend could go: to one payee or to another. Either leaves the controller
    // holding the same public key.
    let to = |script| {
        let mut plan = spend(
            &account,
            &sigscheme,
            chain.after(0),
            vec![deposits[0].clone()],
            vec![pay(10 * KAS - FEE)],
        );
        plan.outputs[0].script_public_key = script;
        plan
    };
    let (planned, happened) = (to(ScriptPublicKey::ordinary()), to(ScriptPublicKey::other()));
    // This test signs twice with key 0 on purpose, to have both histories.
    let planned_tx = signed(&kit, &planned, chain.key(0));
    let happened_tx = signed(&kit, &happened, chain.key(0));
    let (planned_account, planned_sigscheme) = planned.successors(&planned_tx).unwrap();
    let (happened_account, happened_sigscheme) = happened.successors(&happened_tx).unwrap();
    assert_eq!(planned_sigscheme.state, happened_sigscheme.state);
    assert_ne!(planned_sigscheme.coin.outpoint, happened_sigscheme.coin.outpoint);

    // The owner signs the second spend ahead of time, against the outputs the planned first spend
    // would create.
    let next = spend(
        &planned_account,
        &planned_sigscheme,
        chain.after(1),
        vec![deposits[1].clone()],
        vec![pay(10 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &next);
    let signature = chain.key(1).sign(&raw.sighash());
    raw.build(&kit, &signature).assert_accepted(&raw.entries());

    // The other first spend confirms instead. The public key is the one the signature was made for
    // and the key is the right one, but the account and the controller are other outputs. The
    // signature does not fit.
    let same = spend(
        &happened_account,
        &happened_sigscheme,
        chain.after(1),
        vec![deposits[1].clone()],
        vec![pay(10 * KAS - FEE)],
    );
    let replay = Raw::honest(&kit, &same);
    assert_eq!(
        (replay.sigscheme.id, replay.sigscheme.state),
        (raw.sigscheme.id, raw.sigscheme.state)
    );
    assert_eq!((replay.account.id, replay.next_public_key), (raw.account.id, raw.next_public_key));
    assert_ne!(replay.sighash(), raw.sighash());
    replay.build(&kit, &signature).assert_rejected(&replay.entries(), AT_CONTROLLER);
}

#[test]
fn the_library_refuses_a_public_key_that_stays_and_the_script_does_not() {
    let kit = kit();
    let chain = Chain::new(0x10, 1);
    let fresh = Chain::new(0x40, 2);
    let (account, sigscheme) = open_account(&kit, 0x71, chain.head());
    let plan = spend(
        &account,
        &sigscheme,
        fresh.head(),
        vec![kit.deposit(account.id, 0x72, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let honest = Raw::honest(&kit, &plan);
    (honest.owner_signed(&kit, chain.key(0))).assert_accepted(&honest.entries());

    // The public key the controller holds, installed again. The controller comes back as it was,
    // and the same key would have to sign a second time. The script takes it: it checks that the
    // key signed the transaction, and it has no rule about the next public key.
    let mut stay = honest.clone();
    stay.next_public_key = chain.head();
    stay.outputs[AT_CONTROLLER].script_public_key = sigscheme.coin.utxo.script_public_key.clone();
    (stay.owner_signed(&kit, chain.key(0))).assert_accepted(&stay.entries());

    // The library refuses that before a key is used, and a zero public key as well, which no key
    // has: the account would be stuck.
    for next_public_key in [chain.head(), [0; 32]] {
        let mut plan = plan.clone();
        plan.next_state.public_key = next_public_key;
        assert!(plan.check(&kit).is_err());
        assert!(plan.message(&kit).is_err());
    }
}

#[test]
fn a_key_installs_the_public_key_it_signs_and_no_other() {
    let kit = kit();
    let chain = Chain::new(0x10, 2);
    let (fresh, other) = (Chain::new(0x40, 2), Chain::new(0x50, 2));
    let (account, sigscheme) = open_account(&kit, 0x71, chain.head());

    // The first key takes the chain to its last public key.
    let first = spend(
        &account,
        &sigscheme,
        chain.after(0),
        vec![kit.deposit(account.id, 0x72, 5 * KAS)],
        vec![pay(5 * KAS - FEE)],
    );
    let (account, sigscheme) = first.successors(&signed(&kit, &first, chain.key(0))).unwrap();

    // The last key signs the head of a fresh chain, and the controller comes back holding it.
    let plan = spend(
        &account,
        &sigscheme,
        fresh.head(),
        vec![kit.deposit(account.id, 0x73, 5 * KAS)],
        vec![pay(5 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &plan);
    let signature = chain.key(1).sign(&raw.sighash());
    let tx = raw.build(&kit, &signature);
    tx.assert_accepted(&raw.entries());
    let (_, renewed) = plan.successors(&tx).unwrap();
    assert_eq!(renewed.state, Ots { public_key: fresh.head() });

    // Somebody substitutes a head of their own. With it the controller would be theirs. The key
    // signed the successor that holds the head, so a witness that names another public key finds no
    // such successor, and a successor that holds another public key is another transaction.
    let mut stolen = raw.clone();
    stolen.next_public_key = other.head();
    stolen.build(&kit, &signature).assert_rejected(&stolen.entries(), AT_CONTROLLER);
    stolen.outputs[AT_CONTROLLER].script_public_key =
        Ots { public_key: other.head() }.script_public_key(&kit).unwrap();
    stolen.build(&kit, &signature).assert_rejected(&stolen.entries(), AT_CONTROLLER);
}

#[test]
fn the_script_fixes_no_order_of_keys() {
    let kit = kit();
    let chain = Chain::new(0x10, 3);
    let fresh = Chain::new(0x40, 2);
    let (account, sigscheme) = open_account(&kit, 0x71, chain.head());
    let plan = spend(
        &account,
        &sigscheme,
        chain.after(0),
        vec![kit.deposit(account.id, 0x72, 5 * KAS)],
        vec![pay(5 * KAS - FEE)],
    );
    let honest = Raw::honest(&kit, &plan);
    (honest.owner_signed(&kit, chain.key(0))).assert_accepted(&honest.entries());

    // The owner's own key signs another public key: a fresh head, or the one two steps on. The
    // script takes either. The controller holds the public key of the key that signs now, and which
    // key signs next is what that key signs. A wallet keeps to its order itself: see the signing
    // journal.
    for public_key in [fresh.head(), chain.after(1)] {
        let mut jump = honest.clone();
        jump.next_public_key = public_key;
        jump.outputs[AT_CONTROLLER].script_public_key =
            Ots { public_key }.script_public_key(&kit).unwrap();
        (jump.owner_signed(&kit, chain.key(0))).assert_accepted(&jump.entries());
    }
}

#[test]
fn keys_sign_in_chain_order() {
    let kit = kit();
    let chain = Chain::new(0x10, 3);
    let (account, sigscheme) = open_account(&kit, 0x71, chain.head());
    let plan = spend(
        &account,
        &sigscheme,
        chain.after(0),
        vec![kit.deposit(account.id, 0x72, 5 * KAS)],
        vec![pay(5 * KAS - FEE)],
    );
    let honest = Raw::honest(&kit, &plan);

    // The second key while the first public key is live: installing the public key the first key
    // would, or the one it would install in its own turn.
    (honest.owner_signed(&kit, chain.key(1))).assert_rejected(&honest.entries(), AT_CONTROLLER);
    let mut ahead = honest.clone();
    ahead.next_public_key = chain.after(1);
    ahead.outputs[AT_CONTROLLER].script_public_key =
        Ots { public_key: chain.after(1) }.script_public_key(&kit).unwrap();
    (ahead.owner_signed(&kit, chain.key(1))).assert_rejected(&ahead.entries(), AT_CONTROLLER);
    // The last key likewise.
    (honest.owner_signed(&kit, chain.key(2))).assert_rejected(&honest.entries(), AT_CONTROLLER);

    // The first key signs, and the controller moves to the next key.
    let tx = honest.owner_signed(&kit, chain.key(0));
    tx.assert_accepted(&honest.entries());
    let (account, sigscheme) = plan.successors(&tx).unwrap();

    // The first key again, on the successor: for the next public key, or for any other. A used key
    // opens nothing.
    let again = spend(
        &account,
        &sigscheme,
        chain.after(1),
        vec![kit.deposit(account.id, 0x73, 5 * KAS)],
        vec![pay(5 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &again);
    (raw.owner_signed(&kit, chain.key(0))).assert_rejected(&raw.entries(), AT_CONTROLLER);
    (raw.owner_signed(&kit, chain.key(1))).assert_accepted(&raw.entries());
}

#[test]
fn the_script_accepts_two_transactions_under_one_key() {
    let kit = kit();
    let chain = Chain::new(0x10, 2);
    let (account, sigscheme) = open_account(&kit, 0x71, chain.head());
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);

    // Key 0 signs two different payments of the same coin, on purpose and raw. A wallet must never
    // do this.
    let mut plans = Vec::new();
    for script in [ScriptPublicKey::ordinary(), ScriptPublicKey::other()] {
        let mut plan = spend(
            &account,
            &sigscheme,
            chain.after(0),
            vec![coin.clone()],
            vec![pay(10 * KAS - FEE)],
        );
        plan.outputs[0].script_public_key = script;
        plans.push(plan);
    }
    let signatures: Vec<_> = plans.iter().map(|plan| signature(&kit, plan, chain.key(0))).collect();
    assert_ne!(signatures[0], signatures[1]);
    // Each is valid on its own. They spend the same outputs, so at most one confirms, and nothing
    // on chain is lost by that.
    for (plan, signature) in plans.iter().zip(&signatures) {
        plan.assemble_relayable(&kit, signature).unwrap();
    }
    // What is lost is off chain: the two signatures open different digits of the same key. In every
    // lane where they differ, the lower one reveals a chain value the other signature kept back.
    let lanes = (0..Signature::CHAINS).filter(|lane| {
        signatures[0].chain_values[32 * lane..32 * lane + 32]
            != signatures[1].chain_values[32 * lane..32 * lane + 32]
    });
    assert!(lanes.count() > 0);
}
