//! Opening a Schnorr sigscheme and an account that names it, and a payment the account makes by one
//! signature.
//!
//! The account names the controller directly: the account is input 0, the controller input 1 and
//! the coin input 2. Every transaction runs in Rusty Kaspa's script engine with covenant rules on.
//! That is local execution, not acceptance by a node. Every key is a public test value.

use argent_runtime::InputSigScript;
use kaa_core_account::{Account, Address};
use kaa_devkit_argent::{Controller, LiveExt};
use kaa_devkit_wallet::{AccountExt, AddressExt, Coin, Live};
use kaa_examples_sigscheme_schnorr_contract::Schnorr;
use kaa_examples_sigscheme_schnorr_testing::*;
use kaspa_consensus_core::{
    hashing::sighash::SigHashReusedValuesUnsync,
    tx::{CovenantBinding, PopulatedTransaction, ScriptPublicKey, TransactionOutput},
};
use kaspa_txscript::{parse_script, pay_to_script_hash_script};

#[test]
fn the_controller_is_opened_as_one_output_that_holds_its_key() {
    // Shows: an opening funds one output of this script holding the key, and the check of the
    // opening passes for that key and refuses any other state, a second bound output and an output
    // of another script.
    let kit = kit();
    let state = Schnorr { key: public(0x11) };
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
    let other = Schnorr { key: public(0x12) };
    assert_ne!(other.script_public_key(&kit).unwrap(), state.script_public_key(&kit).unwrap());
    assert!(other.verify_genesis(&kit, &tx).is_err());
    assert!(controller.check(&kit).is_ok());
    let claimed = Live { state: other, ..controller.clone() };
    assert!(claimed.check(&kit).is_err());

    // A second bound output in the same opening is refused.
    let mut doubled = tx.clone();
    let first = doubled.outputs[0].clone();
    doubled.outputs.push(TransactionOutput::with_covenant(
        first.value,
        first.script_public_key,
        first.covenant,
    ));
    doubled.finalize();
    assert!(state.verify_genesis(&kit, &doubled).is_err());

    // The account's opening is no opening of a controller.
    let account = kit.account_genesis(
        &funding,
        InputSigScript::ordinary(),
        &Account::try_new(controller.id).unwrap(),
        RESERVE,
        &[],
    );
    assert!(state.verify_genesis(&kit, &account.unwrap()).is_err());
}

#[test]
fn an_account_pays_by_one_schnorr_signature() {
    // Shows: the payment passes in every input. The controller's witness holds the reference to the
    // account, the 64-byte signature and the next key. The account comes back naming the
    // controller, and the controller comes back at output 1 with its key and its value.
    let scene = scene(0x16);
    let kit = &scene.kit;
    let plan = scene.payment();
    assert_eq!((plan.sigscheme_index(), plan.first_free()), (AT_CONTROLLER, AT_COIN));
    let signature = plan.sign(kit, &scene.owner).unwrap();
    assert_eq!(signature.len(), secp256k1::constants::SCHNORR_SIGNATURE_SIZE);
    let tx = plan.assemble_relayable(kit, &signature).unwrap();
    let entries = plan.entries();
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (3, 4));
    tx.assert_accepted(&entries);

    let state = &scene.controller.state;
    let witness = signature_script(kit, state, &ONLY_SPENT, &signature, state.key);
    assert_eq!(tx.inputs[AT_CONTROLLER].signature_script, witness);

    let (account, controller) = plan.successors(&tx).unwrap();
    assert_eq!(account.id, scene.account.id);
    controller.check_named_by(kit, &account).unwrap();
    assert_eq!(controller.state, scene.controller.state);
    assert_eq!(controller.coin.utxo.amount, scene.controller.coin.utxo.amount);
    assert_eq!(tx.outputs[AT_PAYEE].value, 6 * KAS);
    assert_eq!(tx.outputs[AT_PAYEE].script_public_key, ScriptPublicKey::ordinary());
}

#[test]
fn a_payment_may_keep_part_of_the_coin_at_the_address() {
    // Shows: change goes back to the account's address as a new coin, and the next payment spends
    // it under the same key.
    let scene = scene(0x1f);
    let kit = &scene.kit;
    let plan = scene.payment();
    let (tx, _) = scene.signed(&plan);
    let (account, controller) = plan.successors(&tx).unwrap();
    let change = kaa_devkit_wallet::Coin::from_output(&tx, AT_CHANGE as u32).unwrap();
    Address::try_new(account.id).unwrap().check_coins(std::slice::from_ref(&change)).unwrap();
    let next =
        plan.account(account).sigscheme(controller).coins(vec![change.clone()]).outputs(vec![
            TransactionOutput::new(change.utxo.amount - FEE, ScriptPublicKey::ordinary()),
        ]);
    let signature = next.sign(kit, &scene.owner).unwrap();
    let tx = next.assemble_relayable(kit, &signature).unwrap();
    tx.assert_accepted(&next.entries());
    assert_eq!(
        tx.outputs[AT_CONTROLLER].covenant,
        Some(CovenantBinding::new(AT_CONTROLLER as u16, scene.controller.id))
    );
}

#[test]
fn the_witness_holds_the_caller_reference_the_signature_the_next_key_and_the_script() {
    // Shows: the controller's witness is five pushes and nothing else: the 2-byte reference to its
    // caller, the 64-byte signature, the 32-byte next key, the 4-byte tag by which the compiled
    // script finds its entry, and the 138-byte script with the key it holds, whose P2SH is the
    // controller's output script. 246 bytes in all. It holds no hash type byte and no ID.
    let scene = scene(0x10);
    let plan = scene.plan(public(0x0f), scene.payment().outputs);
    let signature = plan.sign(&scene.kit, &scene.owner).unwrap();
    let (tx, _) = (plan.assemble(&scene.kit, &signature).unwrap(), plan.entries());
    let witness = &tx.inputs[AT_CONTROLLER].signature_script;
    let pushes: Vec<Vec<u8>> =
        parse_script::<PopulatedTransaction<'_>, SigHashReusedValuesUnsync>(witness)
            .map(|opcode| {
                let opcode = opcode.unwrap();
                assert!(opcode.is_push_opcode());
                opcode.get_data().to_vec()
            })
            .collect();
    let lengths: Vec<usize> = pushes.iter().map(Vec::len).collect();
    assert_eq!(lengths, [2, 64, 32, 4, 138]);
    assert_eq!(pushes[0], ONLY_SPENT.number());
    assert_eq!(pushes[1], signature);
    assert_eq!(pushes[2], public(0x0f));
    assert_eq!(pay_to_script_hash_script(&pushes[4]), scene.controller.coin.utxo.script_public_key);
    assert_eq!(
        pushes[4].windows(32).filter(|window| *window == scene.controller.state.key).count(),
        1
    );
    assert_eq!(witness.len(), 246);
}
