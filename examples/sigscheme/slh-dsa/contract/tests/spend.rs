//! Opening an SLH-DSA sigscheme and an account that names it, and the payments the account makes,
//! each by one signature.
//!
//! The account names the controller directly: the account is input 0, the controller input 1 and
//! the coin input 2. Every transaction runs in Rusty Kaspa's script engine with covenant rules on.
//! That is local execution, not acceptance by a node. Every key is a public test value.

use argent_runtime::InputSigScript;
use kaa_core_account::Address;
use kaa_devkit_argent::{Controller, LiveExt, Spend};
use kaa_devkit_wallet::{AddressExt, Coin, Live, Word};
use kaa_examples_sigscheme_slh_dsa_contract::SlhDsa;
use kaa_examples_sigscheme_slh_dsa_testing::*;
use kaspa_consensus_core::tx::{ScriptPublicKey, Transaction, TransactionOutput};

/// The payment after `earlier`, which `tx` carried out: the change of `earlier` goes to whoever
/// builds the transaction, less the fee, from the account and the controller as `tx` left them. The
/// controller comes back holding `next_key`.
fn after(earlier: &Plan, tx: &Transaction, next_key: Word) -> Plan {
    let (account, controller) = earlier.successors(tx).unwrap();
    let change = Coin::from_output(tx, AT_CHANGE as u32).unwrap();
    Address::try_new(account.id).unwrap().check_coins(std::slice::from_ref(&change)).unwrap();
    let paid = TransactionOutput::new(change.utxo.amount - FEE, ScriptPublicKey::ordinary());
    Plan::new(Spend::new(&account, &controller, SlhDsa { key: next_key }))
        .coins(vec![change])
        .outputs(vec![paid])
}

#[test]
fn the_controller_is_opened_as_one_output_that_holds_its_key() {
    // Shows: an opening funds one output of this script holding the key, and the check of the
    // opening passes for that key and refuses another state. Any 32 bytes are a public key of this
    // parameter set, so the library refuses none.
    let kit = kit();
    let state = SlhDsa { key: public(0x11) };
    let funding = Coin::funding(0x11, 1, RESERVE + FEE);
    let tx = state.genesis(&kit, &funding, InputSigScript::ordinary(), RESERVE, &[]).unwrap();
    let controller = state.verify_genesis(&kit, &tx).unwrap();
    assert_eq!(controller.state, state);
    assert_eq!(controller.coin.utxo.amount, RESERVE);
    assert_eq!(controller.coin.outpoint.index, 0);
    controller.check(&kit).unwrap();
    // The funding coin's own script passes in the opening.
    tx.assert_accepted(std::slice::from_ref(&funding.utxo));

    // Another key is another script.
    let other = SlhDsa { key: public(0x12) };
    assert_ne!(other.script_public_key(&kit).unwrap(), state.script_public_key(&kit).unwrap());
    assert!(other.verify_genesis(&kit, &tx).is_err());
    let claimed = Live { state: other, ..controller.clone() };
    assert!(claimed.check(&kit).is_err());

    // The public key is the key's public seed, then the root of its tree.
    assert_eq!(state.key[..16], [0x11; 16]);
    assert_ne!(state.key[16..], [0x11; 16]);
}

#[test]
fn an_account_pays_by_one_slh_dsa_signature() {
    // Shows: the payment passes in every input and meets the relay fee floor. The controller's
    // witness holds the reference to the account, the signature of 7,856 bytes and the next key.
    // The account comes back naming the controller, and the controller comes back at output 1 with
    // its key and its value.
    let scene = scene(0x16);
    let kit = &scene.kit;
    let plan = scene.payment();
    assert_eq!((plan.sigscheme_index(), plan.first_free()), (AT_CONTROLLER, AT_COIN));
    let signature = plan.sign(kit, &scene.owner).unwrap();
    assert_eq!(signature.len(), SlhDsa::SIGNATURE_LEN);
    let tx = plan.assemble_relayable(kit, &signature).unwrap();
    let entries = plan.entries();
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (3, 4));
    tx.assert_accepted(&entries);

    let state = &scene.controller.state;
    let witness = signature_script(kit, state, &ONLY_SPENT, &signature, state.key);
    assert_eq!(tx.inputs[AT_CONTROLLER].signature_script, witness);
    // The witness is the signature and little else.
    assert!(witness.len() > SlhDsa::SIGNATURE_LEN && witness.len() < SlhDsa::SIGNATURE_LEN + 256);

    let (account, controller) = plan.successors(&tx).unwrap();
    assert_eq!(account.id, scene.account.id);
    controller.check_named_by(kit, &account).unwrap();
    assert_eq!(controller.state, scene.controller.state);
    assert_eq!(controller.coin.utxo.amount, scene.controller.coin.utxo.amount);
    assert_eq!(tx.outputs[AT_PAYEE].value, 6 * KAS);
    assert_eq!(tx.outputs[AT_PAYEE].script_public_key, ScriptPublicKey::ordinary());
}

#[test]
fn the_same_key_signs_one_payment_after_another() {
    // Shows: a key signs any number of spends. The first payment keeps the key and leaves change at
    // the account's address. The second spends that change, from the account and the controller as
    // the first left them, under a signature by the same key, and every input passes. Signing the
    // same payment again gives the same bytes: nothing has to be recorded between two signatures.
    let scene = scene(0x17);
    let kit = &scene.kit;
    let first = scene.payment();
    let signature = first.sign(kit, &scene.owner).unwrap();
    assert_eq!(first.sign(kit, &scene.owner).unwrap(), signature);
    let tx = first.assemble_relayable(kit, &signature).unwrap();
    tx.assert_accepted(&first.entries());

    let second = after(&first, &tx, scene.controller.state.key);
    let again = second.sign(kit, &scene.owner).unwrap();
    assert_ne!(again, signature);
    let tx = second.assemble_relayable(kit, &again).unwrap();
    tx.assert_accepted(&second.entries());
    let (_, controller) = second.successors(&tx).unwrap();
    assert_eq!(controller.state, scene.controller.state);
}

#[test]
fn a_spend_installs_another_key_and_the_old_key_signs_no_more() {
    // Shows: replacing the key is the choice of a spend. A payment that names another key passes,
    // and the controller comes back holding it. That key signs the next payment. The key the
    // controller held before signs exactly the same transaction, and the controller refuses it and
    // nothing else does.
    let scene = scene(0x18);
    let kit = &scene.kit;
    let first = scene.plan(public(0x19), scene.payment().outputs);
    let (tx, _) = scene.signed(&first);
    let second = after(&first, &tx, public(0x19));
    assert_eq!(second.sigscheme.state.key, public(0x19));

    let tx = second.assemble_relayable(kit, &second.sign(kit, &key(0x19)).unwrap()).unwrap();
    let entries = second.entries();
    tx.assert_accepted(&entries);

    let by_the_old_key = second.sign(kit, &scene.owner).unwrap();
    let mut stale = tx.clone();
    put_signature(kit, &mut stale, AT_CONTROLLER, &second.sigscheme, &by_the_old_key, public(0x19));
    stale.assert_refused_by(&entries, &[AT_CONTROLLER]);
    assert!(second.assemble(kit, &by_the_old_key).is_err());
}
