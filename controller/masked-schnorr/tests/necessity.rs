//! Each `require` of `contracts/masked_schnorr_controller.ag` is there for
//! a reason, and the tests can tell.
//!
//! Every case compiles a copy of the contract with one `require` taken out
//! and lays out one transaction twice: against the shipped script, which
//! must refuse it at the controller's input and nowhere else, and against
//! the copy, which must accept every input of it. The two scripts differ
//! in that one line, so that line is what refuses. A copy is another
//! script, so each case opens its own outputs.
//!
//! | Rule | Test | What gets through without it |
//! | --- | --- | --- |
//! | the commitment check | `without_the_commitment_check_a_strangers_key_pays_itself` | A stranger's key, with a good signature of its own, pays the account's asset to the stranger and installs the stranger's commitment. |
//! | the signature check | `without_the_signature_check_whoever_sees_the_key_pays_itself` | Whoever reads the key in the witness of a spend sends the account's asset elsewhere with no signature at all. |
//! | the rotation rule | `without_the_rotation_rule_a_revealed_key_keeps_the_controller` | A spend leaves the commitment it opened in place. The key, now in a confirmed witness, opens the controller again. |
//! | the index rule | `without_the_index_rule_the_successor_stands_elsewhere_and_nobody_gains` | A spend the key signs with the controller's successor behind the payee. Nothing else: no transaction was found in which anybody gains by it. |
//! | the value rule | `without_the_value_rule_the_key_pays_out_the_controllers_value` | A spend the key signs that pays part of the controller's own value out. Nobody but the key holder can make it. |
//!
//! `every_require_of_the_source_is_in_the_table` counts the `require`s of
//! the source against this table.
//!
//! The value rule cannot simply be cut. The compiler refuses an entry that
//! says nothing about the value of its successor, so the copy says
//! `unrestricted(next.value);` in its place.
//!
//! Rules that are no `require` and cannot be taken out here: the
//! controller comes back as exactly one output, and that output holds the
//! controller's script with the commitment the witness gives. The compiler
//! writes them for `emits next: MaskedSchnorrController`. The length of
//! each argument is checked on entry, also by the compiler
//! (`the_compiler_checks_each_argument_and_hands_the_signature_check_the_type_byte_all`
//! in `tests/generated.rs`).
//!
//! Every key is a public test value. Every result is an execution in Rusty
//! Kaspa's script engine with covenant rules on. That is not acceptance by
//! a node. Nothing is submitted anywhere.

mod common;

use std::{fmt, fs, path::Path, sync::OnceLock};

use common::*;
use kaa_account::{Result, spend::signing_hash};
use kaa_controller_masked_schnorr::{Account, Coin, Controller, Kit, MaskedSchnorrController, Output, SOURCES, Scripts, Spend};
use kaspa_consensus_core::tx::{Transaction, TransactionOutput, UtxoEntry};

// ---------------------------------------------------------------------------
// Copies with one rule removed
// ---------------------------------------------------------------------------

const SOURCE: &str = "masked_schnorr_controller.ag";

/// One `require` of the source, and how a copy goes without it.
#[derive(Debug)]
struct Cut {
    /// The rule as the source spells it.
    text: &'static str,
    /// What the copy holds in its place.
    replacement: &'static str,
    /// The line of generated Silverscript that the rule compiles to. The
    /// copy's Silverscript is the shipped one without this line.
    compiled: &'static str,
}

impl fmt::Display for Cut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}`", self.text)
    }
}

const COMMITMENT: Cut = Cut {
    text: "require(blake3(byte[](byte[](\"KAA1/masked-schnorr/key\") + key)) == commitment);",
    replacement: "",
    compiled: "require(blake3(byte[](byte[](\"KAA1/masked-schnorr/key\") + key)) == commitment);",
};
const SIGNATURE: Cut = Cut {
    text: "require(checkSig(sig(byte[65](byte[](signature + byte[1](0x01)))), pubkey(key)));",
    replacement: "",
    compiled: "require(checkSig(sig(byte[65](byte[](signature + byte[1](0x01)))), pubkey(key)));",
};
const ROTATION: Cut =
    Cut { text: "require(next_commitment != commitment);", replacement: "", compiled: "require(next_commitment != commitment);" };
const INDEX: Cut = Cut {
    text: "require(OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex);",
    replacement: "",
    compiled: "require(OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex);",
};
const VALUE: Cut = Cut {
    text: "require(next.value == self.value);",
    replacement: "unrestricted(next.value);",
    compiled: "require(tx.outputs[gen__next_output_idx].value == tx.inputs[this.activeInputIndex].value);",
};

/// Every `require` of the source.
const CUTS: [&Cut; 5] = [&COMMITMENT, &SIGNATURE, &ROTATION, &INDEX, &VALUE];

fn source() -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts").join(SOURCE)).unwrap()
}

impl Cut {
    /// Where in `source` the rule stands that this cut removes. The text
    /// must stand in the source exactly once, so that a stale cut cannot
    /// silently do nothing.
    fn place(&self, source: &str) -> Result<usize> {
        let found: Vec<usize> = source.match_indices(self.text).map(|(at, _)| at).collect();
        match found[..] {
            [at] => Ok(at),
            _ => Err(format!("{SOURCE} holds `{}` {} times, not once", self.text, found.len()).into()),
        }
    }

    /// `source` with the rule replaced.
    fn apply(&self, source: &str) -> Result<String> {
        let at = self.place(source)?;
        Ok(format!("{}{}{}", &source[..at], self.replacement, &source[at + self.text.len()..]))
    }

    /// Assert that the copy's generated Silverscript is the shipped one
    /// without the one line this rule compiles to, so that a cut cannot
    /// silently do more.
    fn assert_cuts_one_line(&self, copy: &str) {
        let mut expected = lines(shipped_silverscript());
        let at = expected
            .iter()
            .position(|line| line == self.compiled)
            .unwrap_or_else(|| panic!("the shipped Silverscript does not hold `{}`", self.compiled));
        expected.remove(at);
        assert_eq!(lines(copy), expected, "the copy without {self} differs by more than that line");
    }
}

fn lines(silverscript: &str) -> Vec<String> {
    silverscript.lines().map(|line| line.trim().to_string()).collect()
}

/// The Silverscript the compiler wrote for the copy compiled in `work`.
fn silverscript(work: &Path) -> String {
    fs::read_to_string(work.join("build/masked_schnorr_controller/sil/MaskedSchnorrController.sil")).unwrap()
}

/// The Silverscript of a copy with nothing removed.
fn shipped_silverscript() -> &'static str {
    static BUILT: OnceLock<String> = OnceLock::new();
    BUILT.get_or_init(|| {
        let work = tempfile::tempdir().unwrap();
        Scripts::compile_edited(work.path(), |_, source| Ok(source)).unwrap();
        silverscript(work.path())
    })
}

/// The script with one rule removed, in a kit. Whatever is opened with it
/// is not a controller of this package.
fn weakened(cut: &Cut) -> Kit<'static> {
    assert!(SOURCES.contains(&SOURCE));
    let work = tempfile::tempdir().unwrap();
    let copy = Scripts::compile_edited(work.path(), |name, source| if name == SOURCE { cut.apply(&source) } else { Ok(source) })
        .unwrap_or_else(|error| panic!("no copy without {cut}: {error}"));
    cut.assert_cuts_one_line(&silverscript(work.path()));
    // Leaked so that the kit can outlive this function. Tests only.
    let weak = kit_of(Box::leak(Box::new(copy)));
    // A copy is another script: the same state gives another output script.
    let state = Key(0x11).state();
    assert_ne!(MaskedSchnorrController::script(&weak, &state).unwrap(), MaskedSchnorrController::script(&kit(), &state).unwrap());
    weak
}

/// The scene with the shipped script and the scene with a copy that lacks
/// one rule.
fn shipped_and_without(cut: &Cut) -> (Scene, Scene) {
    (scene(), scene_with(weakened(cut), 0x40))
}

type Built = (Transaction, Vec<UtxoEntry>);

#[test]
fn every_require_of_the_source_is_in_the_table() {
    // Shows: the cuts of this file are all the `require`s of the source,
    // each at a place of its own. A rule added to the source fails here
    // until it has a case.
    let source = source();
    let rules = source.lines().filter(|line| line.trim_start().starts_with("require(")).count();
    assert_eq!(rules, CUTS.len());
    assert_eq!(source.matches("require(").count(), CUTS.len(), "a `require` stands where this file does not look");
    let mut places: Vec<usize> = CUTS.iter().map(|cut| cut.place(&source).unwrap()).collect();
    places.sort();
    places.dedup();
    assert_eq!(places.len(), CUTS.len());
    assert_eq!(source.matches("\n    entry ").count(), 1);
}

// ---------------------------------------------------------------------------
// The rules about the key
// ---------------------------------------------------------------------------

#[test]
fn without_the_commitment_check_a_strangers_key_pays_itself() {
    // Shows: the commitment check is what ties the controller to one key.
    // The transaction pays the account's asset to a stranger and installs
    // the stranger's commitment. The stranger's key signs exactly that
    // transaction and reveals itself in the witness.
    let stranger = Key(0x66);
    let takeover = |scene: &Scene| -> Built {
        let mut layout = payment_layout(scene, &stranger.state());
        layout.outputs.truncate(FIRST_FREE);
        layout.outputs.push(TransactionOutput::new(scene.asset.utxo.amount - FEE, other_script()));
        let (mut tx, entries) = layout.build();
        sign_controller(&scene.kit, &mut tx, &entries, AT_CONTROLLER, &scene.signer.state, stranger, &stranger.state());
        (tx, entries)
    };
    let (shipped, weak) = shipped_and_without(&COMMITMENT);
    let (tx, entries) = takeover(&shipped);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    let (tx, entries) = takeover(&weak);
    assert_accepted(&tx, &entries);
}

#[test]
fn without_the_signature_check_whoever_sees_the_key_pays_itself() {
    // Shows: the signature check is what ties a spend to the holder of the
    // secret key. The owner's payment reveals the key in its witness. From
    // that witness anybody builds another transaction: the asset to
    // another script, the attacker's commitment installed, and 64 zero
    // bytes where the signature goes.
    let attacker = Key(0x66);
    let theft = |scene: &Scene| -> Built {
        let owners = signed(&scene.kit, &scene.payment(), scene.key);
        let witness = &owners.inputs[AT_CONTROLLER].signature_script;
        assert!(contains(witness, &scene.key.public()));
        let mut layout = payment_layout(scene, &attacker.state());
        layout.outputs.truncate(FIRST_FREE);
        layout.outputs.push(TransactionOutput::new(scene.asset.utxo.amount - FEE, other_script()));
        let (mut tx, entries) = layout.build();
        put_controller_witness(
            &scene.kit,
            &mut tx,
            AT_CONTROLLER,
            &scene.signer.state,
            &scene.key.public(),
            &[0; 64],
            &attacker.state(),
        );
        (tx, entries)
    };
    let (shipped, weak) = shipped_and_without(&SIGNATURE);
    let (tx, entries) = theft(&shipped);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    let (tx, entries) = theft(&weak);
    assert_accepted(&tx, &entries);
}

#[test]
fn without_the_rotation_rule_a_revealed_key_keeps_the_controller() {
    // Shows: `require(next_commitment != commitment);` is what keeps the
    // key a spend reveals from controlling the controller afterwards. The
    // key signs a payment that leaves its own commitment in place. The
    // shipped script refuses. The copy accepts, and then the key, whose
    // public key now stands in the witness of that payment, opens the
    // controller in a second payment. Whoever derives the secret key from
    // that public key, at any time later, can sign the second payment in
    // the owner's place. With the rule, what it would derive opens
    // nothing: `the_controller_is_spent_again_with_the_next_key_and_not_with_a_key_it_no_longer_holds`
    // in `tests/spend.rs`.
    let kept = |scene: &Scene| -> Built {
        let (mut tx, entries) = payment_layout(scene, &scene.key.state()).build();
        sign_controller(&scene.kit, &mut tx, &entries, AT_CONTROLLER, &scene.signer.state, scene.key, &scene.key.state());
        (tx, entries)
    };
    let (shipped, weak) = shipped_and_without(&ROTATION);
    let (tx, entries) = kept(&shipped);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    let (tx, entries) = kept(&weak);
    assert_accepted(&tx, &entries);
    assert!(contains(&tx.inputs[AT_CONTROLLER].signature_script, &weak.key.public()));

    // The second payment, by the same key, from the change of the first.
    let mut plan = weak.payment();
    plan.next.commitment = weak.key.commitment();
    let (account, signer) = plan.successors(&tx).unwrap();
    assert_eq!(signer.state, weak.key.state());
    let asset = Coin::from_output(&tx, (FIRST_FREE + 1) as u32).unwrap();
    let rest = asset.utxo.amount - KAS - FEE;
    let again = plan_of(&account, &signer, asset, vec![pay(KAS), change(&weak.kit, account.id, rest)]);
    let second = signed(&weak.kit, &again, weak.key);
    assert_accepted(&second, &again.entries());
}

/// A spend of `asset` by `account` and `signer` as they stand, to
/// `outputs`, installing the commitment of a third key.
fn plan_of(account: &Account, signer: &MaskedSchnorrController, asset: Coin, outputs: Vec<Output>) -> Spend {
    plan(account, signer, Key(0x13), vec![asset], outputs)
}

// ---------------------------------------------------------------------------
// The rules about the successor
// ---------------------------------------------------------------------------

/// The payment of `scene` with the controller's successor and the payee
/// in each other's places, signed by the key exactly as it stands.
fn misplaced(scene: &Scene, change: impl FnOnce(&mut Vec<TransactionOutput>)) -> Built {
    let mut layout = payment_layout(scene, &scene.next.state());
    layout.outputs.swap(AT_CONTROLLER, FIRST_FREE);
    change(&mut layout.outputs);
    let (mut tx, entries) = layout.build();
    sign_controller(&scene.kit, &mut tx, &entries, AT_CONTROLLER, &scene.signer.state, scene.key, &scene.next.state());
    (tx, entries)
}

#[test]
fn without_the_index_rule_the_successor_stands_elsewhere_and_nobody_gains() {
    // Shows: `require(OpAuthOutputIdx(this.activeInputIndex, 0) ==
    // this.activeInputIndex);` puts the successor at the output with the
    // index the controller is spent at. Without it, a payment the key
    // signs with the successor behind the payee passes, and that is all.
    // The signature covers every output, so nobody but the key holder
    // decides where the successor stands. No transaction was found in
    // which anybody else gains. The rule is kept so that a transaction of
    // this controller has one layout, which the library and a reader of a
    // transaction rely on, and which the step and endpoint pattern of
    // kaa-account's docs/types.md asks for.
    let (shipped, weak) = shipped_and_without(&INDEX);
    let (tx, entries) = misplaced(&shipped, |_| {});
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    let (tx, entries) = misplaced(&weak, |_| {});
    assert_accepted(&tx, &entries);
    // The library looks for the successor at the index its controller was
    // spent at, and finds the payee.
    assert!(weak.payment().successors(&tx).is_err());

    // What was tried against the copy. In the signed misplaced payment,
    // the payee at output 1 sent elsewhere is refused. So is the successor
    // at output 2 holding a stranger's commitment, with the owner's key
    // and signature and the witness changed to match: the signature
    // covers both outputs. This is a list of attempts, not a proof.
    let mut redirected = tx.clone();
    redirected.outputs[AT_CONTROLLER].script_public_key = other_script();
    redirected.finalize();
    assert_refused_by(&redirected, &entries, &[AT_CONTROLLER]);
    let stranger = Key(0x66).state();
    let signature = weak.key.sign(&signing_hash(&tx, &entries, AT_CONTROLLER).unwrap());
    let mut taken = tx.clone();
    taken.outputs[FIRST_FREE] = controller_output(&weak.kit, &weak.signer, &stranger, AT_CONTROLLER);
    put_controller_witness(&weak.kit, &mut taken, AT_CONTROLLER, &weak.signer.state, &weak.key.public(), &signature, &stranger);
    assert_refused_by(&taken, &entries, &[AT_CONTROLLER]);
}

#[test]
fn without_the_value_rule_the_key_pays_out_the_controllers_value() {
    // Shows: `require(next.value == self.value);` keeps the controller's
    // value in the controller. Without it, the key signs a payment whose
    // successor holds 1 KAS less and whose payee gets 1 KAS more, and it
    // passes. Nobody but the key holder makes such a payment: the
    // signature covers the successor's value like every output. The rule
    // is kept because the controller's value is its reserve against
    // storage mass, not money the account spends.
    let lowered = |scene: &Scene| -> Built {
        let mut layout = payment_layout(scene, &scene.next.state());
        layout.outputs[AT_CONTROLLER].value -= KAS;
        layout.outputs[FIRST_FREE].value += KAS;
        let (mut tx, entries) = layout.build();
        sign_controller(&scene.kit, &mut tx, &entries, AT_CONTROLLER, &scene.signer.state, scene.key, &scene.next.state());
        (tx, entries)
    };
    let (shipped, weak) = shipped_and_without(&VALUE);
    let (tx, entries) = lowered(&shipped);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    let (tx, entries) = lowered(&weak);
    assert_accepted(&tx, &entries);

    // The compiler does not let the rule simply go. An entry must say
    // something about the value of what it emits, so the copy above says
    // in so many words that the value is free.
    let bare = Cut { replacement: "", ..VALUE };
    let work = tempfile::tempdir().unwrap();
    let compiled = Scripts::compile_edited(work.path(), |name, source| if name == SOURCE { bare.apply(&source) } else { Ok(source) });
    let error = compiled.err().expect("an entry that does not mention its successor's value compiled").to_string();
    assert!(error.contains("must reference output value `next.value`"), "{error}");
}
