//! A signature is for one transaction of one account under one sigscheme at one guard, and a
//! chain's keys sign in order, once each. The account names the one-time-signature sigscheme
//! directly here.
//!
//! What the chain cannot prevent, and the wallet's signing journal must: one key signing two
//! different transactions before either confirms. The script sees one transaction at a time, and
//! each of the two is valid on its own. Two signatures under one key reveal more chain values than
//! one, and can be enough to forge a third. The last test here shows the script accepting both.
//!
//! Inputs are run in Rusty Kaspa's script engine. Nothing is submitted anywhere, and every key here
//! is a public test value. One-time keys sign raw, with no journal.

mod common;

use common::*;
use kaa_core_account::Address;
use kaa_devkit_argent::Controller;
use kaa_devkit_wallet::{AddressExt, Live, P2sh};
use kaa_examples_sigscheme_ots::{Ots, SpendMessage};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, TransactionOutpoint},
};

/// The outpoints a layout spends, in order.
fn outpoints(raw: &Raw) -> Vec<TransactionOutpoint> {
    raw.unsigned().inputs.iter().map(|input| input.previous_outpoint).collect()
}

#[test]
fn a_signature_is_useless_after_the_guard_moves() {
    let kit = kit();
    let chain = Chain::new(0x10, 3);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let first = spend(
        &account,
        &signer,
        chain.after(0),
        vec![kit.deposit(account.id, 0x72, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &first);
    let signature = chain.key(0).sign(&raw.message());
    let tx = raw.build(&kit, &signature);
    tx.assert_accepted(&raw.entries());
    let (account, signer) = first.successors(&tx).unwrap();

    // The same payment again, from a fresh deposit of the same size, with the old witness presented
    // to the controller's successor.
    let again = spend(
        &account,
        &signer,
        chain.after(1),
        vec![kit.deposit(account.id, 0x73, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let replay = Raw::honest(&kit, &again);
    replay.build(&kit, &signature).assert_rejected(&replay.entries(), AT_OTS);

    // The old witness with the guard it actually signed for the successor. That guard is the one
    // the controller now holds, so it cannot be installed again, and the key it would take is the
    // one already used.
    let mut stale = replay.clone();
    stale.previous = chain.after(0);
    stale.outputs[AT_OTS].script_public_key =
        Ots { guard: chain.after(0) }.script_public_key(&kit).unwrap();
    stale.build(&kit, &signature).assert_rejected(&stale.entries(), AT_OTS);

    // The next key does sign it.
    (replay.owner_signed(&kit, chain.key(1))).assert_accepted(&replay.entries());
}

#[test]
fn a_signature_cannot_be_used_on_another_controller_with_the_same_guard() {
    let kit = kit();
    let chain = Chain::new(0x10, 2);
    // An owner who wrongly opens two accounts from one key chain. Each has a controller of its own,
    // and both controllers hold the same guard.
    let (first, first_signer) = open_account(&kit, 0x71, chain.head());
    let (second, second_signer) = open_account(&kit, 0x72, chain.head());
    assert_eq!(first_signer.state, second_signer.state);
    assert_eq!(first_signer.coin.utxo.script_public_key, second_signer.coin.utxo.script_public_key);
    assert_ne!(first.id, second.id);
    assert_ne!(first_signer.id, second_signer.id);

    let plan = spend(
        &first,
        &first_signer,
        chain.after(0),
        vec![kit.deposit(first.id, 0x73, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &plan);
    let signature = chain.key(0).sign(&raw.message());
    raw.build(&kit, &signature).assert_accepted(&raw.entries());

    let other = spend(
        &second,
        &second_signer,
        chain.after(0),
        vec![kit.deposit(second.id, 0x74, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let replay = Raw::honest(&kit, &other);
    replay.build(&kit, &signature).assert_rejected(&replay.entries(), AT_OTS);
    // The key fits that guard too, so only the journal keeps it from signing for both. Raw, in a
    // test, it does.
    (replay.owner_signed(&kit, chain.key(0))).assert_accepted(&replay.entries());
}

#[test]
fn the_controller_id_alone_separates_otherwise_identical_transactions() {
    let kit = kit();
    let chain = Chain::new(0x10, 2);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let plan = spend(
        &account,
        &signer,
        chain.after(0),
        vec![kit.deposit(account.id, 0x72, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &plan);
    let signature = chain.key(0).sign(&raw.message());
    raw.build(&kit, &signature).assert_accepted(&raw.entries());

    // A fabricated twin: the same outpoints, values, guard and scripts under another controller ID.
    // The controller ID reaches the signature twice: as a field of the message, and inside the
    // engine's signing hash as the covenant ID of output 1.
    let twin_id = Hash::from_bytes([0x44; 32]);
    let mut twin = raw.clone();
    twin.signer = Live { id: twin_id, ..raw.signer.clone() };
    twin.signer.coin.utxo.covenant_id = Some(twin_id);
    twin.outputs[AT_OTS].covenant = Some(CovenantBinding::new(AT_OTS as u16, twin_id));
    assert_eq!(outpoints(&twin), outpoints(&raw));
    assert_ne!(twin.sighash(), raw.sighash());
    assert_ne!(twin.message()[..32], raw.message()[..32]);
    assert_eq!(twin.message()[32..128], raw.message()[32..128]);

    twin.build(&kit, &signature).assert_rejected(&twin.entries(), AT_OTS);
    // The twin's key holder could sign it: the controller has no objection of its own. The account
    // has one. It still names the real controller, and no input carries that ID.
    let tx = twin.owner_signed(&kit, chain.key(0));
    tx.run(&twin.entries(), AT_OTS).unwrap();
    tx.assert_rejected(&twin.entries(), AT_ACCOUNT);
}

#[test]
fn a_signature_cannot_be_used_for_another_account_that_names_the_same_controller() {
    let kit = kit();
    let chain = Chain::new(0x10, 2);
    // Two accounts name one controller. Nothing in a script forbids it: an account names whatever
    // its opener chose.
    let (first, signer) = open_account(&kit, 0x71, chain.head());
    let second = kit.open_account(0x72, signer.id);
    assert_ne!(first.id, second.id);
    assert_eq!(first.state, second.state);

    // The owner signs a payment out of the first.
    let plan = spend(
        &first,
        &signer,
        chain.after(0),
        vec![kit.deposit(first.id, 0x73, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &plan);
    let signature = chain.key(0).sign(&raw.message());
    raw.build(&kit, &signature).assert_accepted(&raw.entries());

    // Before it confirms, somebody presents the same witness with the second account in front: the
    // same controller output, the same guard, the same payee and amount, and the second account's
    // deposit of the same size.
    let other = spend(
        &second,
        &signer,
        chain.after(0),
        vec![kit.deposit(second.id, 0x74, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let replay = Raw::honest(&kit, &other);
    // The message names the account. Its words before the signing hash are otherwise the same. The
    // hash differs too: it covers the outpoint of the account, and the controller's outpoint is the
    // only one the two transactions share.
    assert_eq!(replay.message()[..32], raw.message()[..32]);
    assert_ne!(replay.message()[32..64], raw.message()[32..64]);
    assert_eq!(replay.message()[64..128], raw.message()[64..128]);
    assert_ne!(replay.message()[128..], raw.message()[128..]);
    let (first_inputs, second_inputs) = (outpoints(&raw), outpoints(&replay));
    assert_ne!(second_inputs[AT_ACCOUNT], first_inputs[AT_ACCOUNT]);
    assert_eq!(second_inputs[AT_OTS], first_inputs[AT_OTS]);
    let tx = replay.build(&kit, &signature);
    // The second account finds the controller it names, with the reference to that account. The
    // controller does not see what it signed.
    tx.run(&replay.entries(), AT_ACCOUNT).unwrap();
    tx.assert_rejected(&replay.entries(), AT_OTS);
    // The owner could sign it. The layout itself is fine.
    (replay.owner_signed(&kit, chain.key(0))).assert_accepted(&replay.entries());
}

#[test]
fn the_account_id_alone_separates_otherwise_identical_transactions() {
    let kit = kit();
    let chain = Chain::new(0x10, 2);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    let plan =
        spend(&account, &signer, chain.after(0), vec![coin.clone()], vec![pay(10 * KAS - FEE)]);
    let raw = Raw::honest(&kit, &plan);
    let signature = chain.key(0).sign(&raw.message());
    raw.build(&kit, &signature).assert_accepted(&raw.entries());

    // A fabricated twin: the same outpoints, values, controller, guard and output scripts under a
    // different account ID. The account ID reaches the signature twice: as a field of the message,
    // and inside the engine's signing hash as the covenant ID of the account's successor.
    let twin_id = Hash::from_bytes([0x33; 32]);
    let mut twin = raw.clone();
    twin.account = Live { id: twin_id, ..raw.account.clone() };
    twin.account.coin.utxo.covenant_id = Some(twin_id);
    twin.outputs[AT_ACCOUNT].covenant = Some(CovenantBinding::new(AT_ACCOUNT as u16, twin_id));
    let mut twin_coin = coin;
    twin_coin.utxo.script_public_key = Address::try_new(twin_id).unwrap().script_public_key();
    twin.extras = vec![Extra::address(twin_id, twin_coin)];
    assert_ne!(twin.sighash(), raw.sighash());
    assert_eq!(outpoints(&twin), outpoints(&raw));
    assert_ne!(twin.message(), raw.message());

    twin.build(&kit, &signature).assert_rejected(&twin.entries(), AT_OTS);
    // The twin's own key holder could sign it. The layout itself is fine.
    (twin.owner_signed(&kit, chain.key(0))).assert_accepted(&twin.entries());
}

#[test]
fn a_signature_names_the_outputs_it_spends_and_not_only_the_guard() {
    let kit = kit();
    let chain = Chain::new(0x10, 3);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let deposits =
        [kit.deposit(account.id, 0x72, 10 * KAS), kit.deposit(account.id, 0x73, 10 * KAS)];

    // Two ways the first spend could go: to one payee or to another. Either leaves the controller
    // holding the same guard.
    let to = |script| {
        let mut plan = spend(
            &account,
            &signer,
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
    let (planned_account, planned_signer) = planned.successors(&planned_tx).unwrap();
    let (happened_account, happened_signer) = happened.successors(&happened_tx).unwrap();
    assert_eq!(planned_signer.state, happened_signer.state);
    assert_ne!(planned_signer.coin.outpoint, happened_signer.coin.outpoint);

    // The owner signs the second spend ahead of time, against the outputs the planned first spend
    // would create.
    let next = spend(
        &planned_account,
        &planned_signer,
        chain.after(1),
        vec![deposits[1].clone()],
        vec![pay(10 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &next);
    let signature = chain.key(1).sign(&raw.message());
    raw.build(&kit, &signature).assert_accepted(&raw.entries());

    // The other first spend confirms instead. The guard is the one the signature was made for and
    // the key is the right one, but the account and the controller are other outputs. The signature
    // does not fit.
    let same = spend(
        &happened_account,
        &happened_signer,
        chain.after(1),
        vec![deposits[1].clone()],
        vec![pay(10 * KAS - FEE)],
    );
    let replay = Raw::honest(&kit, &same);
    assert_eq!(replay.message()[..128], raw.message()[..128]);
    replay.build(&kit, &signature).assert_rejected(&replay.entries(), AT_OTS);
}

#[test]
fn the_guard_must_move() {
    let kit = kit();
    // A chain of one key. Its guard commits to no predecessor, so the key may install any guard it
    // signs. Any but two.
    let chain = Chain::new(0x10, 1);
    let fresh = Chain::new(0x40, 2);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let plan = spend(
        &account,
        &signer,
        fresh.head(),
        vec![kit.deposit(account.id, 0x72, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    let honest = Raw::honest(&kit, &plan);
    (honest.owner_signed(&kit, chain.key(0))).assert_accepted(&honest.entries());

    // The guard it opened. The controller would come back as it was, and the same key would sign
    // again.
    let mut stay = honest.clone();
    stay.previous = chain.head();
    stay.outputs[AT_OTS].script_public_key = signer.coin.utxo.script_public_key.clone();
    (stay.owner_signed(&kit, chain.key(0))).assert_rejected(&stay.entries(), AT_OTS);
    // Zero. No key opens it, so the account would be stuck.
    let mut zero = honest.clone();
    zero.previous = [0; 32];
    zero.outputs[AT_OTS].script_public_key =
        Ots { guard: [0; 32] }.script_public_key(&kit).unwrap();
    (zero.owner_signed(&kit, chain.key(0))).assert_rejected(&zero.entries(), AT_OTS);

    // The library refuses both before a key is used.
    for previous in [chain.head(), [0; 32]] {
        let mut plan = plan.clone();
        plan.next_state.guard = previous;
        assert!(plan.check(&kit).is_err());
        assert!(plan.message(&kit).is_err());
    }
    let message = plan.message(&kit).unwrap();
    let refusal = |message: SpendMessage| message.bytes().unwrap_err().to_string();
    assert_eq!(
        refusal(SpendMessage { previous: message.guard, ..message }),
        "a one-time guard cannot stay in place"
    );
    assert_eq!(
        refusal(SpendMessage { previous: [0; 32], ..message }),
        "successor guard must be nonzero"
    );
}

#[test]
fn the_last_key_installs_the_head_it_signs_and_no_other() {
    let kit = kit();
    let chain = Chain::new(0x10, 2);
    let (fresh, other) = (Chain::new(0x40, 2), Chain::new(0x50, 2));
    let (account, signer) = open_account(&kit, 0x71, chain.head());

    // The first key takes the chain to its last guard.
    let first = spend(
        &account,
        &signer,
        chain.after(0),
        vec![kit.deposit(account.id, 0x72, 5 * KAS)],
        vec![pay(5 * KAS - FEE)],
    );
    let (account, signer) = first.successors(&signed(&kit, &first, chain.key(0))).unwrap();

    // The last key signs the head of a fresh chain, and the controller comes back holding it.
    let plan = spend(
        &account,
        &signer,
        fresh.head(),
        vec![kit.deposit(account.id, 0x73, 5 * KAS)],
        vec![pay(5 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &plan);
    let signature = chain.key(1).sign(&raw.message());
    let tx = raw.build(&kit, &signature);
    tx.assert_accepted(&raw.entries());
    let (_, renewed) = plan.successors(&tx).unwrap();
    assert_eq!(renewed.state, Ots { guard: fresh.head() });

    // Somebody substitutes a head of their own. With it the account would be theirs. The head is
    // part of what the key signed.
    let mut stolen = raw.clone();
    stolen.previous = other.head();
    stolen.build(&kit, &signature).assert_rejected(&stolen.entries(), AT_OTS);
    stolen.outputs[AT_OTS].script_public_key =
        Ots { guard: other.head() }.script_public_key(&kit).unwrap();
    stolen.build(&kit, &signature).assert_rejected(&stolen.entries(), AT_OTS);
}

#[test]
fn a_key_before_the_last_installs_only_its_chains_next_guard() {
    let kit = kit();
    let chain = Chain::new(0x10, 3);
    let fresh = Chain::new(0x40, 2);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let plan = spend(
        &account,
        &signer,
        chain.after(0),
        vec![kit.deposit(account.id, 0x72, 5 * KAS)],
        vec![pay(5 * KAS - FEE)],
    );
    let honest = Raw::honest(&kit, &plan);
    (honest.owner_signed(&kit, chain.key(0))).assert_accepted(&honest.entries());

    // The owner's own key signs another guard: a fresh head, or the one two steps on. The guard it
    // opens commits to the key together with the next guard, so the chain cannot be left or
    // shortened before its end.
    for guard in [fresh.head(), chain.after(1)] {
        let mut jump = honest.clone();
        jump.previous = guard;
        jump.outputs[AT_OTS].script_public_key = Ots { guard }.script_public_key(&kit).unwrap();
        (jump.owner_signed(&kit, chain.key(0))).assert_rejected(&jump.entries(), AT_OTS);
    }
}

#[test]
fn keys_sign_in_chain_order() {
    let kit = kit();
    let chain = Chain::new(0x10, 3);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let plan = spend(
        &account,
        &signer,
        chain.after(0),
        vec![kit.deposit(account.id, 0x72, 5 * KAS)],
        vec![pay(5 * KAS - FEE)],
    );
    let honest = Raw::honest(&kit, &plan);

    // The second key while the first guard is live: installing the guard the first key would, or
    // the one it would install in its own turn.
    (honest.owner_signed(&kit, chain.key(1))).assert_rejected(&honest.entries(), AT_OTS);
    let mut ahead = honest.clone();
    ahead.previous = chain.after(1);
    ahead.outputs[AT_OTS].script_public_key =
        Ots { guard: chain.after(1) }.script_public_key(&kit).unwrap();
    (ahead.owner_signed(&kit, chain.key(1))).assert_rejected(&ahead.entries(), AT_OTS);
    // The last key likewise.
    (honest.owner_signed(&kit, chain.key(2))).assert_rejected(&honest.entries(), AT_OTS);

    // The first key signs, and the guard moves.
    let tx = honest.owner_signed(&kit, chain.key(0));
    tx.assert_accepted(&honest.entries());
    let (account, signer) = plan.successors(&tx).unwrap();

    // The first key again, on the successor: for the next guard, or for any other. A used key opens
    // nothing.
    let again = spend(
        &account,
        &signer,
        chain.after(1),
        vec![kit.deposit(account.id, 0x73, 5 * KAS)],
        vec![pay(5 * KAS - FEE)],
    );
    let raw = Raw::honest(&kit, &again);
    (raw.owner_signed(&kit, chain.key(0))).assert_rejected(&raw.entries(), AT_OTS);
    (raw.owner_signed(&kit, chain.key(1))).assert_accepted(&raw.entries());
}

#[test]
fn the_script_accepts_two_transactions_under_one_key() {
    let kit = kit();
    let chain = Chain::new(0x10, 2);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);

    // Key 0 signs two different payments of the same coin, on purpose and raw. A wallet must never
    // do this.
    let mut plans = Vec::new();
    for script in [ScriptPublicKey::ordinary(), ScriptPublicKey::other()] {
        let mut plan =
            spend(&account, &signer, chain.after(0), vec![coin.clone()], vec![pay(10 * KAS - FEE)]);
        plan.outputs[0].script_public_key = script;
        plans.push(plan);
    }
    let signatures: Vec<_> = plans.iter().map(|plan| signature(&kit, plan, chain.key(0))).collect();
    assert_ne!(signatures[0], signatures[1]);
    // Each is valid on its own. They spend the same outputs, so at most one confirms, and nothing
    // on chain is lost by that.
    for (plan, signature) in plans.iter().zip(&signatures) {
        plan.prove(&kit, signature).unwrap();
    }
    // What is lost is off chain: the two proofs open different digits of the same key. In every
    // lane where they differ, the lower one reveals a chain value the other signature kept back.
    let lanes = (0..64).filter(|lane| {
        signatures[0].proof[32 * lane..32 * lane + 32]
            != signatures[1].proof[32 * lane..32 * lane + 32]
    });
    assert!(lanes.count() > 0);
}
