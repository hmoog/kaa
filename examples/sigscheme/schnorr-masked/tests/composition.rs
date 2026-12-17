//! The masked Schnorr sigscheme behind a recovery policy of kaa-examples-policy-recovery, in either
//! of its two slots.
//!
//! A recovery policy holds no key. It names a spend controller and a recovery controller and is
//! spent only beside one of them. Here a masked Schnorr sigscheme stands in a slot: the account at
//! input 0, the recovery policy at input 1 on the path, the masked Schnorr sigscheme at input 2,
//! and the coin at input 3. Each library takes a kit of its own over the same apps. The recovery
//! crate is a dev-dependency of this one, and its library knows nothing of this crate.
//!
//! These tests sit in a file of their own because they depend on the recovery policy's script,
//! whose spend path holds the input right before it, where the account stands. This library puts
//! the account at input 0, except in a repair through a lower level, which stands in front of the
//! account (`a_repair_through_a_lower_level_passes`). The outputs of a spend stand in any order the
//! caller gives (`every_order_of_the_outputs_of_a_payment_and_of_a_repair_passes`). Every key is a
//! public test value, and every input runs in Rusty Kaspa's script engine. Nothing is submitted
//! anywhere.

mod common;

use std::sync::OnceLock;

use argent_runtime::InputSigScript;
use common::*;
use kaa_devkit_argent::{Compiled, Controller, Kit};
use kaa_devkit_wallet::{AccountCoin, Coin, Policy, TransactionExt};
use kaa_examples_policy_recovery::{self as recovery, Recoverable, RecoverableState, Recovery};
use kaa_examples_sigscheme_schnorr_masked::{SchnorrMasked, SchnorrMaskedState, Spend};
use kaa_testing::Measurement;
use kaspa_consensus_core::tx::TransactionOutput;

fn recovery_scripts() -> &'static Compiled {
    static BUILT: OnceLock<Compiled> = OnceLock::new();
    BUILT.get_or_init(|| {
        recovery::Recoverable::CONTRACTS.compile(tempfile::tempdir().unwrap().path()).unwrap()
    })
}

/// One kit of each library over the same apps: the framework's two, the recovery crate's one and
/// this crate's one.
struct Kits {
    masked: Kit<'static>,
    rec: Kit<'static>,
}

fn kits() -> Kits {
    Kits {
        masked: scripts().kit(&[&recovery_scripts().artifact]).unwrap(),
        rec: recovery_scripts().kit(&[&scripts().artifact]).unwrap(),
    }
}

/// A recovery policy that names `spend` and `recovery`, opened and verified, and an account that
/// names it with one coin of 10 KAS.
struct Scene {
    kits: Kits,
    controller: Recoverable,
    account: AccountCoin,
    coin: Coin,
    spender: SchnorrMasked,
    recoverer: SchnorrMasked,
}

const SPEND_KEY: Key = Key(0x31);
const RECOVERY_KEY: Key = Key(0x41);

fn scene() -> Scene {
    let kits = kits();
    let spender = open_controller(&kits.masked, 0x30, SPEND_KEY);
    let recoverer = open_controller(&kits.masked, 0x40, RECOVERY_KEY);
    let state =
        RecoverableState { spend: spender.id, recovery: Recovery::Controller(recoverer.id) };
    let tx = Recoverable::genesis(
        &kits.rec,
        &Coin::funding(0x50, 2, RESERVE + FEE),
        InputSigScript::ordinary(),
        &state,
        RESERVE,
        &[],
    )
    .unwrap();
    let controller = Recoverable::verify_genesis(&tx, &kits.rec, &state).unwrap();
    let account = open_account_naming(&kits.masked, 0x51, controller.id);
    let coin = kits.masked.deposit(account.id, 0x52, 10 * KAS);
    Scene { kits, controller, account, coin, spender, recoverer }
}

/// A spend of `coin` with `policy` between the account and `signer`, which installs the commitment
/// of `next`.
fn through(
    account: &AccountCoin,
    policy: Policy,
    signer: &SchnorrMasked,
    next: Key,
    coin: Coin,
    outputs: Vec<TransactionOutput>,
) -> Plan {
    Plan {
        spend: Spend {
            account: account.clone(),
            path: vec![policy],
            repair: false,
            signer: signer.clone(),
            next_controller: None,
            close: false,
            next: SchnorrMaskedState { commitment: next.commitment() },
            coins: vec![coin],
            transfers: vec![],
        },
        outputs,
        lock_time: 0,
        output_order: vec![],
    }
}

/// A payment of 6 KAS from `coin` with the rest less the fee back at the account's address.
fn payment_outputs(kit: &Kit<'_>, account: &AccountCoin, coin: &Coin) -> Vec<TransactionOutput> {
    vec![pay(6 * KAS), kit.change(account.id, coin.utxo.amount - 6 * KAS - FEE)]
}

#[test]
fn a_payment_passes_with_the_controller_as_the_spend_controller() {
    // Shows: the account names a recovery policy, which names this controller for spending. The key
    // signs a payment with four inputs: the account, the recovery policy on its spend path, this
    // controller and the coin. Every input passes under the budget the library commits. The account
    // and the recovery policy come back as they were, and this controller holds the next
    // commitment.
    let scene = scene();
    let kit = &scene.kits.masked;
    let policy = scene.controller.spend_policy(&scene.kits.rec).unwrap();
    assert!(!policy.changed());
    let plan = through(
        &scene.account,
        policy,
        &scene.spender,
        Key(0x32),
        scene.coin.clone(),
        payment_outputs(kit, &scene.account, &scene.coin),
    );
    assert_eq!(plan.signer_index(), 2);
    let tx = signed(kit, &plan, SPEND_KEY);
    let entries = plan.entries();
    tx.assert_accepted(&entries);
    let measured = Measurement::take(&tx, &entries).unwrap();
    measured.check_relay_fee().unwrap();
    println!(
        "payment behind a recovery policy: {} inputs, {} outputs, {} bytes, script units {:?}",
        measured.inputs, measured.outputs, measured.estimated_tx_bytes, measured.script_units
    );

    let (account, spender) = plan.successors(&tx).unwrap();
    assert_eq!(account.account, scene.account.account);
    assert_eq!(spender.state, Key(0x32).state());
    let controller = scene.controller.successor(&scene.controller.state, &tx, 1).unwrap();
    assert_eq!(
        controller.coin.utxo.script_public_key,
        scene.controller.coin.utxo.script_public_key
    );

    // The key that spends cannot move the account. The library refuses to sign it and says why: the
    // recovery policy's spend path holds the input before it, where the account stands. With the
    // account's successor naming another controller, the key signs exactly that transaction all the
    // same, and the recovery policy refuses.
    let mut moving = through(
        &scene.account,
        scene.controller.spend_policy(&scene.kits.rec).unwrap(),
        &scene.spender,
        Key(0x32),
        scene.coin.clone(),
        payment_outputs(kit, &scene.account, &scene.coin),
    );
    moving.next_controller = Some(scene.spender.id);
    let refusal = moving.signing_hash(kit).unwrap_err().to_string();
    assert_eq!(
        refusal,
        "the policy at input 1 holds the input before it, and that input does not come back with its script"
    );
    let m = moving.unsigned(kit).unwrap().signing_hash(&moving.entries(), 2).unwrap();
    assert!(moving.assemble(kit, &SPEND_KEY.signed(&m)).is_err());
    // The same transaction by hand: the account's witness names the other controller, and the key
    // signs it. Only the recovery policy refuses.
    let (mut by_hand, entries) = Layout {
        inputs: vec![
            Extra::account(&scene.account, scene.spender.id),
            Extra { coin: moving.path[0].coin.clone(), unlock: moving.path[0].unlock.clone() },
            Extra::unsigned(scene.spender.coin.clone()),
            Extra::address(kit, scene.account.id, scene.coin.clone()),
        ],
        outputs: moving.unsigned(kit).unwrap().outputs,
    }
    .build();
    sign_controller(
        kit,
        &mut by_hand,
        &entries,
        2,
        &scene.spender.state,
        SPEND_KEY,
        &Key(0x32).state(),
    );
    assert_eq!(by_hand.signing_hash(&entries, 2).unwrap(), m);
    by_hand.assert_refused_by(&entries, &[1]);
}

#[test]
fn a_repair_passes_with_the_controller_as_the_recovery_controller() {
    // Shows: the recovery policy names this controller for recovery. Its key signs a repair: the
    // account, the recovery policy on its recovery path coming back naming a fresh spend
    // controller, this controller, and the coin, which pays the fee. Every input passes. The fresh
    // spend controller, another masked Schnorr sigscheme, then pays through the recovery policy,
    // and the one it replaced opens nothing. The library signs the changed policy only in a spend
    // that says it is a repair.
    let scene = scene();
    let kit = &scene.kits.masked;
    let fresh = open_controller(kit, 0x60, Key(0x61));
    let names =
        RecoverableState { spend: fresh.id, recovery: Recovery::Controller(scene.recoverer.id) };
    let policy = scene.controller.recovery_policy(&scene.kits.rec, &names).unwrap();
    assert!(policy.changed());
    let fee_only = vec![kit.change(scene.account.id, scene.coin.utxo.amount - FEE)];
    let repair =
        through(&scene.account, policy, &scene.recoverer, Key(0x42), scene.coin.clone(), fee_only)
            .repair(true);
    let unsaid = repair.clone().repair(false).signing_hash(kit).unwrap_err().to_string();
    assert_eq!(unsaid, "a policy comes back changed, and the spend does not say it is a repair");
    let tx = signed(kit, &repair, RECOVERY_KEY);
    let entries = repair.entries();
    tx.assert_accepted(&entries);
    let measured = Measurement::take(&tx, &entries).unwrap();
    measured.check_relay_fee().unwrap();
    println!(
        "repair by this controller as the recovery controller: {} inputs, {} outputs, {} bytes, script units {:?}",
        measured.inputs, measured.outputs, measured.estimated_tx_bytes, measured.script_units
    );

    let (account, recoverer) = repair.successors(&tx).unwrap();
    assert_eq!(recoverer.state, Key(0x42).state());
    let controller = scene.controller.successor(&names, &tx, 1).unwrap();
    controller.check(&scene.kits.rec).unwrap();

    // The fresh spend controller pays from the same account.
    let coin = Coin::from_output(&tx, 3).unwrap();
    let policy = controller.spend_policy(&scene.kits.rec).unwrap();
    let outputs = payment_outputs(kit, &account, &coin);
    let payment =
        through(&account, policy.clone(), &fresh, Key(0x62), coin.clone(), outputs.clone());
    let paid = signed(kit, &payment, Key(0x61));
    paid.assert_accepted(&payment.entries());

    // The library refuses to sign the same payment for the spend controller it replaced: the
    // `Policy` the recovery policy hands out asks for the fresh one. Signed by hand, the recovery
    // policy refuses: it no longer names that one.
    let old = through(&account, policy, &scene.spender, Key(0x32), coin, outputs);
    let refusal = old.signing_hash(kit).unwrap_err().to_string();
    assert_eq!(refusal, "policy 0 of the path asks for a controller this spend does not hold");
    let (mut by_hand, entries) = Layout {
        inputs: vec![
            Extra::account(&account, account.account.controller),
            Extra { coin: old.path[0].coin.clone(), unlock: old.path[0].unlock.clone() },
            Extra::unsigned(scene.spender.coin.clone()),
            Extra::address(kit, account.id, old.coins[0].clone()),
        ],
        outputs: old.unsigned(kit).unwrap().outputs,
    }
    .build();
    sign_controller(
        kit,
        &mut by_hand,
        &entries,
        2,
        &scene.spender.state,
        SPEND_KEY,
        &Key(0x32).state(),
    );
    by_hand.assert_refused_by(&entries, &[1]);
}

#[test]
fn a_repair_through_a_lower_level_passes() {
    // Shows: a second level repairs the first. The account names a first recovery policy, which
    // names the scene's recovery policy for recovery. That one names the scene's spend controller,
    // a masked Schnorr sigscheme, for spending. That sigscheme signs a repair: the second level
    // takes its spend path and comes back unchanged, the first takes its recovery path and comes
    // back naming a fresh masked Schnorr sigscheme for spending. The library puts the second level
    // in front of the account, at input 0: on its spend path it holds the input right before it,
    // and in front of the account that is nothing. The account stands at input 1, the first level
    // at input 2, the masked Schnorr sigscheme at input 3. Every input passes, and the fresh
    // controller then pays from the same account.
    let scene = scene();
    let kit = &scene.kits.masked;
    let names = RecoverableState {
        spend: scene.recoverer.id,
        recovery: Recovery::Controller(scene.controller.id),
    };
    let tx = Recoverable::genesis(
        &scene.kits.rec,
        &Coin::funding(0x70, 2, RESERVE + FEE),
        InputSigScript::ordinary(),
        &names,
        RESERVE,
        &[],
    )
    .unwrap();
    let first = Recoverable::verify_genesis(&tx, &scene.kits.rec, &names).unwrap();
    let account = open_account_naming(kit, 0x71, first.id);
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    let fresh = open_controller(kit, 0x73, Key(0x74));
    let next = RecoverableState { spend: fresh.id, ..names };
    let path = vec![
        first.recovery_policy(&scene.kits.rec, &next).unwrap(),
        scene.controller.spend_policy(&scene.kits.rec).unwrap(),
    ];
    let fee_only = vec![kit.change(account.id, coin.utxo.amount - FEE)];
    let repair = Plan::new(account.spend(scene.spender.clone(), Key(0x32).state()))
        .path(path)
        .repair(true)
        .coins(vec![coin])
        .outputs(fee_only);
    assert_eq!(
        (repair.account_index(), repair.policy_indexes(), repair.signer_index()),
        (1, vec![2, 0], 3)
    );
    let tx = signed(kit, &repair, SPEND_KEY);
    let entries = repair.entries();
    assert_eq!(entries.len(), 5);
    tx.assert_accepted(&entries);

    // The first level now names the fresh controller for spending and still names the second for
    // recovery. The fresh controller pays.
    let (account, _) = repair.successors(&tx).unwrap();
    let first = first.successor(&next, &tx, repair.policy_indexes()[0]).unwrap();
    assert_eq!(first.state, next);
    let coin = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    let outputs = payment_outputs(kit, &account, &coin);
    let payment = through(
        &account,
        first.spend_policy(&scene.kits.rec).unwrap(),
        &fresh,
        Key(0x75),
        coin,
        outputs,
    );
    assert_eq!(payment.account_index(), 0);
    let paid = signed(kit, &payment, Key(0x74));
    paid.assert_accepted(&payment.entries());
}

// ---------------------------------------------------------------------------
// Every order of the outputs
// ---------------------------------------------------------------------------

/// `plan` in every order of its outputs, each signed by `key` and assembled by the library, which
/// runs every input as it builds. Every input passes, and the library finds each successor where
/// the order put it. Returns how many orders passed.
fn passes_in_every_order(kit: &Kit<'_>, plan: &Plan, key: Key) -> usize {
    let mut passed = 0;
    for order in orders(plan.output_count()) {
        let ordered = plan.clone().output_order(order);
        let tx = signed(kit, &ordered, key);
        let entries = ordered.entries();
        tx.assert_accepted(&entries);
        let (account, signer) = ordered.successors(&tx).unwrap();
        assert_eq!(
            account.coin.outpoint.index as usize,
            ordered.output_index(ordered.account_index()).unwrap()
        );
        assert_eq!(
            signer.coin.outpoint.index as usize,
            ordered.output_index(ordered.signer_index()).unwrap()
        );
        for (policy, index) in ordered.path.iter().zip(ordered.policy_indexes()) {
            let successor = policy.successor(&tx, index).unwrap();
            assert_eq!(successor.outpoint.index as usize, ordered.output_index(index).unwrap());
        }
        passed += 1;
    }
    passed
}

#[test]
fn every_order_of_the_outputs_of_a_payment_and_of_a_repair_passes() {
    // Shows: the outputs of a spend stand in any order. The library puts them in the order the
    // spend gives (`Spend::output_order`), the key signs exactly that transaction, and every input
    // passes: each script finds its successor by its binding to its input, wherever it stands.
    // Three spends, each in every order of its outputs: a payment of an account that names the
    // masked Schnorr sigscheme directly (four outputs, 24 orders), a payment behind a recovery
    // policy (five, 120) and a repair through a lower level (five, 120).
    let scene = scene();
    let kit = &scene.kits.masked;

    let signer = open_controller(kit, 0x60, Key(0x61));
    let direct = open_account_naming(kit, 0x62, signer.id);
    let coin = kit.deposit(direct.id, 0x63, 10 * KAS);
    let payment =
        plan(&direct, &signer, Key(0x64), vec![coin.clone()], payment_outputs(kit, &direct, &coin));
    assert_eq!(passes_in_every_order(kit, &payment, Key(0x61)), 24);

    let policy = scene.controller.spend_policy(&scene.kits.rec).unwrap();
    let outputs = payment_outputs(kit, &scene.account, &scene.coin);
    let behind =
        through(&scene.account, policy, &scene.spender, Key(0x32), scene.coin.clone(), outputs);
    assert_eq!(passes_in_every_order(kit, &behind, SPEND_KEY), 120);

    let names = RecoverableState {
        spend: scene.recoverer.id,
        recovery: Recovery::Controller(scene.controller.id),
    };
    let tx = Recoverable::genesis(
        &scene.kits.rec,
        &Coin::funding(0x65, 2, RESERVE + FEE),
        InputSigScript::ordinary(),
        &names,
        RESERVE,
        &[],
    )
    .unwrap();
    let first = Recoverable::verify_genesis(&tx, &scene.kits.rec, &names).unwrap();
    let account = open_account_naming(kit, 0x66, first.id);
    let coin = kit.deposit(account.id, 0x67, 10 * KAS);
    let fresh = open_controller(kit, 0x68, Key(0x69));
    let next = RecoverableState { spend: fresh.id, ..names };
    let path = vec![
        first.recovery_policy(&scene.kits.rec, &next).unwrap(),
        scene.controller.spend_policy(&scene.kits.rec).unwrap(),
    ];
    let fee_only = vec![kit.change(account.id, coin.utxo.amount - FEE)];
    let repair = Plan::new(account.spend(scene.spender.clone(), Key(0x32).state()))
        .path(path)
        .repair(true)
        .coins(vec![coin])
        .outputs(fee_only);
    assert_eq!(
        (repair.account_index(), repair.policy_indexes(), repair.signer_index()),
        (1, vec![2, 0], 3)
    );
    assert_eq!(passes_in_every_order(kit, &repair, SPEND_KEY), 120);
}
