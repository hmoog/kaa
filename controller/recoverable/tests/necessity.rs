//! Each `require` of `contracts/recoverable.ag` is there for a reason, and
//! the tests can tell.
//!
//! Every case compiles a copy of the contracts with one `require` taken
//! out and lays out one transaction twice: against the shipped script,
//! which must refuse it at the controller's input and nowhere else, and
//! against the copy, which must accept every input of it. The two scripts
//! differ in that one line, so that line is what refuses. A copy is
//! another script, so each case opens its own outputs.
//!
//! | Rule | Entry | Test | What gets through without it |
//! | --- | --- | --- | --- |
//! | `require(spend.co_spent());` | `spend` | `without_the_spend_rule_the_spend_path_asks_for_nobody` | A payment with nothing beside the controller: no spend controller has seen it. |
//! | `require(recovery.co_spent());` | `recover` | `without_the_recovery_rule_anybody_replaces_both_names` | A recovery with nothing beside the controller. A stranger installs two names of their own and then pays. |
//! | `require(tx.outputs[0].scriptPubKey == tx.inputs[0].scriptPubKey);` | `spend` | `without_the_pin_the_spend_path_moves_the_account` | A spend in which the account comes back naming another controller. The recovery controller has no say any more. |
//! | `require(next_spend != zero);` | `recover` | `without_the_zero_rules_a_recovery_installs_zero_and_that_path_opens_for_nothing` | A recovery that installs zero in the spend slot. No input opens the spend path afterwards. |
//! | `require(next_recovery != zero);` | `recover` | the same test | A recovery that installs zero in the recovery slot. No input opens the recovery path afterwards. |
//! | `require(next.value == self.value);` | `spend` | `without_the_value_rules_the_controllers_value_leaves_on_either_path` | A spend that pays part of the controller's value to whoever builds it. |
//! | `require(next.value == self.value);` | `recover` | the same test | A recovery that does the same. |
//! | `require(OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex);` | `spend` | `the_index_rules_fix_one_layout_and_guard_nothing_else` | A spend whose successor stands at another output index. Nothing else: no transaction was found in which anybody gains by it. |
//! | the same text | `recover` | the same test | A recovery whose successor stands at another output index. Nothing else, as above. |
//!
//! `every_require_of_the_source_is_in_the_table` counts the `require`s of
//! the source against this table.
//!
//! The value rule cannot simply be cut. The compiler refuses an entry
//! that says nothing about the value of its successor, so the copy says
//! `unrestricted(next.value);` in its place.
//!
//! Rules that are no `require` and cannot be taken out here: the
//! controller comes back as exactly one output, and that output holds the
//! controller's script with the names the entry gives it. The compiler
//! writes them for `emits next: Recoverable`. See
//! `on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`
//! and `a_recovery_installs_the_names_its_witness_gives` in
//! `tests/paths.rs`.
//!
//! **Both slots hold a fixture that checks nothing here**
//! (`tests/contracts/open.ag`). Anybody can build every transaction
//! below, so each refusal is the recoverable controller's own.
//!
//! Every result is an execution in Rusty Kaspa's script engine with
//! covenant rules on. That is not acceptance by a node. Nothing is
//! submitted anywhere.

mod common;

use std::{collections::BTreeMap, fmt, fs, path::Path, sync::OnceLock};

use common::*;
use kaa_account::{AccountState, Result};
use kaa_controller_recoverable::{RecoverableKit, RecoverableState, SOURCES, Scripts};
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, UtxoEntry},
};

// ---------------------------------------------------------------------------
// Copies with one rule removed
// ---------------------------------------------------------------------------

const SOURCE: &str = "recoverable.ag";

/// One `require` of `recoverable.ag`, and how a copy goes without it.
#[derive(Debug)]
struct Cut {
    /// The rule as the source spells it.
    text: &'static str,
    /// How often that text stands in the source.
    count: usize,
    /// The entry in which it is cut.
    entry: &'static str,
    /// What the copy holds in its place.
    replacement: &'static str,
    /// The line of generated Silverscript that the rule compiles to. The
    /// copy's Silverscript is the shipped one without this line.
    compiled: &'static str,
}

impl fmt::Display for Cut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` in entry `{}`", self.text, self.entry)
    }
}

const SPEND_RULE: Cut = Cut {
    text: "require(spend.co_spent());",
    count: 1,
    entry: "spend",
    replacement: "",
    compiled: "require(OpCovInputCount(spend) > 0);",
};
const RECOVERY_RULE: Cut = Cut {
    text: "require(recovery.co_spent());",
    count: 1,
    entry: "recover",
    replacement: "",
    compiled: "require(OpCovInputCount(recovery) > 0);",
};
const PIN: Cut = Cut {
    text: "require(tx.outputs[0].scriptPubKey == tx.inputs[0].scriptPubKey);",
    count: 1,
    entry: "spend",
    replacement: "",
    compiled: "require(tx.outputs[0].scriptPubKey == tx.inputs[0].scriptPubKey);",
};
const NO_ZERO_SPEND: Cut = Cut {
    text: "require(next_spend != zero);",
    count: 1,
    entry: "recover",
    replacement: "",
    compiled: "require(next_spend != zero);",
};
const NO_ZERO_RECOVERY: Cut = Cut {
    text: "require(next_recovery != zero);",
    count: 1,
    entry: "recover",
    replacement: "",
    compiled: "require(next_recovery != zero);",
};

/// The value rule stands once in each entry. The compiler insists that an
/// entry mentions the value of what it emits, so the rule is replaced and
/// not just removed.
const VALUE_TEXT: &str = "require(next.value == self.value);";
const VALUE_COMPILED: &str = "require(tx.outputs[gen__next_output_idx].value == tx.inputs[this.activeInputIndex].value);";
const VALUE_IN_SPEND: Cut =
    Cut { text: VALUE_TEXT, count: 2, entry: "spend", replacement: "unrestricted(next.value);", compiled: VALUE_COMPILED };
const VALUE_IN_RECOVER: Cut = Cut { entry: "recover", ..VALUE_IN_SPEND };

/// The index rule stands once in each entry.
const INDEX_TEXT: &str = "require(OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex);";
const INDEX_IN_SPEND: Cut = Cut { text: INDEX_TEXT, count: 2, entry: "spend", replacement: "", compiled: INDEX_TEXT };
const INDEX_IN_RECOVER: Cut = Cut { entry: "recover", ..INDEX_IN_SPEND };

/// Every `require` of the source.
const CUTS: [&Cut; 9] = [
    &INDEX_IN_SPEND,
    &SPEND_RULE,
    &PIN,
    &VALUE_IN_SPEND,
    &INDEX_IN_RECOVER,
    &RECOVERY_RULE,
    &NO_ZERO_SPEND,
    &NO_ZERO_RECOVERY,
    &VALUE_IN_RECOVER,
];

/// Where entry declarations start in the source.
const ENTRY: &str = "\n    entry ";

impl Cut {
    /// Where in `source` the rule stands that this cut removes. The text
    /// must stand in the source exactly as often as stated, and exactly
    /// once in the entry, so that a stale cut cannot silently do nothing.
    fn place(&self, source: &str) -> Result<usize> {
        let found: Vec<usize> = source.match_indices(self.text).map(|(at, _)| at).collect();
        if found.len() != self.count {
            return Err(format!("{SOURCE} holds `{}` {} times, not {}", self.text, found.len(), self.count).into());
        }
        // The entry a place belongs to is the last one declared before it.
        let entry_of = |at: usize| {
            let before = &source[..at];
            before.rfind(ENTRY).map(|start| before[start + ENTRY.len()..].split('(').next().unwrap_or_default())
        };
        let here: Vec<usize> = found.into_iter().filter(|at| entry_of(*at) == Some(self.entry)).collect();
        match here[..] {
            [at] => Ok(at),
            _ => Err(format!("entry `{}` of {SOURCE} holds `{}` {} times, not once", self.entry, self.text, here.len()).into()),
        }
    }

    /// `source` with the rule replaced.
    fn apply(&self, source: &str) -> Result<String> {
        let at = self.place(source)?;
        Ok(format!("{}{}{}", &source[..at], self.replacement, &source[at + self.text.len()..]))
    }

    /// Assert that the copy's generated Silverscript is the shipped one
    /// without the one line this rule compiles to, in this entry, so that
    /// a cut cannot silently do more.
    fn assert_cuts_one_line(&self, copy: &str) {
        let (shipped, copy) = (entries_of(shipped_silverscript()), entries_of(copy));
        assert_eq!(shipped.keys().collect::<Vec<_>>(), copy.keys().collect::<Vec<_>>(), "the copy without {self} has other entries");
        for (entry, lines) in &shipped {
            let mut expected = lines.clone();
            if entry == self.entry {
                let at = expected
                    .iter()
                    .position(|line| line == self.compiled)
                    .unwrap_or_else(|| panic!("the shipped entry `{entry}` does not hold `{}`", self.compiled));
                expected.remove(at);
            }
            assert_eq!(copy[entry], expected, "the copy without {self} differs in entry `{entry}` by more than that line");
        }
    }
}

/// The lines of generated Silverscript by the entry they stand in. What
/// stands before the first entry is filed under the empty name.
fn entries_of(silverscript: &str) -> BTreeMap<String, Vec<String>> {
    let mut entries: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current = String::new();
    for line in silverscript.lines().map(str::trim) {
        if let Some(declaration) = line.strip_prefix("entry ") {
            current = declaration.split('(').next().unwrap_or_default().to_string();
        }
        entries.entry(current.clone()).or_default().push(line.to_string());
    }
    entries
}

/// The Silverscript the compiler wrote for the recoverable controller of
/// the copy compiled in `work`.
fn silverscript(work: &Path) -> String {
    fs::read_to_string(work.join("build/recoverable/sil/Recoverable.sil")).unwrap()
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

/// The scripts with one rule of `recoverable.ag` removed, in a kit that
/// also knows the fixture. Whatever is opened with it is not a controller
/// of this package.
fn weakened(cut: &Cut) -> RecoverableKit<'static> {
    assert!(SOURCES.contains(&SOURCE));
    let work = tempfile::tempdir().unwrap();
    let copy = Scripts::compile_edited(work.path(), |name, source| if name == SOURCE { cut.apply(&source) } else { Ok(source) })
        .unwrap_or_else(|error| panic!("no copy without {cut}: {error}"));
    cut.assert_cuts_one_line(&silverscript(work.path()));
    // Leaked so that the kit can outlive this function. Tests only.
    let weak = kit_of(Box::leak(Box::new(copy)));
    // A copy is another script: the same names give another output script.
    let names = RecoverableState { spend: Hash::from_bytes([1; 32]), recovery: Hash::from_bytes([2; 32]) };
    assert_ne!(weak.recoverable_script(&names).unwrap(), kit().recoverable_script(&names).unwrap());
    weak
}

/// The scene with the shipped scripts and the scene with a copy that
/// lacks one rule.
fn shipped_and_without(cut: &Cut) -> (Scene, Scene) {
    (scene(), scene_with(weakened(cut)))
}

type Built = (Transaction, Vec<UtxoEntry>);

#[test]
fn every_require_of_the_source_is_in_the_table() {
    // Shows: the cuts of this file are all the `require`s of
    // `recoverable.ag`, each at a place of its own. A rule added to the
    // source fails here until it has a case.
    let source = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts").join(SOURCE)).unwrap();
    let rules = source.lines().filter(|line| line.trim_start().starts_with("require(")).count();
    assert_eq!(rules, CUTS.len());
    assert_eq!(source.matches("require(").count(), CUTS.len(), "a `require` stands where this file does not look");
    let mut places: Vec<usize> = CUTS.iter().map(|cut| cut.place(&source).unwrap()).collect();
    places.sort();
    places.dedup();
    assert_eq!(places.len(), CUTS.len());
    // Every entry is one of the two the cuts name.
    assert_eq!(source.matches(ENTRY).count(), 2);
    for entry in ["spend", "recover"] {
        assert_eq!(source.matches(&format!("{ENTRY}{entry}(")).count(), 1);
    }
}

// ---------------------------------------------------------------------------
// The rules that ask for the two named outputs
// ---------------------------------------------------------------------------

#[test]
fn without_the_spend_rule_the_spend_path_asks_for_nobody() {
    // Shows: `require(spend.co_spent());` is what ties the spend path to
    // the spend controller. The transaction is the account, the
    // controller on its spend path and an asset, which leaves to whoever
    // built it. Nothing stands where the spend controller would. In these
    // tests the spend controller is a fixture that anybody could put
    // there. The copy does not ask for it, so it would pass by a spend
    // controller that verifies a signature just as well.
    let unseen = |scene: &Scene| scene.payment(None).build();
    let (shipped, weak) = shipped_and_without(&SPEND_RULE);
    let (tx, entries) = unseen(&shipped);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    let (tx, entries) = unseen(&weak);
    assert_accepted(&tx, &entries);
}

#[test]
fn without_the_recovery_rule_anybody_replaces_both_names() {
    // Shows: `require(recovery.co_spent());` is what ties the recovery
    // path to the recovery controller. The transaction is a coin that
    // pays the fee and the controller on its recovery path, coming back
    // with two names a stranger picked.
    let theirs = |scene: &Scene| RecoverableState { spend: scene.unnamed.id, recovery: scene.unnamed.id };
    let takeover = |scene: &Scene| scene.recovery(&theirs(scene), None).build();
    let (shipped, weak) = shipped_and_without(&RECOVERY_RULE);
    let (tx, entries) = takeover(&shipped);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    let (tx, entries) = takeover(&weak);
    assert_accepted(&tx, &entries);

    // From there on the stranger's output opens both paths of the copy,
    // and the account's asset leaves beside it.
    let names = theirs(&weak);
    let taken = Scene { controller: weak.controller.successor(&names, &tx, AT_CONTROLLER).unwrap(), ..weak };
    let (tx, entries) = taken.payment(Some(&taken.unnamed)).build();
    assert_accepted(&tx, &entries);
}

// ---------------------------------------------------------------------------
// The rule that holds the account in place
// ---------------------------------------------------------------------------

#[test]
fn without_the_pin_the_spend_path_moves_the_account() {
    // Shows: `require(tx.outputs[0].scriptPubKey ==
    // tx.inputs[0].scriptPubKey);` is what keeps the account naming this
    // controller on the spend path. The transaction is a payment beside
    // the spend controller in which the account comes back naming another
    // controller. The account's own script allows that.
    let elsewhere = |scene: &Scene| AccountState::naming(scene.unnamed.id);
    let moving = |scene: &Scene| {
        let mut layout = scene.payment(Some(&scene.spender));
        layout.inputs[AT_ACCOUNT] = Extra::account(&scene.kit, &scene.account, elsewhere(scene).controller);
        layout.outputs[AT_ACCOUNT] = account_output(&scene.kit, &scene.account, &elsewhere(scene));
        layout.build()
    };
    let (shipped, weak) = shipped_and_without(&PIN);
    let (tx, entries) = moving(&shipped);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    let (tx, entries) = moving(&weak);
    assert_accepted(&tx, &entries);

    // In the copy the account has left. It is spent beside the controller
    // it now names, and neither the copy nor the recovery controller the
    // owner chose is in the transaction.
    let moved = weak.account.successor(&elsewhere(&weak), &tx).unwrap();
    let asset = deposit(&weak.kit, moved.id, 0x52, 10 * KAS);
    let (tx, entries) = direct_payment(&weak.kit, &moved, &weak.unnamed, &asset).build();
    assert_accepted(&tx, &entries);
}

// ---------------------------------------------------------------------------
// The rules about zero
// ---------------------------------------------------------------------------

#[test]
fn without_the_zero_rules_a_recovery_installs_zero_and_that_path_opens_for_nothing() {
    // Shows: `require(next_spend != zero);` and `require(next_recovery !=
    // zero);` each stop a recovery that installs zero in one slot. No
    // input counts as an input of covenant zero, so the path that names
    // zero has no input that opens it.
    let zero = Hash::default();
    for (cut, in_spend_slot) in [(&NO_ZERO_SPEND, true), (&NO_ZERO_RECOVERY, false)] {
        let zeroed = |scene: &Scene| {
            let names = scene.controller.state;
            if in_spend_slot { RecoverableState { spend: zero, ..names } } else { RecoverableState { recovery: zero, ..names } }
        };
        let zeroing = |scene: &Scene| scene.recovery(&zeroed(scene), Some(&scene.recoverer)).build();
        let (shipped, weak) = shipped_and_without(cut);
        let (tx, entries) = zeroing(&shipped);
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
        let (tx, entries) = zeroing(&weak);
        assert_accepted(&tx, &entries);

        // Afterwards the path that names zero takes nothing: not the
        // output it used to name, not another one, and not an ordinary
        // coin, whose covenant ID reads as zero.
        let names = zeroed(&weak);
        let controller = weak.controller.successor(&names, &tx, AT_CONTROLLER).unwrap();
        let recoverer = weak.recoverer.successor(&tx, AT_NAMED);
        let closed = Scene { controller, recoverer, ..weak };
        if in_spend_slot {
            for beside in [None, Some(&closed.spender), Some(&closed.unnamed)] {
                let (tx, entries) = closed.payment(beside).build();
                assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
            }
            let mut beside_a_coin = closed.payment(None);
            let (coin, change) = payer();
            beside_a_coin.inputs.push(coin);
            beside_a_coin.outputs.push(change);
            let (tx, entries) = beside_a_coin.build();
            assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
        } else {
            // Every recovery here holds an ordinary coin: the one that
            // pays the fee.
            let again = closed.renamed(closed.unnamed.id);
            for beside in [None, Some(&closed.recoverer), Some(&closed.unnamed)] {
                let (tx, entries) = closed.recovery(&again, beside).build();
                assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
            }
        }
    }

    // What the two rules do not stop. They refuse one value: the one a
    // name holds when nobody set it. The shipped script accepts a
    // recovery that installs any other 32 bytes, and a name that no
    // output carries closes its path just as zero would. What a name
    // leads to cannot be checked by this script. Whoever writes the names
    // of a recovery vouches for them.
    let shipped = scene();
    let nothing = Hash::from_bytes([0x99; 32]);
    let dead = RecoverableState { spend: nothing, recovery: nothing };
    let (tx, entries) = shipped.recovery(&dead, Some(&shipped.recoverer)).build();
    assert_accepted(&tx, &entries);
    let controller = shipped.controller.successor(&dead, &tx, AT_CONTROLLER).unwrap();
    let recoverer = shipped.recoverer.successor(&tx, AT_NAMED);
    let closed = Scene { controller, recoverer, ..shipped };
    let (tx, entries) = closed.payment(Some(&closed.spender)).build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    let (tx, entries) = closed.recovery(&closed.renamed(closed.unnamed.id), Some(&closed.recoverer)).build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
}

// ---------------------------------------------------------------------------
// The rules about the controller's value
// ---------------------------------------------------------------------------

/// A payment beside the spend controller that also takes 1 KAS out of the
/// controller and pays it to whoever built the transaction.
fn spend_that_takes(scene: &Scene) -> Built {
    let mut layout = scene.payment(Some(&scene.spender));
    let last = layout.outputs.len() - 1;
    layout.outputs[AT_CONTROLLER].value -= KAS;
    layout.outputs[last].value += KAS;
    layout.build()
}

/// A recovery beside the recovery controller that also takes 1 KAS out of
/// the controller and pays it to whoever built the transaction.
fn recovery_that_takes(scene: &Scene) -> Built {
    let mut layout = scene.recovery(&scene.renamed(scene.unnamed.id), Some(&scene.recoverer));
    layout.outputs[AT_CONTROLLER].value -= KAS;
    layout.outputs[0].value += KAS;
    layout.build()
}

#[test]
fn without_the_value_rules_the_controllers_value_leaves_on_either_path() {
    // Shows: `require(next.value == self.value);` in each entry is what
    // keeps the controller's value in the controller on that entry's
    // path. Each of the two is cut by itself. The path of the entry that
    // lost the rule lets the value go, and the other path still refuses.
    let shipped = scene();
    for built in [spend_that_takes(&shipped), recovery_that_takes(&shipped)] {
        assert_refused_by(&built.0, &built.1, &[AT_CONTROLLER]);
    }

    let weak = scene_with(weakened(&VALUE_IN_SPEND));
    let (tx, entries) = spend_that_takes(&weak);
    assert_accepted(&tx, &entries);
    let (tx, entries) = recovery_that_takes(&weak);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);

    let weak = scene_with(weakened(&VALUE_IN_RECOVER));
    let (tx, entries) = recovery_that_takes(&weak);
    assert_accepted(&tx, &entries);
    let (tx, entries) = spend_that_takes(&weak);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);

    // The compiler does not let the rule simply go. An entry must say
    // something about the value of what it emits, so the copies above
    // say in so many words that the value is free.
    for cut in [&VALUE_IN_SPEND, &VALUE_IN_RECOVER] {
        let bare = Cut { replacement: "", ..*cut };
        let work = tempfile::tempdir().unwrap();
        let compiled =
            Scripts::compile_edited(work.path(), |name, source| if name == SOURCE { bare.apply(&source) } else { Ok(source) });
        let error = compiled.err().expect("an entry that does not mention its successor's value compiled").to_string();
        assert!(error.contains(&format!("entry `Recoverable::{}` must reference output value `next.value`", cut.entry)), "{error}");
    }
}

// ---------------------------------------------------------------------------
// The rules about the successor's index
// ---------------------------------------------------------------------------

/// A layout with the successor of the controller and the successor of the
/// fixture beside it in each other's places. Each is still admitted by its
/// own input. The fixture does not care where its successor stands.
fn misplaced(mut layout: Layout) -> Layout {
    layout.outputs.swap(AT_CONTROLLER, AT_NAMED);
    layout
}

#[test]
fn the_index_rules_fix_one_layout_and_guard_nothing_else() {
    // Shows: `require(OpAuthOutputIdx(this.activeInputIndex, 0) ==
    // this.activeInputIndex);` puts the successor at the output with the
    // index the controller is spent at. Without it the successor stands
    // at another output, and that is all. No transaction was found in
    // which anybody gains by that. The rule is kept so that a transaction
    // of this controller has one layout, which is what the library and a
    // reader of a transaction rely on.
    let misplaced_spend = |scene: &Scene| misplaced(scene.payment(Some(&scene.spender)));
    let misplaced_recovery = |scene: &Scene| misplaced(scene.recovery(&scene.renamed(scene.unnamed.id), Some(&scene.recoverer)));
    let shipped = scene();
    for layout in [misplaced_spend(&shipped), misplaced_recovery(&shipped)] {
        let (tx, entries) = layout.build();
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }

    // Each of the two is cut by itself. The path of the entry that lost
    // the rule takes the other layout, and the other path still refuses
    // it.
    let weak = scene_with(weakened(&INDEX_IN_SPEND));
    let (tx, entries) = misplaced_spend(&weak).build();
    assert_accepted(&tx, &entries);
    // The library looks for the successor at the index its controller was
    // spent at, and finds the fixture's.
    assert!(weak.controller.successor(&weak.controller.state, &tx, AT_CONTROLLER).is_err());
    let (tx, entries) = misplaced_recovery(&weak).build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);

    // What was tried on the spend path of that copy. Every other rule
    // follows the successor to where it stands: another name, a lower
    // value, an account that moves and a missing spend controller are
    // refused as before. This is a list of attempts, not a proof.
    let names = weak.controller.state;
    let mut renamed = misplaced_spend(&weak);
    let other = RecoverableState { recovery: weak.unnamed.id, ..names };
    renamed.outputs[AT_NAMED] = recoverable_output(&weak.kit, &weak.controller, &other, AT_CONTROLLER);
    let mut lowered = misplaced_spend(&weak);
    lowered.outputs[AT_NAMED].value -= KAS;
    lowered.outputs[3].value += KAS;
    let mut moving = misplaced_spend(&weak);
    let elsewhere = AccountState::naming(weak.unnamed.id);
    moving.inputs[AT_ACCOUNT] = Extra::account(&weak.kit, &weak.account, elsewhere.controller);
    moving.outputs[AT_ACCOUNT] = account_output(&weak.kit, &weak.account, &elsewhere);
    let unseen = misplaced(weak.payment(Some(&weak.unnamed)));
    for attempt in [renamed, lowered, moving, unseen] {
        let (tx, entries) = attempt.build();
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }

    let weak = scene_with(weakened(&INDEX_IN_RECOVER));
    let next = weak.renamed(weak.unnamed.id);
    let (tx, entries) = misplaced_recovery(&weak).build();
    assert_accepted(&tx, &entries);
    assert!(weak.controller.successor(&next, &tx, AT_CONTROLLER).is_err());
    let (tx, entries) = misplaced_spend(&weak).build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);

    // What was tried on the recovery path of that copy: other names than
    // the witness gives, a zero name, a lower value and a missing
    // recovery controller are refused as before.
    let mut renamed = misplaced_recovery(&weak);
    renamed.outputs[AT_NAMED] = recoverable_output(&weak.kit, &weak.controller, &weak.controller.state, AT_CONTROLLER);
    let zeroed = misplaced(weak.recovery(&RecoverableState { spend: Hash::default(), ..next }, Some(&weak.recoverer)));
    let mut lowered = misplaced_recovery(&weak);
    lowered.outputs[AT_NAMED].value -= KAS;
    lowered.outputs[0].value += KAS;
    let unseen = misplaced(weak.recovery(&next, Some(&weak.unnamed)));
    for attempt in [renamed, zeroed, lowered, unseen] {
        let (tx, entries) = attempt.build();
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }
}
