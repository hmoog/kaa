//! Each `require` of `contracts/sigscheme.ag` is there for a reason, and the tests can tell.
//!
//! Every case compiles a copy of the contract with one `require` taken out and lays out one
//! transaction twice: against the shipped script, which must refuse it at the controller's input
//! and nowhere else, and against the copy, which must accept every input of it. The two scripts
//! differ in that one line, so that line is what refuses. A copy is another script, so each case
//! opens its own outputs.
//!
//! | Rule | Test | What gets through without it |
//! | --- | --- | --- |
//! | `require(checkSig(sig(byte[65](byte[](signature + byte[1](0x01)))), pubkey(key)));` | `without_the_signature_check_anybody_pays_themselves_and_takes_the_controller` | A stranger with no key pays the coin at the account's address to themselves and installs a key of their own. |
//! | `require(next.value == self.value);` | `without_the_value_rule_the_key_can_take_the_controllers_value` | A transaction the key signs that pays part of the controller's own value out. Nobody without the key can build it. |
//!
//! `every_require_of_the_source_is_in_the_table` counts the `require`s of the source against this
//! table.
//!
//! Where the successor stands is no rule of the script: it is the one output bound to the
//! controller's input, at any index, and the signature covers where it stands
//! (`the_successor_stands_where_the_key_signed_it`).
//!
//! The value rule cannot simply be cut. The compiler refuses an entry that says nothing about the
//! value of its successor, so the copy says `unrestricted(next.value);` in its place.
//!
//! One more case changes what the signature check is handed rather than cutting it:
//! `without_the_fixed_hash_type_a_signature_that_leaves_out_the_outputs_lets_anybody_redirect_them`
//! lets the witness carry the hash type byte, as an ordinary pay-to-public-key script does.
//!
//! Rules that are no `require` and cannot be taken out here: the controller comes back as exactly
//! one output, and that output holds the controller's script with the key the witness names. The
//! compiler writes them for `emits next: SigScheme`. See
//! `the_next_key_is_fixed_by_the_signature_and_nobody_else_changes_it` in `tests/successor.rs`.
//!
//! Every result is an execution in Rusty Kaspa's script engine with covenant rules on. That is not
//! acceptance by a node.

mod common;

use std::{fs, path::Path, sync::OnceLock};

use argent_runtime::{Artifact, ArtifactValue};
use common::*;
use kaa_core_account::AccountOperation::Keep;
use kaa_devkit_argent::{ArtifactExt, Controller, Kit};
use kaa_devkit_wallet::Result;
use kaa_examples_sigscheme_schnorr::Schnorr;
use kaspa_consensus_core::{
    hashing::{
        sighash::{SigHashReusedValuesUnsync, calc_schnorr_signature_hash},
        sighash_type::SIG_HASH_NONE,
    },
    tx::{PopulatedTransaction, ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry},
};

/// One `require` of the source, and how a copy goes without it.
struct Cut {
    /// The rule as the source spells it.
    text: &'static str,
    /// What the copy holds in its place.
    replacement: &'static str,
    /// The line of generated Silverscript that the rule compiles to. The copy's Silverscript is
    /// the shipped one without this line.
    compiled: &'static str,
}

impl Cut {
    /// Where in `source` the rule stands. It must stand there exactly once, so that a stale cut
    /// cannot silently do nothing.
    fn place(&self, source: &str) -> Result<usize> {
        let found: Vec<usize> = source.match_indices(self.text).map(|(at, _)| at).collect();
        match found[..] {
            [at] => Ok(at),
            _ => {
                Err(format!("{SOURCE} holds `{}` {} times, not once", self.text, found.len())
                    .into())
            }
        }
    }

    fn apply(&self, source: &str) -> Result<String> {
        let at = self.place(source)?;
        Ok(format!("{}{}{}", &source[..at], self.replacement, &source[at + self.text.len()..]))
    }
}

/// The trimmed lines of the Silverscript the compiler wrote into `work`.
fn silverscript(work: &Path) -> Vec<String> {
    let text = fs::read_to_string(work.join("build/sigscheme/sil/SigScheme.sil")).unwrap();
    text.lines().map(|line| line.trim().to_string()).collect()
}

/// The Silverscript of a copy with nothing removed.
fn shipped_silverscript() -> &'static [String] {
    static BUILT: OnceLock<Vec<String>> = OnceLock::new();
    BUILT.get_or_init(|| {
        let work = tempfile::tempdir().unwrap();
        Schnorr::CONTRACTS.compile_edited(work.path(), |_, source| Ok(source)).unwrap();
        silverscript(work.path())
    })
}

/// A copy of the scripts after `edit`, in a kit, leaked so that the kit can outlive this function.
/// Tests only. Whatever is opened with it is not a controller of this crate.
fn copy(edit: impl Fn(&str) -> Result<String>) -> (&'static Artifact, Vec<String>) {
    assert_eq!(Schnorr::CONTRACTS.sources, [SOURCE]);
    let work = tempfile::tempdir().unwrap();
    let scripts: &'static Artifact = Box::leak(Box::new(
        Schnorr::CONTRACTS.compile_edited(work.path(), |_, source| edit(&source)).unwrap(),
    ));
    // A copy is another script: the same key gives another output script.
    let state = Schnorr { key: public(1) };
    assert_ne!(
        state.script_public_key(&kit_of(scripts)).unwrap(),
        state.script_public_key(&kit()).unwrap()
    );
    (scripts, silverscript(work.path()))
}

/// The scripts with one rule removed. The copy's Silverscript is the shipped one without the one
/// line the rule compiles to, so that a cut cannot silently do more.
fn weakened(cut: &Cut) -> Kit<'static> {
    let (scripts, lines) = copy(|source| cut.apply(source));
    let mut expected = shipped_silverscript().to_vec();
    let at = expected
        .iter()
        .position(|line| line == cut.compiled)
        .expect("the shipped Silverscript holds the line");
    expected.remove(at);
    assert_eq!(lines, expected, "the copy without `{}` differs by more than that line", cut.text);
    kit_of(scripts)
}

#[test]
fn every_require_of_the_source_is_in_the_table() {
    // Shows: the cuts of this file are all the `require`s of the source, each at a place of its
    // own. A rule added to the source fails here until it has a case.
    let source =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts").join(SOURCE))
            .unwrap();
    let rules = source.lines().filter(|line| line.trim_start().starts_with("require(")).count();
    assert_eq!(rules, CUTS.len());
    assert_eq!(
        source.matches("require(").count(),
        CUTS.len(),
        "a `require` stands where this file does not look"
    );
    let mut places: Vec<usize> = CUTS.iter().map(|cut| cut.place(&source).unwrap()).collect();
    places.sort();
    places.dedup();
    assert_eq!(places.len(), CUTS.len());
    assert_eq!(source.matches("\n    entry ").count(), 1);
}

// ---------------------------------------------------------------------------
// The signature check
// ---------------------------------------------------------------------------

/// The account's whole coin to a stranger, with the controller coming back under the stranger's key
/// and a witness that holds 64 zero bytes where the signature stands. Anybody can build it.
fn takeover(scene: &Scene) -> (Transaction, Vec<UtxoEntry>) {
    let kit = &scene.kit;
    let plan = scene
        .plan(public(0x5f), vec![])
        .outputs(vec![TransactionOutput::new(DEPOSIT - FEE, ScriptPublicKey::other())]);
    let mut tx = plan.unsigned(kit).unwrap();
    let entries = plan.entries();
    let account = &scene.account;
    put_framework_witnesses(
        kit,
        &mut tx,
        &entries,
        Some((account, Keep)),
        &[(AT_COIN, account.id)],
        &[],
    );
    put_signature(kit, &mut tx, AT_CONTROLLER, &scene.controller, &[0; 64], public(0x5f));
    (tx, entries)
}

#[test]
fn without_the_signature_check_anybody_pays_themselves_and_takes_the_controller() {
    // Shows: the signature check is the only thing between anybody and the account. Without it a
    // stranger, who holds no key, pays the account's coin to themselves and leaves the controller
    // holding a key of their own.
    let (tx, entries) = takeover(&scene(0x51));
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    let weak = scene_with(weakened(&SIGNATURE), 0x51);
    let (tx, entries) = takeover(&weak);
    tx.assert_accepted(&entries);
    assert_eq!(
        tx.outputs[AT_CONTROLLER].script_public_key,
        Schnorr { key: public(0x5f) }.script_public_key(&weak.kit).unwrap()
    );
}

// ---------------------------------------------------------------------------
// The value rule
// ---------------------------------------------------------------------------

/// The scene's payment with 1 KAS moved from the controller's successor to the payee, signed by the
/// owner over exactly that transaction.
fn taking(scene: &Scene) -> (Transaction, Vec<UtxoEntry>) {
    let kit = &scene.kit;
    let plan = scene.payment();
    let mut tx = plan.unsigned(kit).unwrap();
    let entries = plan.entries();
    tx.outputs[AT_CONTROLLER].value -= KAS;
    tx.outputs[AT_PAYEE].value += KAS;
    let account = &scene.account;
    put_framework_witnesses(
        kit,
        &mut tx,
        &entries,
        Some((account, Keep)),
        &[(AT_COIN, account.id)],
        &[],
    );
    sign_exactly(
        kit,
        &mut tx,
        &entries,
        AT_CONTROLLER,
        &scene.controller,
        &scene.owner,
        plan.next_state.key,
    );
    (tx, entries)
}

#[test]
fn without_the_value_rule_the_key_can_take_the_controllers_value() {
    // Shows: `require(next.value == self.value);` keeps the controller's value in the controller.
    // Without it the owner's key signs a payment that takes 1 KAS of it, and every input passes.
    // Nobody without the key gains: the signature covers the successor's value, so somebody who
    // moves the same KAS in a payment the owner signed is refused by the copy as well. The rule
    // fixes the controller's reserve against its own key, which can pay out everything the account
    // holds anyway.
    let (tx, entries) = taking(&scene(0x52));
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    let weak = scene_with(weakened(&VALUE), 0x52);
    let (tx, entries) = taking(&weak);
    tx.assert_accepted(&entries);

    let (mut tx, entries) = weak.signed(&weak.payment());
    tx.outputs[AT_CONTROLLER].value -= KAS;
    tx.outputs[AT_PAYEE].value += KAS;
    tx.finalize();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    // The compiler does not let the rule simply go.
    let bare = Cut { replacement: "", ..VALUE };
    let work = tempfile::tempdir().unwrap();
    let compiled = Schnorr::CONTRACTS.compile_edited(work.path(), |_, source| bare.apply(&source));
    let error = compiled
        .expect_err("an entry that does not mention its successor's value compiled")
        .to_string();
    assert!(error.contains("must reference output value `next.value`"), "{error}");
}

// ---------------------------------------------------------------------------
// Where the successor stands
// ---------------------------------------------------------------------------

/// The scene's payment with the controller's successor and the payee in each other's places, signed
/// by the owner over exactly that transaction. The successor is still admitted by the controller's
/// input.
fn misplaced(scene: &Scene) -> (Transaction, Vec<UtxoEntry>) {
    let kit = &scene.kit;
    let plan = scene.payment();
    let mut tx = plan.unsigned(kit).unwrap();
    let entries = plan.entries();
    tx.outputs.swap(AT_CONTROLLER, AT_PAYEE);
    let account = &scene.account;
    put_framework_witnesses(
        kit,
        &mut tx,
        &entries,
        Some((account, Keep)),
        &[(AT_COIN, account.id)],
        &[],
    );
    sign_exactly(
        kit,
        &mut tx,
        &entries,
        AT_CONTROLLER,
        &scene.controller,
        &scene.owner,
        plan.next_state.key,
    );
    (tx, entries)
}

#[test]
fn the_successor_stands_where_the_key_signed_it() {
    // Shows: the script asks nothing about the index of its successor. The key signs a payment
    // whose successor stands at output 2 and the payee at output 1, and every input passes. The
    // library builds that order when the caller asks for it, and finds the successor there. The
    // signature covers where every output stands, so somebody who swaps the two outputs of a
    // payment the owner signed is refused.
    let scene = scene(0x53);
    let (tx, entries) = misplaced(&scene);
    tx.assert_accepted(&entries);
    let mut order: Vec<usize> = (0..tx.outputs.len()).collect();
    order.swap(AT_CONTROLLER, AT_PAYEE);
    let plan = scene.payment().output_order(order);
    let (built, _) = scene.signed(&plan);
    assert_eq!(built.outputs, tx.outputs);
    let (_, controller) = plan.successors(&built).unwrap();
    assert_eq!(controller.coin.outpoint.index as usize, AT_PAYEE);

    let (mut tx, entries) = scene.signed(&scene.payment());
    tx.outputs.swap(AT_CONTROLLER, AT_PAYEE);
    tx.finalize();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
}

// ---------------------------------------------------------------------------
// The hash type
// ---------------------------------------------------------------------------

/// The scene's payment with the payee and the change sent to a stranger, and in the controller's
/// witness a signature by the owner over the signing hash under "none" of the payment as the owner
/// built it, with the type byte appended when `typed`. The witness is written for the copy `copied`
/// when there is one: its entry takes 65 bytes, which the library's witness does not.
fn redirected_under_none(
    scene: &Scene,
    typed: bool,
    copied: Option<&Artifact>,
) -> (Transaction, Vec<UtxoEntry>) {
    let kit = &scene.kit;
    let plan = scene.payment();
    let mut tx = plan.unsigned(kit).unwrap();
    let entries = plan.entries();
    let reused = SigHashReusedValuesUnsync::new();
    let none = calc_schnorr_signature_hash(
        &PopulatedTransaction::new(&tx, entries.clone()),
        AT_CONTROLLER,
        SIG_HASH_NONE,
        &reused,
    )
    .as_bytes();
    let signature = sign(&scene.owner, &none);
    for at in [AT_PAYEE, AT_CHANGE] {
        tx.outputs[at].script_public_key = ScriptPublicKey::other();
    }
    let account = &scene.account;
    put_framework_witnesses(
        kit,
        &mut tx,
        &entries,
        Some((account, Keep)),
        &[(AT_COIN, account.id)],
        &[],
    );
    let witness = if typed {
        [&signature[..], &[SIG_HASH_NONE.to_u8()]].concat()
    } else {
        signature.to_vec()
    };
    match copied {
        None => put_signature(
            kit,
            &mut tx,
            AT_CONTROLLER,
            &scene.controller,
            &witness,
            plan.next_state.key,
        ),
        Some(scripts) => {
            let args = [
                ArtifactValue::Bytes(ONLY_SPENT.number.to_vec()),
                ArtifactValue::Bytes(witness),
                ArtifactValue::Bytes(plan.next_state.key.to_vec()),
            ];
            let state = scene.controller.state.values();
            tx.inputs[AT_CONTROLLER].signature_script =
                scripts.entry_signature_script("SigScheme", state, "authorize", &args).unwrap();
            tx.finalize();
        }
    }
    (tx, entries)
}

#[test]
fn without_the_fixed_hash_type_a_signature_that_leaves_out_the_outputs_lets_anybody_redirect_them()
{
    // Shows: the script appends the type byte for "all" to the signature itself. A copy that takes
    // the signature with its type byte from the witness, as an ordinary pay-to-public-key script
    // does, accepts a signature under "none", which covers no output. With one such signature by
    // the owner, anybody sends the payee's and the change's KAS elsewhere. The shipped script
    // refuses the same signature with and without its type byte. The library signs under "all"
    // only.
    let (tx, entries) = redirected_under_none(&scene(0x54), false, None);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    let (tx, entries) = redirected_under_none(&scene(0x55), true, None);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    let fixed = "require(checkSig(sig(byte[65](byte[](signature + byte[1](0x01)))), pubkey(key)));";
    let (scripts, lines) = copy(|source| {
        assert_eq!(source.matches(fixed).count(), 1);
        assert_eq!(source.matches("byte[64] signature").count(), 1);
        Ok(source
            .replace(fixed, "require(checkSig(sig(signature), pubkey(key)));")
            .replace("byte[64] signature", "byte[65] signature"))
    });
    assert!(lines.contains(&"require(checkSig(sig(signature), pubkey(key)));".to_string()));
    let (tx, entries) =
        redirected_under_none(&scene_with(kit_of(scripts), 0x56), true, Some(scripts));
    tx.assert_accepted(&entries);
}

// ---------------------------------------------------------------------------
// Copies with one rule removed
// ---------------------------------------------------------------------------

const SOURCE: &str = "sigscheme.ag";

const SIGNATURE: Cut = Cut {
    text: "require(checkSig(sig(byte[65](byte[](signature + byte[1](0x01)))), pubkey(key)));",
    replacement: "",
    compiled: "require(checkSig(sig(byte[65](byte[](signature + byte[1](0x01)))), pubkey(key)));",
};
const VALUE: Cut = Cut {
    text: "require(next.value == self.value);",
    replacement: "unrestricted(next.value);",
    compiled: "require(tx.outputs[gen__next_output_idx].value == tx.inputs[this.activeInputIndex].value);",
};
/// Every `require` of the source.
const CUTS: [&Cut; 2] = [&SIGNATURE, &VALUE];
