//! Opening a Schnorr sigscheme and an account that names it, and a payment the account makes by one
//! signature.
//!
//! The account names the controller directly: the account is input 0, the controller input 1 and
//! the coin input 2. Every transaction runs in Rusty Kaspa's script engine with covenant rules on.
//! That is local execution, not acceptance by a node. Every key is a public test value.

mod common;

use std::cell::Cell;

use argent_runtime::{InputSigScript, TxContext};
use common::*;
use kaa_core_account::{Account, Address};
use kaa_devkit_argent::{Controller, LiveExt, SigScheme, TxContextExt};
use kaa_devkit_wallet::{AccountExt, AddressExt, Coin, Live, P2sh, TransactionExt, Word};
use kaa_examples_sigscheme_schnorr::Schnorr;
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
fn an_account_is_opened_on_the_controller_and_verified() {
    // Shows: the controller is opened first, the account that names it after, and each opening is
    // checked. The controller does not name the account: any number of accounts can name it.
    let kit = kit();
    let controller = open_controller(&kit, 0x13, public(0x13));
    let state = Account::try_new(controller.id).unwrap();
    let tx = kit
        .account_genesis(
            &Coin::funding(0x13, 3, RESERVE + FEE),
            InputSigScript::ordinary(),
            &state,
            RESERVE,
            &[],
        )
        .unwrap();
    let account = Account::try_new(controller.id).unwrap().verify_genesis(&tx).unwrap();
    controller.check_named_by(&kit, &account).unwrap();
    let second = kit.open_account(0x14, controller.id);
    controller.check_named_by(&kit, &second).unwrap();
    assert_ne!(account.id, second.id);
    // An account that names another controller is not this one's.
    let other = open_controller(&kit, 0x15, public(0x13));
    assert!(other.check_named_by(&kit, &account).is_err());
}

#[test]
fn an_account_pays_by_one_schnorr_signature() {
    // Shows: the payment passes in every input. The controller's witness holds the reference to the
    // account, the 64-byte signature and the next key. The account comes back naming the
    // controller, and the controller comes back at output 1 with its key and its value.
    let scene = scene(0x16);
    let kit = &scene.kit;
    let plan = scene.payment();
    assert_eq!((plan.signer_index(), plan.first_free()), (AT_CONTROLLER, AT_COIN));
    let signature = plan.sign(kit, &scene.owner).unwrap();
    assert_eq!(signature.len(), secp256k1::constants::SCHNORR_SIGNATURE_SIZE);
    let tx = plan.prove(kit, &signature).unwrap();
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
fn a_spend_may_close_the_account_for_good() {
    // Shows: a spend that closes the account has no next account. The account has no successor, so
    // in the builder's order every output after the controller's stands one place earlier, and the
    // account's reserve leaves with the coin at its address, wherever the signature sends them. The
    // controller comes back as ever. The library has no successor of the account to give, and a
    // spend that is given a next controller afterwards closes no longer.
    let scene = scene(0x19);
    let kit = &scene.kit;
    let plan = scene.plan(scene.controller.state.key, vec![pay(RESERVE + DEPOSIT - FEE)]).close();
    assert_eq!(
        (plan.signer_index(), plan.first_free(), plan.first_output(), plan.output_count()),
        (AT_CONTROLLER, AT_COIN, 1, 2)
    );
    let (tx, entries) = scene.signed(&plan);
    tx.assert_accepted(&entries);
    assert_eq!(tx.outputs.len(), 2);
    scene.account.check_closed(&tx, &entries, AT_ACCOUNT).unwrap();
    assert_eq!(
        tx.outputs[plan.output_index(plan.first_output()).unwrap()].value,
        RESERVE + DEPOSIT - FEE
    );
    let controller = plan.signer.successor(&plan.next_state, &tx).unwrap();
    assert_eq!(controller.state, scene.controller.state);
    assert_eq!(plan.next_account().unwrap(), None);
    assert_eq!(
        plan.successors(&tx).unwrap_err().to_string(),
        "the spend closes the account: it has no successor"
    );

    let named = plan.clone().change_controller(scene.controller.id);
    named.check(kit).unwrap();
    assert_eq!(named.next_account().unwrap(), Some(scene.account.state));
}

#[test]
fn signing_is_deterministic_and_the_hash_survives_assembly() {
    // Shows: the same key over the same plan gives the same 64 bytes, and the signing hash of the
    // assembled transaction is the one that was signed: the witnesses, the compute budgets and the
    // storage mass that assembly adds are not in it.
    let scene = scene(0x17);
    let kit = &scene.kit;
    let plan = scene.payment();
    assert_eq!(plan.sign(kit, &scene.owner).unwrap(), plan.sign(kit, &scene.owner).unwrap());
    let m = plan.signing_hash(kit).unwrap();
    assert_eq!(
        m,
        plan.unsigned(kit).unwrap().signing_hash(&plan.entries(), AT_CONTROLLER).unwrap()
    );
    let (tx, entries) = scene.signed(&plan);
    assert!(tx.inputs.iter().all(|input| !input.signature_script.is_empty()));
    assert!(tx.storage_mass() > 0);
    assert_eq!(tx.signing_hash(&entries, AT_CONTROLLER).unwrap(), m);
}

#[test]
fn the_library_signs_and_assembles_only_what_it_can_see_is_right() {
    // Shows: what `Spend::check` refuses before a key signs, and that `Kit::assemble` refuses a
    // signature the script would refuse.
    let scene = scene(0x18);
    let kit = &scene.kit;
    let plan = scene.payment();

    // A controller the account does not name.
    let other = open_controller(kit, 0x19, Schnorr::of_key(&scene.owner).key);
    assert!(plan.clone().signer(other).signing_hash(kit).is_err());
    // A coin that is not at the account's address.
    let stranger = kit.deposit(other_account(&scene).id, 0x1a, DEPOSIT);
    assert!(plan.clone().coins(vec![stranger]).signing_hash(kit).is_err());
    // A controller that is not the output it claims to be.
    let claimed = Live { state: Schnorr { key: public(0x1b) }, ..plan.signer.clone() };
    assert!(plan.clone().signer(claimed).signing_hash(kit).is_err());

    // A signature by another key, or over another plan, is refused when the transaction is
    // assembled: the library runs every input.
    assert!(plan.assemble(kit, &plan.sign(kit, &key(0x1b)).unwrap()).is_err());
    let other_plan = scene.plan(scene.controller.state.key, vec![pay(DEPOSIT - FEE)]);
    assert!(plan.assemble(kit, &other_plan.sign(kit, &scene.owner).unwrap()).is_err());
    plan.assemble(kit, &plan.sign(kit, &scene.owner).unwrap()).unwrap();
}

/// A second account, of another controller.
fn other_account(scene: &Scene) -> Live<Account> {
    let controller = open_controller(&scene.kit, 0x1c, public(0x1c));
    scene.kit.open_account(0x1c, controller.id)
}

#[test]
fn a_spend_signs_beside_no_covenant_it_does_not_spend_and_no_coin_it_does_not_take() {
    // Shows: the signature covers the whole transaction, so the spend signs in no transaction that
    // holds an input of a covenant it does not spend, or a coin at the account's address that it
    // does not take: under the signature, either would move. The key is not asked. An ordinary coin
    // beside the spend is the payer's business, and the key signs for it.
    let scene = scene(0x3a);
    let kit = &scene.kit;
    let spend = scene.payment().spend;
    let asked = Cell::new(0);
    let sign = |m: &Word| {
        asked.set(asked.get() + 1);
        Schnorr::sign(&scene.owner, m)
    };
    // The spend, then `coin`, and all of it paid out to whoever built the transaction.
    let beside = |coin: &Coin, at_address: bool| {
        let context = TxContext::new().spend_with(kit, &spend, sign).unwrap();
        let context = match at_address {
            true => context.coin(scene.account.id, coin).unwrap(),
            false => context.input(coin.outpoint, coin.utxo.clone(), InputSigScript::ordinary(), 0),
        };
        context.output(ScriptPublicKey::ordinary(), None, DEPOSIT + coin.utxo.amount - FEE)
    };

    let context = beside(&Coin::ordinary(0x3b, KAS), false);
    kit.assemble(&context).unwrap().assert_accepted(&context.entries());
    assert_eq!(asked.get(), 1);

    let untaken = kit.deposit(scene.account.id, 0x3c, DEPOSIT);
    assert_eq!(
        kit.assemble(&beside(&untaken, true)).unwrap_err().to_string(),
        "input 3 is a coin at the account's address, and the spend does not take it"
    );
    let stranger = open_controller(kit, 0x3d, public(0x3d));
    assert_eq!(
        kit.assemble(&beside(&stranger.coin, false)).unwrap_err().to_string(),
        "input 3 belongs to a covenant the spend does not spend, and the signature would move it"
    );
    assert_eq!(asked.get(), 1);
}

#[test]
fn a_lock_time_is_signed_and_carried() {
    // Shows: the lock time is part of what the key signs. The assembled transaction carries it, and
    // with another lock time the signature is refused.
    let scene = scene(0x1d);
    let kit = &scene.kit;
    let plan = scene.payment().lock_time(1_000);
    let (tx, entries) = scene.signed(&plan);
    assert_eq!(tx.lock_time, 1_000);
    tx.assert_accepted(&entries);
    let mut changed = tx.clone();
    changed.lock_time = 1_001;
    changed.finalize();
    changed.assert_refused_by(&entries, &[AT_CONTROLLER]);
    assert_ne!(plan.signing_hash(kit).unwrap(), scene.payment().signing_hash(kit).unwrap());
}

#[test]
fn the_smallest_spend_is_the_account_and_its_controller() {
    // Shows: the account and its controller with their two successors, and nothing else, is a spend
    // the scripts accept. It pays no fee, so `Kit::prove` refuses it.
    let scene = scene(0x1e);
    let kit = &scene.kit;
    let plan = scene.plan(scene.controller.state.key, vec![]).coins(vec![]);
    let signature = plan.sign(kit, &scene.owner).unwrap();
    let tx = plan.assemble(kit, &signature).unwrap();
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (2, 2));
    tx.assert_accepted(&plan.entries());
    assert!(plan.prove(kit, &signature).is_err());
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
    let next = plan.account(account).signer(controller).coins(vec![change.clone()]).outputs(vec![
        TransactionOutput::new(change.utxo.amount - FEE, ScriptPublicKey::ordinary()),
    ]);
    let signature = next.sign(kit, &scene.owner).unwrap();
    let tx = next.prove(kit, &signature).unwrap();
    tx.assert_accepted(&next.entries());
    assert_eq!(
        tx.outputs[AT_CONTROLLER].covenant,
        Some(CovenantBinding::new(AT_CONTROLLER as u16, scene.controller.id))
    );
}

#[test]
fn a_wallet_lays_a_spend_in_with_its_key_and_takes_the_change() {
    // Shows: `spend` lays a spend into a context with the key that signs, and the transaction is
    // the one a signing function gives. `change` adds an output at the account's address that holds
    // what the inputs hold beyond the outputs and the fee, and refuses a fee the inputs do not
    // hold.
    let scene = scene(0x3e);
    let kit = &scene.kit;
    let spend = scene.plan(scene.controller.state.key, vec![]).spend;
    let paying = || {
        let context = TxContext::new().spend(kit, &spend, &scene.owner).unwrap();
        context.output(ScriptPublicKey::ordinary(), None, 6 * KAS)
    };

    let context = paying().change(scene.account.id, FEE).unwrap();
    let entries = context.entries();
    let tx = kit.prove(&context).unwrap();
    tx.assert_accepted(&entries);
    assert_eq!(tx.fee(&entries).unwrap(), FEE);
    assert_eq!(tx.outputs[AT_CHANGE].value, DEPOSIT - 6 * KAS - FEE);
    assert_eq!(
        tx.outputs[AT_CHANGE].script_public_key,
        Address::try_new(scene.account.id).unwrap().script_public_key()
    );
    // The payment of the other tests, which lays its change out by hand and signs through a
    // function.
    assert_eq!(tx.id(), scene.signed(&scene.payment()).0.id());

    let short = paying().change(scene.account.id, DEPOSIT - 6 * KAS + 1);
    assert_eq!(short.unwrap_err().to_string(), "the inputs do not hold the outputs and the fee");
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

#[test]
fn the_signing_hash_leaves_out_the_amounts_of_the_other_inputs() {
    // Shows: the engine's signing hash covers the amount of the input it is made for and of no
    // other. A wallet told a wrong amount for the coin computes the same hash, and the owner's
    // signature passes. Every output is signed, so what a wrong amount changes is the fee the owner
    // thinks the transaction pays. The controller's own amount is covered.
    let scene = scene(0x0e);
    let plan = scene.payment();
    let (tx, entries) = scene.signed(&plan);
    let signed = tx.signing_hash(&entries, AT_CONTROLLER).unwrap();
    let mut told = entries.clone();
    told[AT_COIN].amount += KAS;
    assert_eq!(tx.signing_hash(&told, AT_CONTROLLER).unwrap(), signed);
    tx.assert_accepted(&entries);
    let mut own = entries.clone();
    own[AT_CONTROLLER].amount += KAS;
    assert_ne!(tx.signing_hash(&own, AT_CONTROLLER).unwrap(), signed);
}
