//! The controller's successor: the key it holds next.
//!
//! The witness names the next key, and the successor's script holds it. The signature covers that
//! script like every output, so the next key is the one the owner signed. It may be the key the
//! controller holds now.
//!
//! The account names the controller directly: the account is input 0, the controller input 1 and
//! the coin input 2. Every transaction runs in Rusty Kaspa's script engine with covenant rules on.
//! That is local execution, not acceptance by a node. Every key is a public test value.

mod common;

use argent_runtime::InputSigScript;
use common::*;
use kaa_devkit_argent::Controller;
use kaa_devkit_wallet::{Coin, P2sh, Word};
use kaa_examples_sigscheme_schnorr::{Schnorr, SchnorrState, Spend};
use kaspa_consensus_core::tx::{Transaction, TransactionOutput};
use kaspa_txscript_errors::TxScriptError;

/// The payment after `plan`, which confirmed in `tx`: 1 KAS out of the change at the account's
/// address, the rest back there less the fee, and the controller leaving holding `next_key`.
fn after(scene: &Scene, plan: &Spend, tx: &Transaction, next_key: Word) -> Spend {
    let (account, signer) = plan.successors(tx).unwrap();
    let change = Coin::from_output(tx, AT_CHANGE as u32).unwrap();
    let rest = TransactionOutput::new(
        change.utxo.amount - KAS - FEE,
        scene.kit.framework.address(account.id).unwrap().script_public_key(),
    );
    Spend {
        account,
        signer,
        next: SchnorrState { key: next_key },
        outputs: vec![paid_out(KAS), rest],
        coins: vec![change],
        ..plan.clone()
    }
}

#[test]
fn the_next_key_is_fixed_by_the_signature_and_nobody_else_changes_it() {
    // Shows: the owner signs a payment that installs a new key. Somebody who holds the signed
    // transaction puts a key of their own into the witness: the controller refuses, because the
    // successor's script holds the key the owner signed. They put their key into the successor's
    // script as well: the controller refuses, because the signature covers that script. Neither the
    // account nor the coin refuses either change.
    let scene = scene(0x41);
    let kit = &scene.kit;
    let plan = scene.plan(public(0x42), scene.payment().outputs);
    let signature = plan.sign(kit, &scene.owner).unwrap();
    let tx = plan.prove(kit, &signature).unwrap();
    let entries = plan.entries();
    tx.assert_accepted(&entries);
    let (_, controller) = plan.successors(&tx).unwrap();
    assert_eq!(controller.state, SchnorrState { key: public(0x42) });
    controller.check(kit).unwrap();

    let theirs = public(0x43);
    let mut witness_only = tx.clone();
    put_signature(kit, &mut witness_only, AT_CONTROLLER, &scene.controller, &signature, theirs);
    assert_refused_by(&witness_only, &entries, &[AT_CONTROLLER]);

    let mut both = witness_only.clone();
    both.outputs[AT_CONTROLLER] = controller_output(kit, &scene.controller, theirs, AT_CONTROLLER);
    both.finalize();
    assert_refused_by(&both, &entries, &[AT_CONTROLLER]);
}

#[test]
fn the_key_may_stay_or_be_replaced() {
    // Shows: replacing the key is allowed and not required. A payment that keeps the key passes,
    // and the same key signs the next one. A payment that installs another key passes, and that key
    // signs the next one. A payment may also install a key the controller held before.
    let scene = scene(0x44);
    let kit = &scene.kit;
    let first = scene.payment();
    let (tx, _) = scene.signed(&first);
    let (_, controller) = first.successors(&tx).unwrap();
    assert_eq!(
        controller.coin.utxo.script_public_key,
        scene.controller.coin.utxo.script_public_key
    );

    let keeping = after(&scene, &first, &tx, scene.controller.state.key);
    let tx = keeping.prove(kit, &keeping.sign(kit, &scene.owner).unwrap()).unwrap();
    tx.assert_accepted(&keeping.entries());

    let replacing = after(&scene, &keeping, &tx, public(0x45));
    let tx = replacing.prove(kit, &replacing.sign(kit, &scene.owner).unwrap()).unwrap();
    tx.assert_accepted(&replacing.entries());
    let (_, controller) = replacing.successors(&tx).unwrap();
    assert_eq!(controller.state.key, public(0x45));

    // Back to the first key, signed by the second.
    let back = after(&scene, &replacing, &tx, scene.controller.state.key);
    let tx = back.prove(kit, &back.sign(kit, &key(0x45)).unwrap()).unwrap();
    tx.assert_accepted(&back.entries());
    assert_eq!(back.successors(&tx).unwrap().1.state, scene.controller.state);
}

#[test]
fn the_controller_is_spent_again_with_the_next_key_and_not_with_a_key_it_no_longer_holds() {
    // Shows: after a payment that installs a new key, the new key signs the next payment and every
    // input passes. The key the controller held before signs exactly the same transaction, and the
    // controller refuses. The library refuses to assemble it as well.
    let scene = scene(0x46);
    let kit = &scene.kit;
    let first = scene.plan(public(0x47), scene.payment().outputs);
    let (tx, _) = scene.signed(&first);
    let second = after(&scene, &first, &tx, public(0x47));

    let new = second.sign(kit, &key(0x47)).unwrap();
    let paid = second.prove(kit, &new).unwrap();
    paid.assert_accepted(&second.entries());

    let old = second.sign(kit, &scene.owner).unwrap();
    assert!(second.assemble(kit, &old).is_err());
    let mut tx = paid.clone();
    put_signature(kit, &mut tx, AT_CONTROLLER, &second.signer, &old, second.next.key);
    assert_refused_by(&tx, &second.entries(), &[AT_CONTROLLER]);
}

#[test]
fn a_signature_does_not_serve_the_controllers_next_state() {
    // Shows: a signature names the outputs it spends, not only the key. The key stays in place
    // through a payment. Its signature over that payment, put into the next payment of the same
    // account and the same controller under the same key, is refused by the controller: the
    // controller's outpoint is another.
    let scene = scene(0x48);
    let kit = &scene.kit;
    let first = scene.payment();
    let used = first.sign(kit, &scene.owner).unwrap();
    let tx = first.prove(kit, &used).unwrap();
    let second = after(&scene, &first, &tx, scene.controller.state.key);
    assert_eq!(second.signer.state, scene.controller.state);
    assert_ne!(second.signer.coin.outpoint, scene.controller.coin.outpoint);
    let fresh = second.sign(kit, &scene.owner).unwrap();
    let paid = second.prove(kit, &fresh).unwrap();
    let mut replayed = paid.clone();
    put_signature(kit, &mut replayed, AT_CONTROLLER, &second.signer, &used, second.next.key);
    assert_refused_by(&replayed, &second.entries(), &[AT_CONTROLLER]);
}

#[test]
fn a_next_key_that_is_no_key_is_installed_and_then_nothing_signs() {
    // Shows: the script does not judge the next key, and the library does. 32 bytes of zero are no
    // x coordinate of a point on the curve, so no secret key has them as its public key. The
    // library refuses to sign a payment that installs them. Signed by hand past the library, every
    // input passes. After that the engine refuses any signature for the controller, with an error
    // about the key: the controller and the account that names it are frozen.
    assert!(secp256k1::XOnlyPublicKey::from_slice(&[0; 32]).is_err());
    let scene = scene(0x49);
    let kit = &scene.kit;
    let first = scene.plan([0; 32], scene.payment().outputs);
    let why = "the next key is not an x-only public key of secp256k1";
    assert_eq!(first.signing_hash(kit).unwrap_err().to_string(), why);
    assert_eq!(first.sign(kit, &scene.owner).unwrap_err().to_string(), why);
    let mut tx = first.unsigned(kit).unwrap();
    let entries = first.entries();
    let account = &first.account;
    put_framework_witnesses(
        kit,
        &mut tx,
        &entries,
        Some((account, account.account.controller)),
        &[(AT_COIN, account.id)],
        &[],
    );
    sign_exactly(kit, &mut tx, &entries, AT_CONTROLLER, &scene.controller, &scene.owner, [0; 32]);
    tx.assert_accepted(&entries);
    let (_, frozen) = first.successors(&tx).unwrap();
    assert_eq!(frozen.state.key, [0; 32]);

    let second = after(&scene, &first, &tx, scene.controller.state.key);
    let mut tx = second.unsigned(kit).unwrap();
    let entries = second.entries();
    let account = &second.account;
    put_framework_witnesses(
        kit,
        &mut tx,
        &entries,
        Some((account, account.account.controller)),
        &[(AT_COIN, account.id)],
        &[],
    );
    for signer in [&scene.owner, &key(0x4a)] {
        sign_exactly(kit, &mut tx, &entries, AT_CONTROLLER, &frozen, signer, second.next.key);
        assert!(matches!(tx.run(&entries, AT_CONTROLLER), Err(TxScriptError::InvalidPubkey(_))));
        tx.assert_passes(&entries, AT_ACCOUNT);
        tx.assert_passes(&entries, AT_COIN);
    }
    // The library assembles nothing for it.
    assert!(second.assemble(kit, &second.sign(kit, &scene.owner).unwrap()).is_err());
}

#[test]
fn a_controller_is_opened_only_for_an_x_only_key() {
    // Shows: the library opens no controller for 32 bytes that are no x-only public key, and takes
    // no opening of one, made past it, for a controller. Such a controller is frozen from the
    // start, as the test above shows for one that installs such a key.
    let kit = kit();
    let state = SchnorrState { key: [0; 32] };
    let why = "the key is not an x-only public key of secp256k1";
    let funding = Coin::funding(0x4b, 1, RESERVE + FEE);
    let refused =
        Schnorr::genesis(&kit, &funding, InputSigScript::ordinary(), &state, RESERVE, &[]);
    assert_eq!(refused.unwrap_err().to_string(), why);
    let opening = kit
        .launch(
            &funding,
            InputSigScript::ordinary(),
            Schnorr::ACTOR,
            state.artifact(),
            RESERVE,
            &[],
        )
        .unwrap();
    assert_eq!(Schnorr::verify_genesis(&opening, &kit, &state).unwrap_err().to_string(), why);
}
