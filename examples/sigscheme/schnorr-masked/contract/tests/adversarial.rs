//! Somebody holds one validly signed payment and tries to bend it, or to use its signature
//! elsewhere.
//!
//! Each test starts from a transaction the owner's key really signed, assembled by the library, and
//! changes one thing. The masked Schnorr sigscheme must refuse, and each test says which inputs
//! refuse. The key is revealed in the witness of the signed payment, so whoever holds that payment
//! also holds the key and may put it in any witness. What it cannot make is a signature.
//!
//! The account names the controller directly: the account is input 0, the controller input 1 and
//! the coin input 2. Every key is a public test value. Every input runs in Rusty Kaspa's script
//! engine. Nothing is submitted anywhere.

use kaa_core_account::{
    Account,
    AccountOperation::{ChangeController, Keep},
    Address,
};
use kaa_devkit_wallet::{AccountExt, AddressExt, Coin, TransactionExt, Word};
use kaa_examples_sigscheme_schnorr_masked_testing::*;
use kaspa_consensus_core::{
    hashing::{
        sighash::{SigHashReusedValuesUnsync, calc_schnorr_signature_hash},
        sighash_type::{
            SIG_HASH_ALL, SIG_HASH_ANY_ONE_CAN_PAY, SIG_HASH_NONE, SIG_HASH_SINGLE, SigHashType,
        },
    },
    tx::{
        PopulatedTransaction, ScriptPublicKey, Transaction, TransactionInput, TransactionOutput,
        UtxoEntry,
    },
};
use kaspa_txscript_errors::TxScriptError;

/// The scene, its payment signed by the owner's key, and the spent entries.
struct Paid {
    scene: Scene,
    tx: Transaction,
    entries: Vec<UtxoEntry>,
}

fn paid() -> Paid {
    let scene = scene();
    let plan = scene.payment();
    let tx = signed(&scene.kit, &plan, scene.key);
    let entries = plan.entries();
    tx.assert_accepted(&entries);
    Paid { scene, tx, entries }
}

impl Paid {
    /// The owner's signature in the signed payment.
    fn signature(&self) -> [u8; 64] {
        self.scene.key.sign(&self.tx.signing_hash(&self.entries, AT_CONTROLLER).unwrap())
    }

    /// The signed payment with `change` applied, the owner's witness kept.
    fn bent(&self, change: impl FnOnce(&mut Transaction)) -> Transaction {
        let mut tx = self.tx.clone();
        change(&mut tx);
        tx.finalize();
        tx
    }

    /// `tx` with the controller's witness holding the owner's key, the signature `signature` and
    /// the commitment the payment installs.
    fn with_signature(&self, tx: &Transaction, signature: &[u8]) -> Transaction {
        let scene = &self.scene;
        let mut tx = tx.clone();
        tx.inputs[AT_CONTROLLER].signature_script = witness_with_signature(
            &scene.kit,
            &scene.sigscheme.state,
            &scene.key.public(),
            signature,
            &scene.next.state(),
        );
        tx.finalize();
        tx
    }
}

/// The engine's signing hash of input `index` of `tx` under `hash_type`.
fn hash_under(
    tx: &Transaction,
    entries: &[UtxoEntry],
    index: usize,
    hash_type: SigHashType,
) -> Word {
    let reused = SigHashReusedValuesUnsync::new();
    calc_schnorr_signature_hash(
        &PopulatedTransaction::new(tx, entries.to_vec()),
        index,
        hash_type,
        &reused,
    )
    .as_bytes()
}

#[test]
fn an_output_redirected_after_signing_is_refused() {
    // Shows: the payee is fixed. The payment sent to another script, with the owner's witness, is
    // refused by the controller and by nothing else: the account and the coin have no rule about
    // the payee.
    let paid = paid();
    let redirected = paid.bent(|tx| tx.outputs[PAYEE].script_public_key = ScriptPublicKey::other());
    redirected.assert_refused_by(&paid.entries, &[AT_CONTROLLER]);
    // So is the change sent elsewhere.
    let redirected =
        paid.bent(|tx| tx.outputs[CHANGE].script_public_key = ScriptPublicKey::other());
    redirected.assert_refused_by(&paid.entries, &[AT_CONTROLLER]);
    // The owner's key signs the redirected payment and it passes: what refuses above is the
    // signature, not the layout.
    let mut owned = paid.bent(|tx| tx.outputs[PAYEE].script_public_key = ScriptPublicKey::other());
    let scene = &paid.scene;
    sign_controller(
        &scene.kit,
        &mut owned,
        &paid.entries,
        AT_CONTROLLER,
        &scene.sigscheme.state,
        scene.key,
        &scene.next.state(),
    );
    owned.assert_accepted(&paid.entries);
}

#[test]
fn a_changed_amount_or_fee_is_refused() {
    // Shows: every amount is fixed, and with it the fee. Less to the payee and more to the fee,
    // more to the payee out of the change, less change: each is refused by the controller alone.
    let paid = paid();
    let changes: [fn(&mut Transaction); 3] = [
        |tx| tx.outputs[PAYEE].value -= KAS,
        |tx| {
            tx.outputs[PAYEE].value += KAS;
            tx.outputs[CHANGE].value -= KAS;
        },
        |tx| tx.outputs[CHANGE].value -= 1,
    ];
    for change in changes {
        let bent = paid.bent(change);
        bent.assert_refused_by(&paid.entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn the_successors_cannot_be_changed() {
    // Shows: the account's successor and the controller's successor are signed like every output.
    // The account comes back naming another controller only if the key signs that: with the
    // account's witness and output 0 changed to match, the account asks about a change, and the
    // caller reference in the controller's witness says it is only spent, so both refuse. No
    // signature covers that reference. With it rewritten too, the account passes and the controller
    // refuses. The controller's successor with less value is refused by the controller as well.
    let paid = paid();
    let scene = &paid.scene;
    let elsewhere = open_controller(&scene.kit, 0x61, Key(0x66));
    let moved = Account::try_new(elsewhere.id).unwrap();
    let bent = paid.bent(|tx| {
        tx.inputs[AT_ACCOUNT].signature_script =
            scene.account.state.signature_script(ChangeController(moved.controller)).to_vec();
        tx.outputs[AT_ACCOUNT] = scene.account.successor_output(&moved, AT_ACCOUNT).unwrap();
    });
    bent.assert_refused_by(&paid.entries, &[AT_ACCOUNT, AT_CONTROLLER]);
    let mut asked = bent;
    asked.inputs[AT_CONTROLLER].signature_script[..3].copy_from_slice(CHANGED.script());
    asked.assert_refused_by(&paid.entries, &[AT_CONTROLLER]);

    let lower = paid.bent(|tx| {
        tx.outputs[AT_CONTROLLER].value -= KAS;
        tx.outputs[PAYEE].value += KAS;
    });
    lower.assert_refused_by(&paid.entries, &[AT_CONTROLLER]);
}

#[test]
fn nothing_can_be_appended_to_the_signed_transaction() {
    // Shows: the signature covers every input and every output, so the transaction has no part
    // after the signed part. An ordinary coin appended with an output that takes it back, and an
    // output paid out of the fee, are each refused by the controller.
    let paid = paid();
    let coin = Coin::ordinary(0x78, KAS);
    let mut appended = paid.tx.clone();
    appended.inputs.push(TransactionInput::new_with_compute_budget(coin.outpoint, vec![], 0, 0));
    appended.outputs.push(TransactionOutput::new(KAS, ScriptPublicKey::other()));
    appended.finalize();
    let mut entries = paid.entries.clone();
    entries.push(coin.utxo);
    appended.sign_ordinary(&entries, entries.len() - 1);
    appended.assert_refused_by(&entries, &[AT_CONTROLLER]);

    let skimmed =
        paid.bent(|tx| tx.outputs.push(TransactionOutput::new(FEE / 2, ScriptPublicKey::other())));
    skimmed.assert_refused_by(&paid.entries, &[AT_CONTROLLER]);
}

#[test]
fn a_signature_by_another_key_is_refused() {
    // Shows: the witness that reveals the owner's key, which opens the commitment, with a signature
    // by another key over exactly this transaction, is refused by the signature check.
    let paid = paid();
    let m = paid.tx.signing_hash(&paid.entries, AT_CONTROLLER).unwrap();
    let theirs = Key(0x66).sign(&m);
    let tx = paid.with_signature(&paid.tx, &theirs);
    tx.assert_refused_by(&paid.entries, &[AT_CONTROLLER]);
    // The owner's signature spliced in the same way passes, so the splice is not what is refused.
    (paid.with_signature(&paid.tx, &paid.signature())).assert_accepted(&paid.entries);
}

#[test]
fn a_signature_made_for_another_transaction_is_refused() {
    // Shows: a signature is for one transaction and one input of it. The owner's signature of
    // another payment from the same account and the same controller is refused in this one. So is a
    // signature by the owner's key over the signing hash of another input of this very transaction.
    let paid = paid();
    let scene = &paid.scene;
    let mut other = scene.payment();
    other.outputs = vec![pay(5 * KAS), scene.kit.change(scene.account.id, 5 * KAS - FEE)];
    let elsewhere = scene.key.sign(&other.signing_hash(&scene.kit).unwrap());
    let tx = paid.with_signature(&paid.tx, &elsewhere);
    tx.assert_refused_by(&paid.entries, &[AT_CONTROLLER]);

    for index in [AT_ACCOUNT, FIRST_FREE] {
        let m = paid.tx.signing_hash(&paid.entries, index).unwrap();
        let tx = paid.with_signature(&paid.tx, &scene.key.sign(&m));
        tx.assert_refused_by(&paid.entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn the_same_signature_beside_another_account_that_names_the_same_controller_is_refused() {
    // Shows: the script reads no account, and still a signature for one account does not spend
    // another that names the same controller. The signing hash covers the outpoint of input 0. The
    // second account's payment with the first payment's controller witness is refused by the
    // controller alone. The key signs that payment itself and it passes: the layout is good, the
    // signature is for another account.
    let paid = paid();
    let scene = &paid.scene;
    let second = scene.kit.open_account(0x65, scene.sigscheme.id);
    let coin = scene.kit.deposit(second.id, 0x66, 10 * KAS);
    let plan = plan(
        &second,
        &scene.sigscheme,
        scene.next,
        vec![coin],
        vec![pay(6 * KAS), scene.kit.change(second.id, 4 * KAS - FEE)],
    );
    let mut tx = plan.unsigned(&scene.kit).unwrap();
    tx.inputs[AT_ACCOUNT].signature_script = second.state.signature_script(Keep).to_vec();
    tx.inputs[AT_CONTROLLER].signature_script =
        paid.tx.inputs[AT_CONTROLLER].signature_script.clone();
    tx.inputs[FIRST_FREE].signature_script =
        Address::try_new(second.id).unwrap().signature_script().to_vec();
    tx.finalize();
    let entries = plan.entries();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    let own = signed(&scene.kit, &plan, scene.key);
    own.assert_accepted(&entries);
}

#[test]
fn a_second_controller_with_the_same_key_does_not_take_the_signature() {
    // Shows: two controllers can hold the commitment to one key. A signature for a spend of one
    // does not spend the other: the signing hash covers the controller's own outpoint. The second
    // controller is spent at input 1 with the first one's witness, beside an account that names it,
    // and refuses.
    let paid = paid();
    let scene = &paid.scene;
    let twin = open_controller(&scene.kit, 0x67, scene.key);
    assert_eq!(twin.state, scene.sigscheme.state);
    let account = scene.kit.open_account(0x68, twin.id);
    let coin = scene.kit.deposit(account.id, 0x69, 10 * KAS);
    let plan = plan(
        &account,
        &twin,
        scene.next,
        vec![coin],
        vec![pay(6 * KAS), scene.kit.change(account.id, 4 * KAS - FEE)],
    );
    let mut tx = plan.unsigned(&scene.kit).unwrap();
    tx.inputs[AT_ACCOUNT].signature_script = account.state.signature_script(Keep).to_vec();
    tx.inputs[AT_CONTROLLER].signature_script =
        paid.tx.inputs[AT_CONTROLLER].signature_script.clone();
    tx.inputs[FIRST_FREE].signature_script =
        Address::try_new(account.id).unwrap().signature_script().to_vec();
    tx.finalize();
    tx.assert_refused_by(&plan.entries(), &[AT_CONTROLLER]);
}

#[test]
fn a_witness_cannot_choose_a_weaker_hash_type() {
    // Shows: the script appends the type byte 0x01, "all", to the 64 bytes of the witness, so the
    // engine checks the signature against the hash under "all". A signature over the hash under any
    // other type is refused. With a type byte of the witness's own the signature is 65 bytes, and
    // the script refuses that length on entry.
    let paid = paid();
    let (tx, entries) = (&paid.tx, &paid.entries);
    // What a weaker type would give away: under "none" the hash leaves the outputs out, so a
    // redirected payment has the same hash.
    let redirected = paid.bent(|tx| tx.outputs[PAYEE].script_public_key = ScriptPublicKey::other());
    assert_eq!(
        hash_under(tx, entries, AT_CONTROLLER, SIG_HASH_NONE),
        hash_under(&redirected, entries, AT_CONTROLLER, SIG_HASH_NONE)
    );
    assert_ne!(
        hash_under(tx, entries, AT_CONTROLLER, SIG_HASH_ALL),
        hash_under(&redirected, entries, AT_CONTROLLER, SIG_HASH_ALL)
    );

    let any = SIG_HASH_ANY_ONE_CAN_PAY.to_u8();
    for byte in [
        SIG_HASH_NONE.to_u8(),
        SIG_HASH_SINGLE.to_u8(),
        SIG_HASH_ALL.to_u8() | any,
        SIG_HASH_NONE.to_u8() | any,
        SIG_HASH_SINGLE.to_u8() | any,
    ] {
        let weaker = SigHashType::from_u8(byte).unwrap();
        let m = hash_under(&redirected, entries, AT_CONTROLLER, weaker);
        assert_ne!(m, hash_under(&redirected, entries, AT_CONTROLLER, SIG_HASH_ALL));
        let signature = paid.scene.key.sign(&m);
        let bare = paid.with_signature(&redirected, &signature);
        bare.assert_refused_by(entries, &[AT_CONTROLLER]);
        let typed = paid.with_signature(&redirected, &[&signature[..], &[byte]].concat());
        assert!(
            matches!(typed.run(entries, AT_CONTROLLER), Err(TxScriptError::VerifyError)),
            "type {byte:#04x}"
        );
        typed.assert_refused_by(entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn signatures_of_the_wrong_length_are_refused() {
    // Shows: the signature is a `byte[64]` argument, and the compiled script checks its length on
    // entry, before the signature check (`generated.rs` finds that check). None, 63 bytes, the
    // owner's signature with the type byte for "all" appended, and 128 bytes are each refused by
    // the controller alone.
    let paid = paid();
    let signature = paid.signature();
    let typed = [&signature[..], &[SIG_HASH_ALL.to_u8()]].concat();
    let doubled = [&signature[..], &signature[..]].concat();
    for wrong in [&[][..], &signature[..63], &typed[..], &doubled[..]] {
        let tx = paid.with_signature(&paid.tx, wrong);
        let result = tx.run(&paid.entries, AT_CONTROLLER);
        assert!(
            matches!(result, Err(TxScriptError::VerifyError)),
            "{} bytes: {result:?}",
            wrong.len()
        );
        tx.assert_refused_by(&paid.entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn the_signing_hash_leaves_out_the_amounts_of_the_other_inputs() {
    // Shows what the signature does not cover, not a refusal. The engine's signing hash of the
    // controller's input covers the controller's own amount and the outpoint of every other input,
    // not their amounts. A signer told another amount for the account or the coin computes the same
    // hash. Told another amount for the controller, it computes another. Every output is signed, so
    // a wrong amount changes the fee the signer means to pay, not where anything goes. A wallet
    // takes each amount from the transaction that created the outpoint.
    let paid = paid();
    let m = paid.tx.signing_hash(&paid.entries, AT_CONTROLLER).unwrap();
    for index in [AT_ACCOUNT, FIRST_FREE] {
        let mut told = paid.entries.clone();
        told[index].amount += KAS;
        assert_eq!(paid.tx.signing_hash(&told, AT_CONTROLLER).unwrap(), m);
    }
    let mut told = paid.entries.clone();
    told[AT_CONTROLLER].amount += KAS;
    assert_ne!(paid.tx.signing_hash(&told, AT_CONTROLLER).unwrap(), m);
}

#[test]
fn whoever_derives_the_secret_of_a_revealed_key_before_the_spend_confirms_can_spend_in_its_place() {
    // Shows the limit of the masking, not a refusal. The owner's payment reveals the key. Until
    // that payment confirms, the controller still holds the commitment to that key. Whoever signs
    // with its secret key builds another transaction that spends the same account, the same
    // controller and the same coin, pays itself and installs a commitment of its own, and every
    // input passes. The test holds the owner's secret key in place of one derived from the revealed
    // public key. Which of two such transactions confirms is decided by no script and is not run
    // here.
    let paid = paid();
    let scene = &paid.scene;
    assert!(contains(&paid.tx.inputs[AT_CONTROLLER].signature_script, &scene.key.public()));
    let theirs = Key(0x66).state();
    let mut layout = payment_layout(scene, &theirs);
    layout.outputs.truncate(FIRST_FREE);
    layout
        .outputs
        .push(TransactionOutput::new(scene.coin.utxo.amount - FEE, ScriptPublicKey::other()));
    let (mut competing, entries) = layout.build();
    sign_controller(
        &scene.kit,
        &mut competing,
        &entries,
        AT_CONTROLLER,
        &scene.sigscheme.state,
        scene.key,
        &theirs,
    );
    competing.assert_accepted(&entries);
    // Both spend the same outputs.
    let spent = |tx: &Transaction| {
        tx.inputs.iter().map(|input| input.previous_outpoint).collect::<Vec<_>>()
    };
    assert_eq!(spent(&competing), spent(&paid.tx));
    assert_eq!(entries, paid.entries);
}

/// Where things sit in the payment of the scene: the payee and the change follow the two
/// successors.
const PAYEE: usize = FIRST_FREE;
const CHANGE: usize = FIRST_FREE + 1;
