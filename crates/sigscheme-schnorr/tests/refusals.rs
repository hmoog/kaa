//! A signed payment cannot be changed, and no other signature takes its
//! place.
//!
//! Each test takes the payment the library assembled, with the owner's
//! signature, changes one thing, and names the inputs that refuse. Where
//! only the controller is named, the account and the coin pass: the refusal
//! is the signature check's. The account names the controller directly: the
//! account is input 0, the controller input 1 and the coin input 2. Every
//! transaction runs in Rusty Kaspa's script engine with covenant rules on.
//! That is local execution, not acceptance by a node.

mod common;

use common::*;
use kaa_devkit_argent::{Coin, spend::signing_hash};
use kaspa_consensus_core::{
    hashing::{
        sighash::{SigHashReusedValuesUnsync, calc_schnorr_signature_hash},
        sighash_type::{SIG_HASH_ALL, SigHashType},
    },
    tx::{PopulatedTransaction, Transaction, TransactionInput, UtxoEntry},
};
use kaspa_txscript_errors::TxScriptError;

/// The owner's payment, signed and assembled, with what it spends.
fn signed(scene: &Scene) -> (Transaction, Vec<UtxoEntry>) {
    let (tx, entries) = scene.signed(&scene.payment());
    assert_accepted(&tx, &entries);
    (tx, entries)
}

/// `tx` after `change`, with its ID recomputed. The witnesses stay.
fn changed(tx: &Transaction, change: impl FnOnce(&mut Transaction)) -> Transaction {
    let mut tx = tx.clone();
    change(&mut tx);
    tx.finalize();
    tx
}

#[test]
fn an_output_redirected_after_signing_is_refused() {
    // Shows: the payee and the change are fixed by the signature. Sent to
    // another script after signing, either is refused by the controller,
    // and by nothing else.
    let scene = scene(0x21);
    let (tx, entries) = signed(&scene);
    for at in [AT_PAYEE, AT_CHANGE] {
        let redirected = changed(&tx, |tx| tx.outputs[at].script_public_key = other_script());
        assert_refused_by(&redirected, &entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn a_changed_amount_or_fee_is_refused() {
    // Shows: every amount is fixed by the signature, and with it the fee.
    // One sompi more or less to the payee or the change, which lowers or
    // raises the fee, is refused by the controller. The two successors
    // keep their values by their own rules as well.
    let scene = scene(0x22);
    let (tx, entries) = signed(&scene);
    for at in [AT_PAYEE, AT_CHANGE] {
        for delta in [-1i64, 1, -(KAS as i64)] {
            let shifted = changed(&tx, |tx| {
                tx.outputs[at].value = tx.outputs[at].value.checked_add_signed(delta).unwrap()
            });
            assert_refused_by(&shifted, &entries, &[AT_CONTROLLER]);
        }
    }
    // One sompi out of a successor into the payee: the fee stays, and the
    // signature refuses. The account also refuses a lower value of its own.
    let from_account = changed(&tx, |tx| {
        tx.outputs[AT_ACCOUNT].value -= 1;
        tx.outputs[AT_PAYEE].value += 1;
    });
    assert_refused_by(&from_account, &entries, &[AT_ACCOUNT, AT_CONTROLLER]);
    let from_controller = changed(&tx, |tx| {
        tx.outputs[AT_CONTROLLER].value -= 1;
        tx.outputs[AT_PAYEE].value += 1;
    });
    assert_refused_by(&from_controller, &entries, &[AT_CONTROLLER]);
}

#[test]
fn a_signature_by_another_key_is_refused() {
    // Shows: only the key the controller holds signs for it. A stranger
    // signs the exact signing hash of the controller's input, of the
    // owner's payment and of one redirected to the stranger. Both are
    // refused by the controller and by nothing else.
    let scene = scene(0x23);
    let kit = &scene.kit;
    let (tx, entries) = signed(&scene);
    let stranger = key(0x24);
    for tx in
        [tx.clone(), changed(&tx, |tx| tx.outputs[AT_PAYEE].script_public_key = other_script())]
    {
        let mut theirs = tx.clone();
        sign_exactly(
            kit,
            &mut theirs,
            &entries,
            AT_CONTROLLER,
            &scene.controller,
            &stranger,
            public(0x24),
        );
        assert_refused_by(&theirs, &entries, &[AT_CONTROLLER]);
        // The same stranger's witness, with the owner's key left as the
        // next key, is refused all the same.
        let mut kept = tx.clone();
        sign_exactly(
            kit,
            &mut kept,
            &entries,
            AT_CONTROLLER,
            &scene.controller,
            &stranger,
            scene.controller.state.key,
        );
        assert_refused_by(&kept, &entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn a_signature_made_for_another_transaction_is_refused() {
    // Shows: the owner's signature over one payment does not serve
    // another payment from the same account and controller: one with
    // another payee amount, or one that pays everything out. Each is
    // refused by the controller, and by nothing else.
    let scene = scene(0x25);
    let kit = &scene.kit;
    let (tx, entries) = signed(&scene);
    let others = [
        scene.plan(
            scene.controller.state.key,
            vec![paid_out(5 * KAS), paid_out(DEPOSIT - 5 * KAS - FEE)],
        ),
        scene.plan(scene.controller.state.key, vec![paid_out(DEPOSIT - FEE)]),
    ];
    for other in others {
        let (theirs, _) = scene.signed(&other);
        // Their signature in this transaction.
        let signature = other.sign(kit, &scene.owner).unwrap();
        let mut swapped = tx.clone();
        put_signature(
            kit,
            &mut swapped,
            AT_CONTROLLER,
            &scene.controller,
            &signature,
            scene.controller.state.key,
        );
        assert_refused_by(&swapped, &entries, &[AT_CONTROLLER]);
        // And this transaction's witness in theirs.
        let mut back = theirs.clone();
        back.inputs[AT_CONTROLLER].signature_script =
            tx.inputs[AT_CONTROLLER].signature_script.clone();
        back.finalize();
        assert_refused_by(&back, &other.entries(), &[AT_CONTROLLER]);
    }
}

/// The engine's signing hash of the controller's input of `tx` under
/// `hash_type`.
fn hash_under(tx: &Transaction, entries: &[UtxoEntry], hash_type: SigHashType) -> [u8; 32] {
    let reused = SigHashReusedValuesUnsync::new();
    calc_schnorr_signature_hash(
        &PopulatedTransaction::new(tx, entries.to_vec()),
        AT_CONTROLLER,
        hash_type,
        &reused,
    )
    .as_bytes()
}

#[test]
fn a_witness_cannot_choose_a_weaker_hash_type() {
    // Shows: the hash type is "all", whatever the witness holds. The owner
    // signs the payment, redirected to a stranger, under each weaker hash
    // type: "none" and "single", which leave out all outputs or all but
    // one, and each of the three with "anyone can pay", which leaves out
    // the other inputs. Each signature is good for the hash it signs, and
    // each is refused by the controller: as 64 bytes, because the script
    // appends the type byte for "all" and the engine checks against that
    // hash, and as 65 bytes with its own type byte, because the script
    // refuses a signature of that length on entry.
    let scene = scene(0x26);
    let kit = &scene.kit;
    let (tx, entries) = signed(&scene);
    let redirected = changed(&tx, |tx| tx.outputs[AT_PAYEE].script_public_key = other_script());
    let all = hash_under(&redirected, &entries, SIG_HASH_ALL);
    assert_eq!(all, signing_hash(&redirected, &entries, AT_CONTROLLER).unwrap());
    for byte in [0x02, 0x04, 0x81, 0x82, 0x84] {
        let hash_type = SigHashType::from_u8(byte).unwrap();
        let weaker = hash_under(&redirected, &entries, hash_type);
        assert_ne!(weaker, all);
        let signature = sign(&scene.owner, &weaker);
        // The signature is good for the hash it signs.
        let message = secp256k1::Message::from_digest(weaker);
        let schnorr = secp256k1::schnorr::Signature::from_slice(&signature).unwrap();
        secp256k1::SECP256K1
            .verify_schnorr(&schnorr, &message, &scene.owner.x_only_public_key().0)
            .unwrap();

        let mut bare = redirected.clone();
        put_signature(
            kit,
            &mut bare,
            AT_CONTROLLER,
            &scene.controller,
            &signature,
            scene.controller.state.key,
        );
        assert_refused_by(&bare, &entries, &[AT_CONTROLLER]);
        let mut typed = redirected.clone();
        let with_type = [&signature[..], &[byte]].concat();
        put_signature(
            kit,
            &mut typed,
            AT_CONTROLLER,
            &scene.controller,
            &with_type,
            scene.controller.state.key,
        );
        assert!(matches!(run(&typed, &entries, AT_CONTROLLER), Err(TxScriptError::VerifyError)));
        assert_refused_by(&typed, &entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn signatures_of_the_wrong_length_are_refused() {
    // Shows: the signature is exactly 64 bytes. None, one byte, 63 bytes,
    // the owner's own signature with the type byte for "all" appended, the
    // same with any other byte, and 128 bytes are each refused by the
    // controller, before any signature check: the script checks the
    // length of the argument on entry.
    let scene = scene(0x27);
    let kit = &scene.kit;
    let (tx, entries) = signed(&scene);
    let good = sign(&scene.owner, &signing_hash(&tx, &entries, AT_CONTROLLER).unwrap());
    let wrong: [Vec<u8>; 6] = [
        vec![],
        vec![0x01],
        good[..63].to_vec(),
        [&good[..], &[0x01]].concat(),
        [&good[..], &[0x00]].concat(),
        [&good[..], &good[..]].concat(),
    ];
    for signature in wrong {
        let mut tx = tx.clone();
        put_signature(
            kit,
            &mut tx,
            AT_CONTROLLER,
            &scene.controller,
            &signature,
            scene.controller.state.key,
        );
        assert!(
            matches!(run(&tx, &entries, AT_CONTROLLER), Err(TxScriptError::VerifyError)),
            "{} bytes",
            signature.len()
        );
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }
    // The 64 bytes themselves pass.
    let mut tx = tx.clone();
    put_signature(
        kit,
        &mut tx,
        AT_CONTROLLER,
        &scene.controller,
        &good,
        scene.controller.state.key,
    );
    assert_accepted(&tx, &entries);
}

#[test]
fn nothing_can_be_added_to_or_taken_from_the_signed_transaction() {
    // Shows: the signature covers every input by its outpoint and every
    // output, so the transaction has no part outside it. A coin a stranger
    // appends, with or without an output that takes it back, an output
    // paid out of the fee, a coin left out or swapped for another coin of
    // the same account: each is refused by the controller. The coin the
    // stranger appends is signed over the changed transaction and passes.
    let scene = scene(0x28);
    let kit = &scene.kit;
    let (tx, entries) = signed(&scene);
    let theirs = funding(0x29, 0, KAS);
    let appended = |with_output: bool| {
        let mut tx = tx.clone();
        let mut entries = entries.clone();
        tx.inputs.push(TransactionInput::new_with_compute_budget(theirs.outpoint, vec![], 0, 0));
        entries.push(theirs.utxo.clone());
        if with_output {
            tx.outputs.push(paid_out(KAS - FEE));
        }
        tx.finalize();
        let last = entries.len() - 1;
        sign_ordinary(&mut tx, &entries, last);
        (tx, entries)
    };
    for with_output in [false, true] {
        let (tx, entries) = appended(with_output);
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }
    let out_of_fee = changed(&tx, |tx| tx.outputs.push(paid_out(FEE / 2)));
    assert_refused_by(&out_of_fee, &entries, &[AT_CONTROLLER]);

    // The coin left out: the payee gets what is left. The account and the
    // controller are all the transaction spends.
    let without = changed(&tx, |tx| {
        tx.inputs.pop();
        tx.outputs.truncate(AT_PAYEE);
    });
    assert_refused_by(&without, &entries[..AT_COIN], &[AT_CONTROLLER]);

    // Another coin of the same account in its place, of the same value.
    let other: Coin = deposit(kit, scene.account.id, 0x2a, DEPOSIT);
    assert_ne!(other.outpoint, scene.coin.outpoint);
    let swapped = changed(&tx, |tx| tx.inputs[AT_COIN].previous_outpoint = other.outpoint);
    let mut swapped_entries = entries.clone();
    swapped_entries[AT_COIN] = other.utxo.clone();
    assert_refused_by(&swapped, &swapped_entries, &[AT_CONTROLLER]);
}
