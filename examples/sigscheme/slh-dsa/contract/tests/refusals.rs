//! A signed payment cannot be changed, and no other signature takes its place.
//!
//! Each test takes the payment the library assembled, with the owner's signature, changes one
//! thing, and names the inputs that refuse. Where only the controller is named, the account and the
//! coin pass: the refusal is the signature check's. The account names the controller directly: the
//! account is input 0, the controller input 1 and the coin input 2. Every transaction runs in Rusty
//! Kaspa's script engine with covenant rules on. That is local execution, not acceptance by a node.

use kaa_examples_sigscheme_slh_dsa_contract::SlhDsa;
use kaa_examples_sigscheme_slh_dsa_testing::*;
use kaspa_consensus_core::tx::{ScriptPublicKey, Transaction, UtxoEntry};

/// The owner's payment, signed and assembled, with what it spends and its signature.
fn signed(scene: &Scene) -> (Transaction, Vec<UtxoEntry>, Signature) {
    let plan = scene.payment();
    let signature = plan.sign(&scene.kit, &scene.owner).unwrap();
    let tx = plan.assemble(&scene.kit, &signature).unwrap();
    let entries = plan.entries();
    tx.assert_accepted(&entries);
    (tx, entries, signature)
}

/// `tx` after `change`, with its ID recomputed. The witnesses stay.
fn changed(tx: &Transaction, change: impl FnOnce(&mut Transaction)) -> Transaction {
    let mut tx = tx.clone();
    change(&mut tx);
    tx.finalize();
    tx
}

#[test]
fn a_signed_payment_cannot_be_changed() {
    // Shows: the payee, the change and every amount are fixed by the signature, and with them the
    // fee. An output sent to another script after signing, or one sompi more or less in an output,
    // is refused by the controller and by nothing else. Neither the account nor the controller has
    // a rule on its own value: one sompi out of the controller's successor into the payee is
    // refused by the signature as well.
    let scene = scene(0x21);
    let (tx, entries, _) = signed(&scene);
    for at in [AT_PAYEE, AT_CHANGE] {
        let redirected =
            changed(&tx, |tx| tx.outputs[at].script_public_key = ScriptPublicKey::other());
        redirected.assert_refused_by(&entries, &[AT_CONTROLLER]);
        for delta in [-1i64, 1] {
            let shifted = changed(&tx, |tx| {
                tx.outputs[at].value = tx.outputs[at].value.checked_add_signed(delta).unwrap()
            });
            shifted.assert_refused_by(&entries, &[AT_CONTROLLER]);
        }
    }
    let from_controller = changed(&tx, |tx| {
        tx.outputs[AT_CONTROLLER].value -= 1;
        tx.outputs[AT_PAYEE].value += 1;
    });
    from_controller.assert_refused_by(&entries, &[AT_CONTROLLER]);
}

#[test]
fn no_other_signature_takes_its_place() {
    // Shows: only the key the controller holds signs for it, and only for the transaction it
    // signed. A stranger signs the exact signing hash of the controller's input, and the controller
    // refuses. The owner's signature over another payment from the same account and controller is
    // refused in this one, and this one's witness is refused in the other. Nothing else refuses.
    let scene = scene(0x23);
    let kit = &scene.kit;
    let (tx, entries, _) = signed(&scene);
    let held = scene.controller.state.key;

    let mut theirs = tx.clone();
    sign_exactly(kit, &mut theirs, &entries, AT_CONTROLLER, &scene.controller, &key(0x24), held);
    theirs.assert_refused_by(&entries, &[AT_CONTROLLER]);

    let other = scene.plan(held, vec![pay(DEPOSIT - FEE)]);
    let for_the_other = other.sign(kit, &scene.owner).unwrap();
    let mut swapped = tx.clone();
    put_signature(kit, &mut swapped, AT_CONTROLLER, &scene.controller, &for_the_other, held);
    swapped.assert_refused_by(&entries, &[AT_CONTROLLER]);
    let mut back = other.assemble(kit, &for_the_other).unwrap();
    back.inputs[AT_CONTROLLER].signature_script = tx.inputs[AT_CONTROLLER].signature_script.clone();
    back.finalize();
    back.assert_refused_by(&other.entries(), &[AT_CONTROLLER]);
}

#[test]
fn a_signature_that_is_changed_or_of_another_length_is_refused() {
    // Shows: the engine verifies the 7,856 bytes the key made, and no others. With one bit changed,
    // at its start, in its middle or at its end, the signature is refused by the controller. So is
    // one that is a byte short or a byte long, which the script refuses by its length before the
    // engine verifies anything. Nothing else refuses.
    let scene = scene(0x25);
    let kit = &scene.kit;
    let (tx, entries, signature) = signed(&scene);
    let held = scene.controller.state.key;
    for at in [0, SlhDsa::SIGNATURE_LEN / 2, SlhDsa::SIGNATURE_LEN - 1] {
        let mut flipped = signature;
        flipped[at] ^= 1;
        let mut tx = tx.clone();
        put_signature(kit, &mut tx, AT_CONTROLLER, &scene.controller, &flipped, held);
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
    let long = [&signature[..], &[0u8][..]].concat();
    for other in [&signature[..SlhDsa::SIGNATURE_LEN - 1], &long[..]] {
        let mut tx = tx.clone();
        put_signature(kit, &mut tx, AT_CONTROLLER, &scene.controller, other, held);
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
}
