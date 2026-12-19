//! The SLH-DSA sigscheme in a slot of a recovery policy.
//!
//! kaa-examples-policy-recovery-contract is a dev-dependency here. Its controller is a policy: it
//! holds no key, names a spend controller and a recovery controller, and is spent only beside one
//! of them. Its library hands it out as a `PolicyCall`, on its spend path or on its recovery path,
//! and this library lays the policy between the account and the SLH-DSA sigscheme that signs.
//! Neither library knows the other.
//!
//! The layout is the one this library builds: the account at input 0, the recovery policy at input
//! 1, the SLH-DSA sigscheme that signs at input 2, the coin at input 3. The witness of each
//! controller starts with the reference to the input before it: the account asks the recovery
//! policy, and the recovery policy asks the SLH-DSA sigscheme. These tests sit in a file of their
//! own because they depend on the recovery policy's script.
//!
//! Every transaction runs in Rusty Kaspa's script engine with covenant rules on. That is local
//! execution, not acceptance by a node. Every key is a public test value.

use kaa_core_account::{Account, AccountOperation::Keep, CallerRef};
use kaa_core_devkit::{Coin, Live, Spend};
use kaa_examples_policy_recovery_contract::{Recovery, RecoveryCall, RecoveryPolicy};
use kaa_examples_sigscheme_slh_dsa_contract::SlhDsa;
use kaa_examples_sigscheme_slh_dsa_testing::*;

/// An account behind a recovery policy that names one SLH-DSA sigscheme to spend and another to
/// recover. It holds one coin.
struct Behind {
    spender: Live<SlhDsa>,
    rescuer: Live<SlhDsa>,
    controller: Live<RecoveryPolicy>,
    account: Live<Account>,
    coin: Coin,
}

fn behind(tag: u8) -> Behind {
    let spender = open_controller(tag, public(tag));
    let rescuer = open_controller(tag + 1, public(tag + 1));
    let names = RecoveryPolicy { spend: spender.id, recovery: Recovery::Controller(rescuer.id) };
    let controller = fund(tag, 2, names);
    let account = fund_account(tag, controller.id);
    let coin = deposit(account.id, tag, DEPOSIT);
    Behind { spender, rescuer, controller, account, coin }
}

#[test]
fn a_payment_passes_with_the_controller_as_the_spend_controller() {
    // Shows: the SLH-DSA sigscheme signs a payment from behind a recovery policy on its spend path.
    // Every input passes. The recovery policy's witness holds the reference to the account and
    // nothing of the signature, and the SLH-DSA sigscheme's witness starts with the reference to
    // the recovery policy. The account and the sigscheme come back as they were.
    let scene = behind(0x71);
    let policy = scene.controller.call(RecoveryCall::Spend).unwrap();
    assert!(!policy.changed() && !policy.answers_change());
    let plan = Plan::new(Spend::new(&scene.account, &scene.spender, scene.spender.state))
        .path(vec![policy])
        .coins(vec![scene.coin.clone()])
        .outputs(vec![pay(DEPOSIT - FEE)]);
    assert_eq!(plan.sigscheme_index(), AT_SIGNER);
    let tx = plan.assemble_relayable(&plan.sign(&key(0x71)).unwrap()).unwrap();
    let entries = plan.entries();
    assert_eq!(entries.len(), 4);
    tx.assert_accepted(&entries);
    let caller_ref = caller_at(0, scene.account.state.is_changed_by(Keep));
    assert_eq!(
        tx.inputs[AT_CONTROLLER].signature_script,
        scene.controller.state.spend_signature_script(&caller_ref).unwrap()
    );
    // Input 1, only spent.
    assert_eq!(
        tx.inputs[AT_SIGNER].signature_script[..3],
        *CallerRef::new(1, false).unwrap().script()
    );
    let (account, spender) = plan.successors(&tx).unwrap();
    assert_eq!(account.state, scene.account.state);
    assert_eq!(spender.state, scene.spender.state);
}

#[test]
fn a_repair_passes_with_the_controller_as_the_recovery_controller() {
    // Shows: the SLH-DSA sigscheme named for recovery signs a repair: the recovery policy takes its
    // recovery path and comes back naming a fresh SLH-DSA sigscheme for spending. The coin pays the
    // fee and goes back to the account's address. Every input passes: the recovery policy is
    // changed, so it asks the SLH-DSA sigscheme about a change. The recovery sigscheme comes back
    // holding its key, which can sign the next repair, and the fresh controller then pays from the
    // same account.
    let scene = behind(0x73);
    let fresh = open_controller(0x75, public(0x75));
    let next = RecoveryPolicy { spend: fresh.id, recovery: Recovery::Controller(scene.rescuer.id) };
    let policy = scene.controller.call(RecoveryCall::Recover(next)).unwrap();
    assert!(policy.changed() && policy.answers_change());
    let back = change_at(scene.account.id, DEPOSIT - FEE);
    let repair = Plan::new(Spend::new(&scene.account, &scene.rescuer, scene.rescuer.state))
        .path(vec![policy])
        .coins(vec![scene.coin.clone()])
        .outputs(vec![back]);
    let tx = repair.assemble_relayable(&repair.sign(&key(0x74)).unwrap()).unwrap();
    tx.assert_accepted(&repair.entries());
    // Input 1, changed.
    assert_eq!(
        tx.inputs[AT_SIGNER].signature_script[..3],
        *CallerRef::new(1, true).unwrap().script()
    );
    let (account, rescuer) = repair.successors(&tx).unwrap();
    assert_eq!(rescuer.state, scene.rescuer.state);

    // The fresh spend controller pays from the same account.
    let controller = scene.controller.successor(&next, &tx).unwrap();
    controller.check_named_by(&account).unwrap();
    let change = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    let payment = repair
        .account(account)
        .path(vec![controller.call(RecoveryCall::Spend).unwrap()])
        .sigscheme(fresh.clone())
        .next_state(fresh.state)
        .coins(vec![change.clone()])
        .outputs(vec![pay(change.utxo.amount - FEE)]);
    let paid = payment.assemble_relayable(&payment.sign(&key(0x75)).unwrap()).unwrap();
    paid.assert_accepted(&payment.entries());
}

/// Where the SLH-DSA sigscheme that signs stands behind one recovery policy.
const AT_SIGNER: usize = 2;
