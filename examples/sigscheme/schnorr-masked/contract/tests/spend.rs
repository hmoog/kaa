//! Opening a controller, paying from an account that names it, and what a spend reveals and
//! installs.
//!
//! The account names the controller directly: the account is input 0, the controller input 1 and
//! the coins follow, the layout the library builds without a path. Every key is a public test
//! value, and every input runs in Rusty Kaspa's script engine. Nothing is submitted anywhere.

use std::{path::Path, sync::OnceLock};

use argent_runtime::{Artifact, ArtifactValue, InputSigScript, state};
use kaa_core_account::{Account, AccountOperation::Keep, Address};
use kaa_devkit_argent::{ArtifactExt, Controller, Error as DevkitError, Kit, LiveExt};
use kaa_devkit_wallet::{AddressExt, Coin, Error as WalletError, Live, P2sh, TransactionExt, Word};
use kaa_examples_sigscheme_schnorr_masked_contract::{Error, SchnorrMasked};
use kaa_examples_sigscheme_schnorr_masked_testing::*;
use kaa_testing::Measurement;
use kaspa_consensus_core::{
    hashing::{covenant_id::covenant_id, sighash::SigHashReusedValuesUnsync},
    tx::{CovenantBinding, PopulatedTransaction, ScriptPublicKey, Transaction, TransactionOutput},
};
use kaspa_txscript::{parse_script, pay_to_script_hash_script};

#[test]
fn the_controller_genesis_is_one_output_of_this_script() {
    // Shows: an opening is verified against the script with the state it claims, and only as one
    // output of a lineage of its own.
    let kit = kit();
    let key = Key(0x11);
    let state = key.state();
    let tx = controller_opening(&kit, 0x20, &state);
    let controller = state.verify_genesis(&kit, &tx).unwrap();
    assert_eq!(controller.coin.utxo.covenant_id, Some(controller.id));
    assert_eq!(controller.coin.utxo.amount, RESERVE);
    controller.check(&kit).unwrap();

    // The same opening is not one of another state.
    assert!(Key(0x12).state().verify_genesis(&kit, &tx).is_err());

    // An opening with a second output of the same script is refused.
    let mut doubled = tx.clone();
    doubled.outputs.push(doubled.outputs[0].clone());
    doubled.finalize();
    assert!(state.verify_genesis(&kit, &doubled).is_err());

    // The state holds the library's commitment of the x-only key.
    assert_eq!(SchnorrMasked::of_key(&key.keypair()), state);
}

/// The fixture that runs `key_commitment` of `commitment.ag`: `tests/contracts/key_commitment.ag`.
fn key_commitment_fixture() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let source =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/contracts/key_commitment.ag");
        argent::build_file(source, directory.path().join("fixture")).unwrap()
    })
}

/// Whether `key_commitment` of `commitment.ag` gives `expected` for `key`: the fixture is opened
/// and spent through its one entry.
fn key_commitment_is(kit: &Kit<'_>, key: &Word, expected: &Word) -> bool {
    const ACTOR: &str = "kaa_commitment_fixture::Commitment";
    let unused = || state! { unused: [0u8; 32] };
    let tx = kit
        .genesis(
            &Coin::funding(0x6e, 5, RESERVE + FEE),
            InputSigScript::ordinary(),
            kit.script_public_key_for_actor(ACTOR, unused()).unwrap(),
            RESERVE,
            &[],
        )
        .unwrap();
    let (id, coin) = tx
        .verify_singleton_genesis(&kit.script_public_key_for_actor(ACTOR, unused()).unwrap())
        .unwrap();
    let args = [ArtifactValue::Bytes(key.to_vec()), ArtifactValue::Bytes(expected.to_vec())];
    let signature_script = key_commitment_fixture()
        .entry_signature_script("Commitment", unused(), "commitment_is", &args)
        .unwrap();
    let successor = coin.back(coin.utxo.script_public_key.clone(), id, 0);
    let (tx, entries) = raw(&[Input { coin, signature_script }], &[successor]);
    tx.run(&entries, 0).is_ok()
}

#[test]
fn the_script_and_key_commitment_make_the_commitment_the_library_makes() {
    // Shows: the script's own expression for the commitment, and `key_commitment` of commitment.ag,
    // which other crates import, give the bytes of the library's `commitment`. Each controller here
    // holds the library's commitment of its key, and the script's first rule compares its own
    // commitment of the revealed key with it. Each payment passes in the script engine. A key that
    // is not the one the commitment was made of is refused
    // (`a_key_that_does_not_match_the_commitment_is_refused`). A fixture runs `key_commitment` on
    // the same keys against the same bytes, and refuses any other bytes.
    let kit = Kit::new(&[scripts(), key_commitment_fixture()]).unwrap();
    for (tag, key) in [(0x70, Key(0x11)), (0x74, Key(0x2b)), (0x78, Key(0x5c)), (0x7c, Key(0xfe))] {
        let sigscheme = open_controller(&kit, tag, key);
        assert_eq!(sigscheme.state.commitment, SchnorrMasked::commitment(&key.public()));
        let account = kit.open_account(tag + 1, sigscheme.id);
        let coin = kit.deposit(account.id, tag + 2, 10 * KAS);
        let plan = plan(&account, &sigscheme, Key(0x12), vec![coin], vec![pay(10 * KAS - FEE)]);
        let tx = signed(&kit, &plan, key);
        tx.execute(&plan.entries()).unwrap();

        assert!(key_commitment_is(&kit, &key.public(), &SchnorrMasked::commitment(&key.public())));
        let mut other = SchnorrMasked::commitment(&key.public());
        other[31] ^= 1;
        assert!(!key_commitment_is(&kit, &key.public(), &other));
    }
}

#[test]
fn an_account_receives_at_its_address_and_pays_by_one_signature() {
    // Shows: the layout of the library today. The account at input 0, the controller at input 1 and
    // the coin at input 2. The outputs are the two successors, the payee and the change. Every
    // input passes under the budget the library commits, and the fee reaches the relay floor.
    let scene = scene();
    let plan = scene.payment();
    let m = plan.signing_hash(&scene.kit).unwrap();
    let tx = plan.assemble_relayable(&scene.kit, &scene.key.signed(&m)).unwrap();
    let entries = plan.entries();
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (3, 4));
    tx.execute(&entries).unwrap();
    Measurement::take(&tx, &entries).unwrap().check_relay_fee().unwrap();
    assert_eq!(tx.signing_hash(&entries, AT_CONTROLLER).unwrap(), m);

    let (account, sigscheme) = plan.successors(&tx).unwrap();
    assert_eq!(account.id, scene.account.id);
    assert_eq!(account.state, scene.account.state);
    assert_eq!(sigscheme.id, scene.sigscheme.id);
    assert_eq!(sigscheme.state, scene.next.state());
    assert_eq!(sigscheme.coin.utxo.amount, scene.sigscheme.coin.utxo.amount);
    sigscheme.check_named_by(&scene.kit, &account).unwrap();
    assert_eq!(tx.outputs[FIRST_FREE].value, 6 * KAS);
    assert_eq!(
        tx.outputs[FIRST_FREE + 1].script_public_key,
        Address::try_new(scene.account.id).unwrap().script_public_key()
    );
}

#[test]
fn the_opening_holds_the_commitment_and_not_the_key() {
    // Shows: while the controller sits unspent, the chain holds the hash of the script with the
    // commitment in it. The key is in no byte of the controller's opening, of the opening of the
    // account that names it, or of a deposit to the account.
    let scene = scene();
    let key = scene.key.public();
    let tx = controller_opening(&scene.kit, 0x20, &scene.key.state());
    assert_eq!(
        tx.outputs[0].script_public_key,
        scene.key.state().script_public_key(&scene.kit).unwrap()
    );
    let account = scene
        .kit
        .account_genesis(
            &Coin::funding(0x21, 3, RESERVE + FEE),
            InputSigScript::ordinary(),
            &scene.account.state,
            RESERVE,
            &[],
        )
        .unwrap();
    let (deposit, _) = scene.kit.deposit_tx(scene.account.id, 0x70, KAS);
    for tx in [&tx, &account, &deposit] {
        for output in &tx.outputs {
            assert!(!contains(output.script_public_key.script(), &key));
        }
        for input in &tx.inputs {
            assert!(!contains(&input.signature_script, &key));
        }
        assert!(!contains(&tx.payload, &key));
    }
}

#[test]
fn the_installing_witness_carries_the_commitment_and_the_spending_witness_the_key() {
    // Shows: a spend reveals the key it uses and only the commitment of the key it installs. The
    // next spend reveals that key.
    let scene = scene();
    let (first, second, third) = (scene.key, scene.next, Key(0x13));
    let plan = scene.payment();
    let tx = signed(&scene.kit, &plan, first);
    let witness = &tx.inputs[AT_CONTROLLER].signature_script;
    assert!(contains(witness, &first.public()));
    assert!(contains(witness, &second.commitment()));
    assert!(!contains(witness, &second.public()));
    // Nothing else in the transaction holds the key it installs.
    for input in &tx.inputs {
        assert!(!contains(&input.signature_script, &second.public()));
    }
    for output in &tx.outputs {
        assert!(!contains(output.script_public_key.script(), &second.public()));
        assert!(!contains(output.script_public_key.script(), &first.public()));
    }

    // The next spend reveals the second key and installs the third's commitment.
    let (account, sigscheme) = plan.successors(&tx).unwrap();
    let change = coin_of(&tx, FIRST_FREE + 1);
    let next_plan = plan_after(&scene, &account, &sigscheme, third, change);
    let tx = signed(&scene.kit, &next_plan, second);
    let witness = &tx.inputs[AT_CONTROLLER].signature_script;
    assert!(contains(witness, &second.public()));
    assert!(contains(witness, &third.commitment()));
    assert!(!contains(witness, &third.public()));
    assert!(!contains(witness, &first.public()));
}

/// TransactionOutput `index` of `tx` as a coin.
fn coin_of(tx: &Transaction, index: usize) -> Coin {
    Coin::from_output(tx, index as u32).unwrap()
}

/// A payment of 1 KAS from `coin`, by the account and controller as they stand, installing the
/// commitment of `next`.
fn plan_after(
    scene: &Scene,
    account: &Live<Account>,
    sigscheme: &Live<SchnorrMasked>,
    next: Key,
    coin: Coin,
) -> Plan {
    let rest = coin.utxo.amount - KAS - FEE;
    plan(account, sigscheme, next, vec![coin], vec![pay(KAS), scene.kit.change(account.id, rest)])
}

#[test]
fn the_witness_holds_the_caller_reference_the_key_the_signature_the_next_commitment_and_the_script()
{
    // Shows: the controller's witness is six pushes: the reference to its caller, the key, the
    // signature, the next commitment, the four-byte dispatch tag and the script with its state. The
    // script hashes to the controller's output script, and it holds the commitment, not the key.
    // The witness the library assembles through the Argent runtime is byte for byte the one the kit
    // builds directly.
    let scene = scene();
    let plan = scene.payment();
    let tx = signed(&scene.kit, &plan, scene.key);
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
    let script_bytes = SchnorrMasked::script_len(scripts()).unwrap();
    assert_eq!(lengths, [2, 32, 64, 32, 4, script_bytes]);
    let m = tx.signing_hash(&plan.entries(), AT_CONTROLLER).unwrap();
    assert_eq!(pushes[0], ONLY_SPENT.number());
    assert_eq!(pushes[1], scene.key.public());
    assert_eq!(pushes[2], scene.key.sign(&m));
    assert_eq!(pushes[3], scene.next.commitment());
    assert!(contains(&pushes[5], &scene.key.commitment()));
    assert!(!contains(&pushes[5], &scene.key.public()));
    assert_eq!(pay_to_script_hash_script(&pushes[5]), scene.sigscheme.coin.utxo.script_public_key);
    // Each push costs one byte more than it holds, the script two: one for the opcode that pushes
    // more than 75 bytes and one for its length.
    assert_eq!(witness.len(), 3 + 33 + 65 + 33 + 5 + 2 + script_bytes);
    // The kit builds the same bytes directly.
    let direct = controller_witness(
        &scene.kit,
        &scene.sigscheme.state,
        &ONLY_SPENT,
        &scene.key.signed(&m),
        &scene.next.state(),
    );
    assert_eq!(*witness, direct.unwrap());
}

#[test]
fn the_controller_is_spent_again_with_the_next_key_and_not_with_a_key_it_no_longer_holds() {
    // Shows: after a spend the controller holds the commitment the signature installed. The key
    // that spent it before opens it no more, whatever it signs. The next key does.
    let scene = scene();
    let plan = scene.payment();
    let tx = signed(&scene.kit, &plan, scene.key);
    let (account, sigscheme) = plan.successors(&tx).unwrap();
    let coin = coin_of(&tx, FIRST_FREE + 1);
    let next_plan = plan_after(&scene, &account, &sigscheme, Key(0x13), coin);

    // The old key signs the next transaction exactly, and the controller refuses: the key does not
    // open the commitment it holds.
    let m = next_plan.signing_hash(&scene.kit).unwrap();
    assert!(next_plan.assemble(&scene.kit, &scene.key.signed(&m)).is_err());
    let mut layout = Layout {
        inputs: vec![
            Input::account(&account, Keep),
            Input::unsigned(sigscheme.coin.clone()),
            Input::address(account.id, next_plan.coins[0].clone()),
        ],
        outputs: next_plan.unsigned(&scene.kit).unwrap().outputs,
    };
    let (mut old, entries) = layout.build();
    sign_controller(
        &scene.kit,
        &mut old,
        &entries,
        AT_CONTROLLER,
        &sigscheme.state,
        scene.key,
        &Key(0x13).state(),
    );
    old.assert_refused_by(&entries, &[AT_CONTROLLER]);
    // The same with the old key's commitment installed again.
    layout.outputs[AT_CONTROLLER] = sigscheme.back(&scene.kit, &scene.key.state(), AT_CONTROLLER);
    let (mut old, entries) = layout.build();
    sign_controller(
        &scene.kit,
        &mut old,
        &entries,
        AT_CONTROLLER,
        &sigscheme.state,
        scene.key,
        &scene.key.state(),
    );
    old.assert_refused_by(&entries, &[AT_CONTROLLER]);

    // The next key spends it.
    let tx = signed(&scene.kit, &next_plan, scene.next);
    tx.assert_accepted(&next_plan.entries());
    let (_, sigscheme) = next_plan.successors(&tx).unwrap();
    assert_eq!(sigscheme.state, Key(0x13).state());
}

#[test]
fn the_next_commitment_is_fixed_by_the_signature() {
    // Shows: whoever holds the signed transaction cannot change the commitment the controller holds
    // next. The witness names it, and the successor's script holds it. With only the witness
    // changed, the successor does not hold what the witness says and the controller refuses. With
    // the successor changed to match, the signature no longer covers the transaction and the
    // controller refuses.
    let scene = scene();
    let plan = scene.payment();
    let tx = signed(&scene.kit, &plan, scene.key);
    let entries = plan.entries();
    let m = tx.signing_hash(&entries, AT_CONTROLLER).unwrap();
    let signature = scene.key.sign(&m);
    let theirs = Key(0x66);

    let mut witness_only = tx.clone();
    put_controller_witness(
        &scene.kit,
        &mut witness_only,
        AT_CONTROLLER,
        &scene.sigscheme.state,
        &scene.key.public(),
        &signature,
        &theirs.state(),
    );
    witness_only.assert_refused_by(&entries, &[AT_CONTROLLER]);

    let mut both = witness_only.clone();
    both.outputs[AT_CONTROLLER] = scene.sigscheme.back(&scene.kit, &theirs.state(), AT_CONTROLLER);
    both.finalize();
    both.assert_refused_by(&entries, &[AT_CONTROLLER]);

    // The owner's transaction as it was passes.
    tx.assert_accepted(&entries);
}

#[test]
fn a_key_that_does_not_match_the_commitment_is_refused() {
    // Shows: a key that is not the one the commitment was made of does not open the controller,
    // even with a good signature of its own over exactly this transaction.
    let scene = scene();
    let stranger = Key(0x66);
    let (mut tx, entries) = payment_layout(&scene, &scene.next.state()).build();
    sign_controller(
        &scene.kit,
        &mut tx,
        &entries,
        AT_CONTROLLER,
        &scene.sigscheme.state,
        stranger,
        &scene.next.state(),
    );
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    // The library refuses to assemble it, as it runs what it builds.
    let plan = scene.payment();
    let m = plan.signing_hash(&scene.kit).unwrap();
    assert!(plan.assemble(&scene.kit, &stranger.signed(&m)).is_err());
}

#[test]
fn the_same_commitment_again_is_refused() {
    // Shows: a spend that leaves the commitment it opened in place is refused, also when the key
    // signs exactly that transaction. The library refuses to sign it and says why.
    let scene = scene();
    let (mut tx, entries) = payment_layout(&scene, &scene.key.state()).build();
    sign_controller(
        &scene.kit,
        &mut tx,
        &entries,
        AT_CONTROLLER,
        &scene.sigscheme.state,
        scene.key,
        &scene.key.state(),
    );
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    let mut plan = scene.payment();
    plan.next_state.commitment = scene.key.commitment();
    let refusal = plan.signing_hash(&scene.kit).unwrap_err();
    assert_eq!(refusal.controller_ref(), Some(&Error::SameCommitment));
}

#[test]
fn the_controllers_value_is_its_keys_to_decide() {
    // Shows: the script has no rule on its own value. The key signs exactly a payment whose
    // successor holds 1 KAS less and whose payee gets 1 KAS more, and every input passes: what the
    // controller holds is the key's to decide, as what the account holds is.
    let scene = scene();
    let mut layout = payment_layout(&scene, &scene.next.state());
    layout.outputs[AT_CONTROLLER].value -= KAS;
    layout.outputs[FIRST_FREE].value += KAS;
    let (mut tx, entries) = layout.build();
    sign_controller(
        &scene.kit,
        &mut tx,
        &entries,
        AT_CONTROLLER,
        &scene.sigscheme.state,
        scene.key,
        &scene.next.state(),
    );
    tx.assert_accepted(&entries);
}

#[test]
fn the_script_holds_no_history_so_a_wallet_can_reinstall_a_key_revealed_earlier() {
    // Shows: the script compares the next commitment with the current one and with nothing else.
    // Key 1 spends and installs key 2. Key 2 spends and installs key 1 again, whose public key
    // stands in the witness of the first spend. Every input passes, and key 1 then opens the
    // controller once more. Never installing a key that has signed is the wallet's job.
    let scene = scene();
    let (one, two) = (scene.key, scene.next);
    let plan = scene.payment();
    let first = signed(&scene.kit, &plan, one);
    assert!(contains(&first.inputs[AT_CONTROLLER].signature_script, &one.public()));
    let (account, sigscheme) = plan.successors(&first).unwrap();

    let back_to_one =
        plan_after(&scene, &account, &sigscheme, one, coin_of(&first, FIRST_FREE + 1));
    let second = signed(&scene.kit, &back_to_one, two);
    second.assert_accepted(&back_to_one.entries());
    let (account, sigscheme) = back_to_one.successors(&second).unwrap();
    assert_eq!(sigscheme.state, one.state());

    // The key revealed in the first spend opens the controller again.
    let again =
        plan_after(&scene, &account, &sigscheme, Key(0x13), coin_of(&second, FIRST_FREE + 1));
    let third = signed(&scene.kit, &again, one);
    third.assert_accepted(&again.entries());
}

#[test]
fn a_covenant_the_caller_starts_carries_the_id_for_the_place_it_stands() {
    // Shows: a caller may start a covenant of its own in a spend: an output bound to the coin's
    // input under the ID the engine derives from that coin's outpoint and the output, where it
    // stands. The ID depends on that place. Moved by the order of the outputs, the output carries
    // an ID made for another place, and the library refuses the spend before anything is signed.
    // With the ID made for the place the order gives it, the spend is signed and every input
    // passes.
    let scene = scene();
    let kit = &scene.kit;
    let started = |at: u32| {
        let script = ScriptPublicKey::other();
        let id = covenant_id(
            scene.coin.outpoint,
            std::iter::once((at, &TransactionOutput::new(KAS, script.clone()))),
        );
        TransactionOutput {
            value: KAS,
            script_public_key: script,
            covenant: Some(CovenantBinding::new(FIRST_FREE as u16, id)),
        }
    };
    let with = |output: TransactionOutput| {
        let outputs = vec![pay(5 * KAS), kit.change(scene.account.id, 4 * KAS - FEE), output];
        plan(&scene.account, &scene.sigscheme, scene.next, vec![scene.coin.clone()], outputs)
    };
    // In the builder's order the new output stands at output 4.
    let laid = with(started(4));
    let tx = signed(kit, &laid, scene.key);
    tx.assert_accepted(&laid.entries());

    // The same output first.
    let first = vec![4, 0, 1, 2, 3];
    let moved = with(started(4)).output_order(first.clone());
    assert_refused!(moved.signing_hash(kit), DevkitError::Wallet(WalletError::Engine(_)));
    let placed = with(started(0)).output_order(first);
    let tx = signed(kit, &placed, scene.key);
    tx.assert_accepted(&placed.entries());
}

#[test]
fn the_library_checks_what_it_is_handed() {
    // Shows: the library refuses a plan whose account does not name the controller, whose
    // controller is not the live output it claims, or whose coin belongs to another account, and a
    // commitment of zero, to install or to open a controller with. The current commitment again is
    // refused by the script and the library (`the_same_commitment_again_is_refused`). An older one
    // is the wallet's to avoid: the library holds no history. The signature covers the order of the
    // outputs.
    let scene = scene();
    let other = open_controller(&scene.kit, 0x62, Key(0x11));
    let mut plan = scene.payment();
    plan.sigscheme = other;
    assert_refused!(
        plan.signing_hash(&scene.kit),
        DevkitError::NotNamed(id) if id == plan.sigscheme.id
    );

    let mut plan = scene.payment();
    plan.sigscheme.state = Key(0x13).state();
    assert!(plan.signing_hash(&scene.kit).is_err());

    let stranger = scene.kit.open_account(0x63, scene.sigscheme.id);
    let mut plan = scene.payment();
    plan.coins = vec![scene.kit.deposit(stranger.id, 0x64, 10 * KAS)];
    assert!(plan.signing_hash(&scene.kit).is_err());

    let zero = SchnorrMasked { commitment: [0; 32] };
    let mut plan = scene.payment();
    plan.next_state = zero;
    assert_refused!(
        plan.signing_hash(&scene.kit),
        DevkitError::NextState(refusal) if refusal.controller_ref() == Some(&Error::ZeroCommitment)
    );
    let opening = zero.genesis(
        &scene.kit,
        &Coin::funding(0x65, 1, RESERVE + FEE),
        InputSigScript::ordinary(),
        RESERVE,
        &[],
    );
    assert_eq!(opening.unwrap_err().controller_ref(), Some(&Error::ZeroCommitment));

    // An older commitment is no error to the library.
    let mut plan = scene.payment();
    plan.next_state.commitment = SchnorrMasked::commitment(&Key(0x10).public());
    plan.signing_hash(&scene.kit).unwrap();

    // The outputs may stand in any order, and each order is another transaction to sign. The order
    // the spend is appended in, spelled out, is that same transaction.
    let ordered = |order: Vec<usize>| scene.payment().output_order(order).signing_hash(&scene.kit);
    assert_eq!(
        ordered(vec![0, 1, 2, 3]).unwrap(),
        scene.payment().signing_hash(&scene.kit).unwrap()
    );
    assert_ne!(
        ordered(vec![3, 2, 1, 0]).unwrap(),
        scene.payment().signing_hash(&scene.kit).unwrap()
    );
}
