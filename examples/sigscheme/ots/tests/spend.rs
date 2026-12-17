//! The life of an account that names a one-time-signature sigscheme directly: open, receive, pay,
//! pay again, start a fresh chain, and move to another controller.

mod common;

use argent_runtime::InputSigScript;
use common::*;
use kaa_core_account::{Address, CallerRef};
use kaa_devkit_argent::Controller;
use kaa_devkit_wallet::{Coin, P2sh, TransactionExt};
use kaa_examples_sigscheme_ots::{Ots, SpendMessage};
use kaa_testing::Measurement;
use kaspa_consensus_core::{
    hashing::covenant_id::covenant_id,
    tx::{CovenantBinding, ScriptPublicKey, ScriptVec, Transaction, TransactionOutput},
};
use kaspa_txscript::opcodes::codes::OpReturn;

#[test]
fn an_account_receives_at_its_address_and_pays_by_one_signature() {
    let kit = kit();
    let chain = Chain::new(0x10, 3);
    let (account, signer) = open_account(&kit, 0x11, chain.head());

    // Anyone pays the account at its address. Nothing of the account moves.
    let coin = kit.deposit(account.id, 0x12, 10 * KAS);

    // The owner pays 3 KAS out and takes the rest back at the same address.
    let plan = spend(
        &account,
        &signer,
        chain.after(0),
        vec![coin],
        vec![pay(3 * KAS), kit.change(account.id, 7 * KAS - FEE)],
    );
    let message = plan.message(&kit).unwrap().bytes().unwrap();
    let signature = chain.key(0).sign(&message);
    // The library's own verifier takes the signature.
    assert!(signature.verify(chain.key(0).public_key(), &message));

    let tx = plan.prove(&kit, &signature).unwrap();
    let units = tx.execute(&plan.entries()).unwrap();
    // The account, the controller it names and one coin. Only the controller checks a signature.
    assert_eq!(units.len(), 3);
    assert_eq!((plan.signer_index(), plan.first_free()), (AT_OTS, FIRST_FREE));
    let measured = Measurement::take(&tx, &plan.entries()).unwrap();
    assert_eq!(measured.fee_sompi, FEE);
    measured.check_relay_fee().unwrap();

    // Both come back: the account unchanged, the controller one key on.
    let (next_account, next_signer) = plan.successors(&tx).unwrap();
    next_account.check().unwrap();
    assert_eq!(next_account.state, account.state);
    assert_eq!(next_signer.state, Ots { guard: chain.after(0) });
    next_signer.check_named_by(&kit, &next_account).unwrap();
    let (account, signer) = (next_account, next_signer);

    // The change is a coin like any other deposit.
    let change_coin = kaa_devkit_wallet::Coin::from_output(&tx, FIRST_FREE as u32 + 1).unwrap();
    let plan =
        spend(&account, &signer, chain.after(1), vec![change_coin], vec![pay(7 * KAS - 2 * FEE)]);
    let tx = plan.prove(&kit, &signature_of(&kit, &plan, &chain, 1)).unwrap();
    let (account, signer) = plan.successors(&tx).unwrap();

    // The chain's last key commits to no predecessor. Its signature installs the head of a fresh
    // chain.
    let fresh = Chain::new(0x40, 2);
    let coin = kit.deposit(account.id, 0x13, 2 * KAS);
    let plan = spend(&account, &signer, fresh.head(), vec![coin], vec![pay(2 * KAS - FEE)]);
    let tx = plan.prove(&kit, &signature_of(&kit, &plan, &chain, 2)).unwrap();
    let (account, signer) = plan.successors(&tx).unwrap();
    assert_eq!(signer.state.guard, fresh.head());

    // And the fresh chain signs from there.
    let coin = kit.deposit(account.id, 0x14, 2 * KAS);
    let plan = spend(&account, &signer, fresh.after(0), vec![coin], vec![pay(2 * KAS - FEE)]);
    plan.prove(&kit, &signature_of(&kit, &plan, &fresh, 0)).unwrap();
}

fn signature_of(
    kit: &kaa_devkit_argent::Kit<'_>,
    plan: &Plan,
    chain: &Chain,
    index: usize,
) -> kaa_examples_sigscheme_ots::Signature {
    signature(kit, plan, chain.key(index))
}

#[test]
fn the_controller_genesis_is_one_output_of_this_script() {
    let kit = kit();
    let chain = Chain::new(0x20, 2);
    let state = Ots { guard: chain.head() };
    let opening = state
        .genesis(
            &kit,
            &Coin::funding(0x21, 1, RESERVE + FEE),
            InputSigScript::ordinary(),
            RESERVE,
            &[],
        )
        .unwrap();
    let signer = state.verify_genesis(&kit, &opening).unwrap();
    assert_eq!(signer.coin.utxo.covenant_id, Some(signer.id));

    // Another guard, or none.
    assert!(Ots { guard: chain.after(0) }.verify_genesis(&kit, &opening).is_err());
    assert!(Ots { guard: [0; 32] }.verify_genesis(&kit, &opening).is_err());
    assert!(
        Ots { guard: [0; 32] }
            .genesis(
                &kit,
                &Coin::funding(0x22, 1, RESERVE + FEE),
                InputSigScript::ordinary(),
                RESERVE,
                &[]
            )
            .is_err()
    );

    // Two outputs under one ID are no controller: a signature for one leaves the other behind with
    // a used key, unless both stand in the same transaction.
    let mut twins = opening.clone();
    twins.outputs.push(twins.outputs[0].clone());
    twins.finalize();
    assert!(state.verify_genesis(&kit, &twins).is_err());

    // The engine itself accepts an opening of two outputs under one ID, and the script fixes no
    // input, so both can stand in one transaction, each with its successor bound to it. It is why
    // the library opens and accepts one output only.
    let fund = Coin::funding(0x23, 7, 2 * RESERVE + FEE);
    let script = state.script_public_key(&kit).unwrap();
    let mut created = vec![
        TransactionOutput::new(RESERVE, script.clone()),
        TransactionOutput::new(RESERVE, script),
    ];
    let id = covenant_id(
        fund.outpoint,
        created.iter().enumerate().map(|(index, output)| (index as u32, output)),
    );
    for output in &mut created {
        output.covenant = Some(CovenantBinding::new(0, id));
    }
    let (opening, entries) = raw(&[Extra::ordinary(fund)], &created);
    opening.assert_accepted(&entries);
    assert!(state.verify_genesis(&kit, &opening).is_err());

    let previous = chain.after(0);
    let next = Ots { guard: previous }.script_public_key(&kit).unwrap();
    let inputs = [0, 1].map(|index| Extra {
        coin: Coin::from_output(&opening, index).unwrap(),
        signature_script: vec![],
    });
    let outputs = [0, 1].map(|index| {
        TransactionOutput::with_covenant(
            RESERVE,
            next.clone(),
            Some(CovenantBinding::new(index, id)),
        )
    });
    let (mut tx, entries) = raw(&inputs, &outputs);
    // The owner's key signs the message for input `at` of `tx` as it stands. Input 0 carries the
    // same ID as the controller.
    let witness = |tx: &Transaction, at: usize| {
        let m = sighash(tx, &entries, at);
        let message = SpendMessage {
            controller_id: id.as_bytes(),
            account_id: id.as_bytes(),
            guard: state.guard,
            previous,
            sighash: m,
        };
        let signature = chain.key(0).sign(&message.bytes().unwrap());
        let caller_ref = CallerRef::new(0, false).unwrap();
        signature_script(
            &kit,
            &state,
            &caller_ref,
            0,
            previous,
            &signature,
            m,
            &Ots::helper_signature(&m),
        )
        .unwrap()
    };
    // One signature does not spend both: the signing hash names the input it is made for, so input
    // 1 has another `m` than input 0.
    let first = witness(&tx, 0);
    for input in &mut tx.inputs {
        input.signature_script = first.clone();
    }
    tx.finalize();
    tx.run(&entries, 0).unwrap();
    tx.assert_rejected(&entries, 1);
    // A second message under the same key spends input 1 as well. The journal never signs one.
    tx.inputs[1].signature_script = witness(&tx, 1);
    tx.finalize();
    tx.assert_accepted(&entries);

    // Each comes back as the one output bound to it, wherever that stands: with the two successors
    // admitted crosswise, and each input signed for that, both pass. With both bound to input 0,
    // and each input signed for that, both refuse: input 0 authorizes two outputs, and input 1
    // none.
    let rebound = |to: [u16; 2]| {
        let mut rebound = tx.clone();
        for (index, output) in rebound.outputs.iter_mut().enumerate() {
            output.covenant = Some(CovenantBinding::new(to[index], id));
        }
        for at in 0..2 {
            rebound.inputs[at].signature_script = witness(&rebound, at);
        }
        rebound.finalize();
        rebound
    };
    rebound([1, 0]).assert_accepted(&entries);
    let doubled = rebound([0, 0]);
    for index in 0..entries.len() {
        doubled.assert_rejected(&entries, index);
    }
}

#[test]
fn the_key_points_the_account_at_another_controller() {
    // An account that names this controller directly belongs to its key chain altogether: the
    // signature covers the account's successor, and nothing else has a say. So the key can hand the
    // account to another controller, and that is how such an account changes its signature scheme
    // or moves behind a controller with a recovery path. The account ID and the address stay.
    let kit = kit();
    let chain = Chain::new(0x60, 2);
    let (account, signer) = open_account(&kit, 0x61, chain.head());
    let other_chain = Chain::new(0x68, 2);
    let other = open_ots(&kit, 0x62, other_chain.head());
    let coin = kit.deposit(account.id, 0x63, 4 * KAS);

    let plan = spend(&account, &signer, chain.after(0), vec![], vec![]).change_controller(other.id);
    // The fee comes out of a coin: neither successor may shrink.
    let plan = plan.coins(vec![coin.clone()]).outputs(vec![kit.change(account.id, 4 * KAS - FEE)]);
    let tx = signed(&kit, &plan, chain.key(0));
    tx.assert_accepted(&plan.entries());
    let (moved, left_behind) = plan.successors(&tx).unwrap();
    assert_eq!(moved.id, account.id);
    assert_eq!(moved.state.controller, other.id);
    other.check_named_by(&kit, &moved).unwrap();
    assert!(left_behind.check_named_by(&kit, &moved).is_err());

    // The old chain has a key left and no account any more. The library refuses to sign with it,
    // and the account's script refuses the transaction if it is built anyway.
    let coin = kaa_devkit_wallet::Coin::from_output(&tx, FIRST_FREE as u32).unwrap();
    let late =
        spend(&moved, &left_behind, chain.head(), vec![coin.clone()], vec![pay(4 * KAS - 2 * FEE)]);
    assert_eq!(
        late.message(&kit).unwrap_err().to_string(),
        "the account does not name this controller"
    );
    let layout = Raw::honest(&kit, &late);
    (layout.owner_signed(&kit, chain.key(1))).assert_rejected(&layout.entries(), AT_ACCOUNT);

    // The new one signs for it.
    let plan =
        spend(&moved, &other, other_chain.after(0), vec![coin], vec![pay(4 * KAS - 2 * FEE)]);
    (signed(&kit, &plan, other_chain.key(0))).assert_accepted(&plan.entries());

    // An account does not name itself, and not zero. The account's script refuses zero, and the
    // library signs neither move.
    for (wrong, why) in [
        (account.id, "an account does not name itself"),
        (Default::default(), "an account names a nonzero controller: no output carries zero"),
    ] {
        let plan =
            spend(&account, &signer, chain.after(0), vec![], vec![]).change_controller(wrong);
        assert_eq!(plan.message(&kit).unwrap_err().to_string(), why);
    }
}

#[test]
fn the_library_pays_no_output_that_nobody_can_spend_and_makes_every_successor_itself() {
    // Shows: the library refuses an output of the caller's that no transaction can spend: a script
    // that starts with OP_RETURN, one that does not parse, and the receive script of account ID
    // zero, which no account has. The scripts take each of them, as an output is the payer's
    // business. It refuses an output of the caller's that continues the lineage of an input of the
    // spend as well: the spend makes the successor of every input that has one, and a second output
    // of a lineage is refused by the scripts that keep theirs one output.
    let kit = kit();
    let chain = Chain::new(0x78, 2);
    let (account, signer) = open_account(&kit, 0x79, chain.head());
    let coin = kit.deposit(account.id, 0x7a, 4 * KAS);
    let paying = |output: TransactionOutput| {
        spend(
            &account,
            &signer,
            chain.after(0),
            vec![coin.clone()],
            vec![pay(3 * KAS - FEE), output],
        )
    };
    let burnt = "an output pays to a script that no transaction can spend";
    for script in [
        ScriptPublicKey::new(0, ScriptVec::from_slice(&[OpReturn, 0x01, 0x2a])),
        ScriptPublicKey::new(0, ScriptVec::from_slice(&[0x4c])),
        Address::default().script_public_key(),
    ] {
        let plan = paying(TransactionOutput::new(KAS, script));
        assert_eq!(plan.message(&kit).unwrap_err().to_string(), burnt);
        let layout = Raw::honest(&kit, &plan);
        (layout.owner_signed(&kit, chain.key(0))).assert_accepted(&layout.entries());
    }
    // The account stands at input 0 and its controller at input 1. Each further output is bound to
    // the input of its lineage, so the engine takes the bindings.
    for (index, id, why) in [
        (
            0,
            account.id,
            "2 outputs continue the account spent at input 0, and a lineage stays one output",
        ),
        (
            1,
            signer.id,
            "an output continues the lineage of an input of the spend, and the spend does not make it",
        ),
    ] {
        let plan = paying(TransactionOutput {
            value: KAS,
            script_public_key: ScriptPublicKey::ordinary(),
            covenant: Some(CovenantBinding::new(index, id)),
        });
        assert_eq!(plan.message(&kit).unwrap_err().to_string(), why);
    }
    // An ordinary payment of the same value is signed.
    paying(pay(KAS)).message(&kit).unwrap();
}

#[test]
fn the_smallest_spend_is_the_account_and_its_controller() {
    // No coin and no payee: the account and its controller, and their two successors. The scripts
    // accept it and the library signs it. It pays no fee, so it is not a transaction to relay:
    // neither successor may shrink, and a real spend takes its fee out of a coin.
    let kit = kit();
    let chain = Chain::new(0x70, 2);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let plan = spend(&account, &signer, chain.after(0), vec![], vec![]);
    let tx = signed(&kit, &plan, chain.key(0));
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (2, 2));
    tx.assert_accepted(&plan.entries());
    assert_eq!(plan.unsigned(&kit).unwrap().fee(&plan.entries()).unwrap(), 0);
    assert!(plan.prove(&kit, &signature_of(&kit, &plan, &chain, 0)).is_err());
}

#[test]
fn the_message_is_the_bytes_the_protocol_document_gives() {
    let kit = kit();
    let chain = Chain::new(0x30, 2);
    let (account, signer) = open_account(&kit, 0x31, chain.head());
    let coin = kit.deposit(account.id, 0x32, 4 * KAS);
    let plan = spend(&account, &signer, chain.after(0), vec![coin], vec![pay(4 * KAS - FEE)]);

    let message = plan.message(&kit).unwrap();
    let bytes: [u8; SpendMessage::LEN] = message.bytes().unwrap();
    assert_eq!(bytes.len(), 160);
    assert_eq!(bytes[..32], signer.id.as_bytes());
    assert_eq!(bytes[32..64], account.id.as_bytes());
    assert_eq!(bytes[64..96], chain.head());
    assert_eq!(bytes[96..128], chain.after(0));
    // The last word is the engine's signing hash of the controller's input, taken before any
    // witness is in the transaction.
    assert_eq!(bytes[128..], sighash(&plan.unsigned(&kit).unwrap(), &plan.entries(), AT_OTS));
    // The hand-built form used by the attack tests is the same bytes.
    assert_eq!(Raw::honest(&kit, &plan).message(), bytes);
    // And so is the transaction it describes.
    let key = chain.key(0);
    let signature = key.sign(&bytes);
    let raw = Raw::honest(&kit, &plan);
    let built = raw.build(&kit, &signature);
    built.assert_accepted(&raw.entries());
}

#[test]
fn the_signing_hash_is_the_same_after_budgets_and_storage_mass_are_committed() {
    // The library takes `m` before any witness, compute budget or storage mass is in the
    // transaction. The engine's signing hash at this transaction version covers none of the three,
    // so the assembled transaction has the same hash, and its own input runs against it.
    let kit = kit();
    let chain = Chain::new(0x38, 2);
    let (account, signer) = open_account(&kit, 0x39, chain.head());
    let coin = kit.deposit(account.id, 0x3a, 4 * KAS);
    let plan = spend(&account, &signer, chain.after(0), vec![coin], vec![pay(4 * KAS - FEE)]);
    let message = plan.message(&kit).unwrap();
    let unsigned = plan.unsigned(&kit).unwrap();
    assert!(unsigned.inputs.iter().all(|input| input.signature_script.is_empty()));
    assert_eq!(unsigned.storage_mass(), 0);
    let assembled = plan.assemble(&kit, &chain.key(0).sign(&message.bytes().unwrap())).unwrap();
    assert!(assembled.inputs.iter().all(|input| !input.signature_script.is_empty()));
    assert!(unsigned.inputs.iter().all(|input| input.compute_commit.compute_budget() == Some(0)));
    assert_ne!(assembled.inputs[AT_OTS].compute_commit.compute_budget(), Some(0));
    assert_ne!(assembled.storage_mass(), 0);
    assert_eq!(sighash(&assembled, &plan.entries(), AT_OTS), message.sighash);
    // The budgets it commits are the ones the inputs need: every input passes under them.
    assembled.execute(&plan.entries()).unwrap();
}

#[test]
fn a_lock_time_is_signed_and_carried() {
    let kit = kit();
    let chain = Chain::new(0x50, 2);
    let (account, signer) = open_account(&kit, 0x51, chain.head());
    let coin = kit.deposit(account.id, 0x52, 4 * KAS);
    let mut plan = spend(&account, &signer, chain.after(0), vec![coin], vec![pay(4 * KAS - FEE)]);
    plan.lock_time = 1_234_567;
    let without = spend(
        &plan.account,
        &plan.signer,
        plan.next_state.guard,
        plan.coins.clone(),
        plan.outputs.clone(),
    );
    assert_ne!(plan.message(&kit).unwrap(), without.message(&kit).unwrap());

    // The engine's signing hash covers the lock time. The engine here does not enforce the lock
    // itself.
    let tx = signed(&kit, &plan, chain.key(0));
    assert_eq!(tx.lock_time, 1_234_567);
    tx.assert_accepted(&plan.entries());
}
