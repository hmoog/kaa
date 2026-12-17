//! Each `require` of `contracts/policy.ag` is there for a reason, and the tests can tell.
//!
//! Every case compiles a copy of the contracts with one `require` taken out and lays out one
//! transaction twice: against the shipped script, which must refuse it at the controller's input
//! and nowhere else, and against the copy, which must accept every input of it. The two scripts
//! differ in that one line, so that line is what refuses. A copy is another script, so each case
//! opens its own outputs.
//!
//! | Rule | Entry | Test | What gets through without it |
//! | --- | --- | --- | --- |
//! | `require(int(caller_ref) % 2 == 1);` | `spend` | `without_the_rule_that_its_caller_is_only_spent_the_spend_path_moves_the_account` | A spend in which the account comes back naming another controller. The recovery controller has no say over it afterwards. |
//! | `require(OpTxInputScriptSigSubstr(OpCovInputIdx(spend, 0), 0, 3) == ...);` | `spend` | `without_the_spend_rule_the_spend_path_asks_nobody` | A payment with nothing beside the controller: no spend controller has seen it. |
//! | `require(next.value == self.value);` | `spend` | `without_the_value_rules_the_controllers_value_leaves_on_either_path` | A spend that pays part of the controller's value to whoever builds it. |
//! | `require(OpTxInputScriptSigSubstr(OpCovInputIdx(recovery, 0), 0, 3) == ...);` | `recover` | `without_the_recovery_rule_anybody_replaces_both_names` | A recovery with nothing beside the controller. A stranger installs two names of their own and then pays. |
//! | `require(next.value == self.value);` | `recover` | the same test | A recovery that does the same. |
//!
//! `every_require_of_the_source_is_in_the_table` counts the `require`s of the source against this
//! table.
//!
//! The recover entry also works out what it asks its controller: about a change if its caller is
//! changed or the policy itself is, and about a spend otherwise. Those lines are no `require`, and
//! two more tests take each half out, in a chain of two levels where the lower level's spend
//! controller is asked:
//!
//! - `without_its_callers_change_passed_on_a_lower_spend_controller_moves_the_account`: a copy that
//!   never passes its caller's change on.
//! - `without_its_own_change_passed_on_a_lower_spend_controller_replaces_the_names`: a copy that
//!   does not count its own change.
//!
//! Where a successor stands is no rule of the script: it is the one output bound to its input, at
//! any index. Every rule follows it there
//! (`the_successor_stands_at_any_output_and_every_rule_follows_it`).
//!
//! The value rule cannot simply be cut. The compiler refuses an entry that says nothing about the
//! value of its successor, so the copy says `unrestricted(next.value);` in its place.
//!
//! Rules that are no `require` and cannot be taken out here: the controller comes back as exactly
//! one output, and that output holds the controller's script with the names the entry gives it. The
//! compiler writes them for `emits next: Policy`. See
//! `on_either_path_the_controller_comes_back_as_one_output_of_its_own_script` and
//! `a_recovery_installs_the_names_its_witness_gives` in `tests/paths.rs`.
//!
//! **Every slot holds a fixture that checks nothing here** (`tests/contracts/open.ag`), or another
//! recovery policy. Anybody can build every transaction below, so each refusal is the recovery
//! policy's own.
//!
//! Every result is an execution in Rusty Kaspa's script engine with covenant rules on. That is not
//! acceptance by a node. Nothing is submitted anywhere.

mod common;

use std::{collections::BTreeMap, fmt, fs, path::Path, sync::OnceLock};

use common::*;
use kaa_core_account::{Account, AccountOperation::ChangeController};
use kaa_devkit_argent::{Controller, Kit, LiveExt};
use kaa_devkit_wallet::{Live, Result};
use kaa_examples_policy_recovery::{Recoverable, Recovery};
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, UtxoEntry},
};

/// One `require` of `policy.ag`, and how a copy goes without it.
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
    /// The line of generated Silverscript that the rule compiles to. The copy's Silverscript is
    /// the shipped one without this line.
    compiled: &'static str,
}

impl fmt::Display for Cut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` in entry `{}`", self.text, self.entry)
    }
}

impl Cut {
    /// Where in `source` the rule stands that this cut removes. The text must stand in the source
    /// exactly as often as stated, and exactly once in the entry, so that a stale cut cannot
    /// silently do nothing.
    fn place(&self, source: &str) -> Result<usize> {
        let found: Vec<usize> = source.match_indices(self.text).map(|(at, _)| at).collect();
        if found.len() != self.count {
            return Err(format!(
                "{SOURCE} holds `{}` {} times, not {}",
                self.text,
                found.len(),
                self.count
            )
            .into());
        }
        // The entry a place belongs to is the last one declared before it.
        let entry_of = |at: usize| {
            let before = &source[..at];
            before
                .rfind(ENTRY)
                .map(|start| before[start + ENTRY.len()..].split('(').next().unwrap_or_default())
        };
        let here: Vec<usize> =
            found.into_iter().filter(|at| entry_of(*at) == Some(self.entry)).collect();
        match here[..] {
            [at] => Ok(at),
            _ => Err(format!(
                "entry `{}` of {SOURCE} holds `{}` {} times, not once",
                self.entry,
                self.text,
                here.len()
            )
            .into()),
        }
    }

    /// `source` with the rule replaced.
    fn apply(&self, source: &str) -> Result<String> {
        let at = self.place(source)?;
        Ok(format!("{}{}{}", &source[..at], self.replacement, &source[at + self.text.len()..]))
    }

    /// Assert that the copy's generated Silverscript is the shipped one without the one line this
    /// rule compiles to, in this entry, so that a cut cannot silently do more.
    fn assert_cuts_one_line(&self, copy: &str) {
        let (shipped, copy) = (entries_of(shipped_silverscript()), entries_of(copy));
        assert_eq!(
            shipped.keys().collect::<Vec<_>>(),
            copy.keys().collect::<Vec<_>>(),
            "the copy without {self} has other entries"
        );
        for (entry, lines) in &shipped {
            let mut expected = lines.clone();
            if entry == self.entry {
                let at =
                    expected.iter().position(|line| line == self.compiled).unwrap_or_else(|| {
                        panic!("the shipped entry `{entry}` does not hold `{}`", self.compiled)
                    });
                expected.remove(at);
            }
            assert_eq!(
                copy[entry], expected,
                "the copy without {self} differs in entry `{entry}` by more than that line"
            );
        }
    }
}

/// The lines of generated Silverscript by the entry they stand in. What stands before the first
/// entry is filed under the empty name.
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

/// The Silverscript the compiler wrote for the recovery policy of the copy compiled in `work`.
fn silverscript(work: &Path) -> String {
    fs::read_to_string(work.join("build/policy/sil/Policy.sil")).unwrap()
}

/// The Silverscript of a copy with nothing removed.
fn shipped_silverscript() -> &'static str {
    static BUILT: OnceLock<String> = OnceLock::new();
    BUILT.get_or_init(|| {
        let work = tempfile::tempdir().unwrap();
        Recoverable::CONTRACTS.compile_edited(work.path(), |_, source| Ok(source)).unwrap();
        silverscript(work.path())
    })
}

/// The scripts with one rule of `policy.ag` removed, in a kit that also knows the fixture. Whatever
/// is opened with it is not a controller of this crate.
fn weakened(cut: &Cut) -> Kit<'static> {
    assert!(Recoverable::CONTRACTS.sources.contains(&SOURCE));
    let work = tempfile::tempdir().unwrap();
    let copy =
        Recoverable::CONTRACTS
            .compile_edited(work.path(), |name, source| {
                if name == SOURCE { cut.apply(&source) } else { Ok(source) }
            })
            .unwrap_or_else(|error| panic!("no copy without {cut}: {error}"));
    cut.assert_cuts_one_line(&silverscript(work.path()));
    // Leaked so that the kit can outlive this function. Tests only.
    let weak = kit_of(Box::leak(Box::new(copy)));
    // A copy is another script: the same names give another output script.
    let names = Recoverable {
        spend: Hash::from_bytes([1; 32]),
        recovery: Recovery::Controller(Hash::from_bytes([2; 32])),
    };
    assert_ne!(names.script_public_key(&weak).unwrap(), names.script_public_key(&kit()).unwrap());
    weak
}

/// The scene with the shipped scripts and the scene with a copy that lacks one rule.
fn shipped_and_without(cut: &Cut) -> (Scene, Scene) {
    (scene(), scene_with(weakened(cut)))
}

type Built = (Transaction, Vec<UtxoEntry>);

#[test]
fn every_require_of_the_source_is_in_the_table() {
    // Shows: the cuts of this file are all the `require`s of `policy.ag`, each at a place of its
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
fn without_the_spend_rule_the_spend_path_asks_nobody() {
    // Shows: the rule that the spend controller receives the reference to the policy is what ties
    // the spend path to it. The transaction is the account, the controller on its spend path and a
    // coin, which leaves to whoever built it. Nothing stands where the spend controller would. In
    // these tests the spend controller is a fixture that anybody could put there. The copy does not
    // ask it, so it would pass by a spend controller that verifies a signature just as well.
    let unseen = |scene: &Scene| scene.payment(None).build();
    let (shipped, weak) = shipped_and_without(&SPEND_RULE);
    let (tx, entries) = unseen(&shipped);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    let (tx, entries) = unseen(&weak);
    tx.assert_accepted(&entries);
}

#[test]
fn without_the_recovery_rule_anybody_replaces_both_names() {
    // Shows: the rule that the recovery controller receives the reference to the policy is what
    // ties the recovery path to it. The transaction is a coin that pays the fee and the controller
    // on its recovery path, coming back with two names a stranger picked.
    let theirs = |scene: &Scene| Recoverable {
        spend: scene.unnamed.id,
        recovery: Recovery::Controller(scene.unnamed.id),
    };
    let takeover = |scene: &Scene| scene.recovery(&theirs(scene), None).build();
    let (shipped, weak) = shipped_and_without(&RECOVERY_RULE);
    let (tx, entries) = takeover(&shipped);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    let (tx, entries) = takeover(&weak);
    tx.assert_accepted(&entries);

    // From there on the stranger's output opens both paths of the copy, and the coin at the
    // account's address leaves beside it.
    let names = theirs(&weak);
    let taken = Scene { controller: weak.controller.successor(&names, &tx).unwrap(), ..weak };
    let (tx, entries) = taken.payment(Some(&taken.unnamed)).build();
    tx.assert_accepted(&entries);
}

// ---------------------------------------------------------------------------
// The rule that holds the account in place
// ---------------------------------------------------------------------------

#[test]
fn without_the_rule_that_its_caller_is_only_spent_the_spend_path_moves_the_account() {
    // Shows: `require(int(caller_ref) % 2 == 1);` is what keeps the account naming this controller
    // on the spend path. The transaction is a payment beside the spend controller in which the
    // account comes back naming another controller. The account's own script allows that, and holds
    // the controller's witness to the reference to the account, which says changed.
    let elsewhere = |scene: &Scene| scene.kit.framework.account(scene.unnamed.id).unwrap();
    let moving = |scene: &Scene| {
        let mut layout = scene.payment(Some(&scene.spender));
        layout.inputs[AT_ACCOUNT] =
            Extra::account(&scene.account, ChangeController(elsewhere(scene).controller));
        layout.outputs[AT_ACCOUNT] =
            scene.account.successor_output(&elsewhere(scene), AT_ACCOUNT).unwrap();
        layout.inputs[AT_CONTROLLER] =
            Extra::spending_asked(&scene.kit, &scene.controller, caller_at(AT_ACCOUNT, true));
        layout.build()
    };
    let (shipped, weak) = shipped_and_without(&ONLY_SPENT);
    let (tx, entries) = moving(&shipped);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    let (tx, entries) = moving(&weak);
    tx.assert_accepted(&entries);

    // In the copy the account has left. It is spent beside the controller it now names, and neither
    // the copy nor the recovery controller the owner chose is in the transaction.
    let moved = weak.account.successor(&elsewhere(&weak), &tx).unwrap();
    let coin = weak.kit.deposit(moved.id, 0x52, 10 * KAS);
    let (tx, entries) = direct_payment(&weak.kit, &moved, &weak.unnamed, &coin).build();
    tx.assert_accepted(&entries);
}

/// The scripts with `from` of `policy.ag` replaced by `to`, in a kit that also knows the fixture.
fn edited(from: &str, to: &str) -> Kit<'static> {
    let work = tempfile::tempdir().unwrap();
    let copy = Recoverable::CONTRACTS
        .compile_edited(work.path(), |name, source| {
            Ok(if name == SOURCE {
                assert_eq!(source.matches(from).count(), 1, "`{from}` must occur exactly once");
                source.replace(from, to)
            } else {
                source
            })
        })
        .unwrap();
    assert_ne!(silverscript(work.path()), shipped_silverscript());
    // Leaked so that the kit can outlive this function. Tests only.
    kit_of(Box::leak(Box::new(copy)))
}

/// An account behind two levels: its controller names a fixture for spending and a second recovery
/// policy for recovery, which names fixtures of its own.
struct Two {
    kit: Kit<'static>,
    account: kaa_devkit_wallet::Live<Account>,
    first: Live<Recoverable>,
    second: Live<Recoverable>,
    /// The output the second level names for spending.
    lower_spender: Fixture,
    /// An output nobody names.
    unnamed: Fixture,
}

fn two(kit: Kit<'static>) -> Two {
    let (spender, lower_spender, lower_recoverer, unnamed) = (
        Fixture::open(&kit, 0x71),
        Fixture::open(&kit, 0x72),
        Fixture::open(&kit, 0x73),
        Fixture::open(&kit, 0x74),
    );
    let second =
        open_recoverable(&kit, 0x82, lower_spender.id, Recovery::Controller(lower_recoverer.id));
    let first = open_recoverable(&kit, 0x81, spender.id, Recovery::Controller(second.id));
    let account = kit.open_account(0x91, first.id);
    Two { kit, account, first, second, lower_spender, unnamed }
}

impl Two {
    /// The account at input 0, coming back naming `controller`, the first level on its recovery
    /// path at input 1, coming back holding `next`, the second level on its spend path at input 2
    /// and its spend controller at input 3. A coin of whoever builds it pays the fee. The first
    /// level reads the true reference to the account, and the second level reads `caller_ref` as
    /// the reference to the first. The second level asks its spend controller about a spend.
    fn through_the_lower_spend_path(
        &self,
        controller: Hash,
        next: &Recoverable,
        caller_ref: kaa_core_account::CallerRef,
    ) -> Built {
        let kit = &self.kit;
        let state = kit.framework.account(controller).unwrap();
        let moved = controller != self.account.state.controller;
        Layout::paired(vec![
            (
                Extra::account(&self.account, ChangeController(controller)),
                self.account.successor_output(&state, AT_ACCOUNT).unwrap(),
            ),
            (
                Extra::recovering_asked(kit, &self.first, next, caller_at(0, moved)),
                self.first.back(kit, next, 1),
            ),
            (
                Extra::spending_asked(kit, &self.second, caller_ref),
                self.second.back(kit, &self.second.state, 2),
            ),
            (self.lower_spender.input_asked(caller_at(2, false)), self.lower_spender.output(3)),
            payer(),
        ])
        .build()
    }
}

#[test]
fn without_its_callers_change_passed_on_a_lower_spend_controller_moves_the_account() {
    // Shows: the recover entry passes its caller's change on. The account comes back naming another
    // controller, the first level takes its recovery path with its names as they are, and the
    // second level takes its spend path beside its spend controller. The shipped first level asks
    // the second about a change. Asked about a spend, the first level refuses, and asked about a
    // change, the second does: its spend path answers none. A copy that asks about a spend whatever
    // its caller says lets the lower level's spend controller move the account.
    let moving = |scene: &Two, changed: bool| {
        let names = scene.first.state;
        scene.through_the_lower_spend_path(scene.unnamed.id, &names, caller_at(1, changed))
    };
    let shipped = two(kit());
    let (tx, entries) = moving(&shipped, false);
    tx.assert_refused_by(&entries, &[1]);
    let (tx, entries) = moving(&shipped, true);
    tx.assert_refused_by(&entries, &[2]);

    let weak = two(edited(CALLERS_CHANGE, "int spent = 1;"));
    let (tx, entries) = moving(&weak, false);
    tx.assert_accepted(&entries);
}

#[test]
fn without_its_own_change_passed_on_a_lower_spend_controller_replaces_the_names() {
    // Shows: the recover entry counts its own change. The account comes back as it is, the first
    // level takes its recovery path and comes back naming another spend controller, and the second
    // level takes its spend path beside its spend controller. The shipped first level asks the
    // second about a change, as above. A copy that does not count its own change lets the lower
    // level's spend controller replace the names of the level above it.
    let renaming = |scene: &Two, changed: bool| {
        let next = Recoverable { spend: scene.unnamed.id, ..scene.first.state };
        let controller = scene.account.state.controller;
        scene.through_the_lower_spend_path(controller, &next, caller_at(1, changed))
    };
    let shipped = two(kit());
    let (tx, entries) = renaming(&shipped, false);
    tx.assert_refused_by(&entries, &[1]);
    let (tx, entries) = renaming(&shipped, true);
    tx.assert_refused_by(&entries, &[2]);

    let weak = two(edited(OWN_CHANGE, ""));
    let (tx, entries) = renaming(&weak, false);
    tx.assert_accepted(&entries);

    // What both copies leave alone: with nothing changed, the lower level's spend controller pays
    // from the account through the shipped scripts too. That is what a lower level is for.
    let names = shipped.first.state;
    let controller = shipped.account.state.controller;
    let (tx, entries) =
        shipped.through_the_lower_spend_path(controller, &names, caller_at(1, false));
    tx.assert_accepted(&entries);
}

// ---------------------------------------------------------------------------
// The rules about the controller's value
// ---------------------------------------------------------------------------

/// A payment beside the spend controller that also takes 1 KAS out of the controller and pays it to
/// whoever built the transaction.
fn spend_that_takes(scene: &Scene) -> Built {
    let mut layout = scene.payment(Some(&scene.spender));
    let last = layout.outputs.len() - 1;
    layout.outputs[AT_CONTROLLER].value -= KAS;
    layout.outputs[last].value += KAS;
    layout.build()
}

/// A recovery beside the recovery controller that also takes 1 KAS out of the controller and pays
/// it to whoever built the transaction.
fn recovery_that_takes(scene: &Scene) -> Built {
    let mut layout = scene.recovery(&scene.renamed(scene.unnamed.id), Some(&scene.recoverer));
    layout.outputs[AT_CONTROLLER].value -= KAS;
    layout.outputs[0].value += KAS;
    layout.build()
}

#[test]
fn without_the_value_rules_the_controllers_value_leaves_on_either_path() {
    // Shows: `require(next.value == self.value);` in each entry is what keeps the controller's
    // value in the controller on that entry's path. Each of the two is cut by itself. The path of
    // the entry that lost the rule lets the value go, and the other path still refuses.
    let shipped = scene();
    for built in [spend_that_takes(&shipped), recovery_that_takes(&shipped)] {
        built.0.assert_refused_by(&built.1, &[AT_CONTROLLER]);
    }

    let weak = scene_with(weakened(&VALUE_IN_SPEND));
    let (tx, entries) = spend_that_takes(&weak);
    tx.assert_accepted(&entries);
    let (tx, entries) = recovery_that_takes(&weak);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    let weak = scene_with(weakened(&VALUE_IN_RECOVER));
    let (tx, entries) = recovery_that_takes(&weak);
    tx.assert_accepted(&entries);
    let (tx, entries) = spend_that_takes(&weak);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    // The compiler does not let the rule simply go. An entry must say something about the value of
    // what it emits, so the copies above say in so many words that the value is free.
    for cut in [&VALUE_IN_SPEND, &VALUE_IN_RECOVER] {
        let bare = Cut { replacement: "", ..*cut };
        let work = tempfile::tempdir().unwrap();
        let compiled = Recoverable::CONTRACTS.compile_edited(work.path(), |name, source| {
            if name == SOURCE { bare.apply(&source) } else { Ok(source) }
        });
        let error = compiled
            .expect_err("an entry that does not mention its successor's value compiled")
            .to_string();
        assert!(
            error.contains(&format!(
                "entry `Policy::{}` must reference output value `next.value`",
                cut.entry
            )),
            "{error}"
        );
    }
}

// ---------------------------------------------------------------------------
// Where the successor stands
// ---------------------------------------------------------------------------

/// A layout with the successor of the controller and the successor of the fixture beside it in each
/// other's places. Each is still bound to its own input.
fn misplaced(mut layout: Layout) -> Layout {
    layout.outputs.swap(AT_CONTROLLER, AT_NAMED);
    layout
}

#[test]
fn the_successor_stands_at_any_output_and_every_rule_follows_it() {
    // Shows: the script asks nothing about the index of its successor. With the successor of the
    // controller and the successor of the fixture beside it in each other's places, a spend and a
    // recovery pass, and the library finds the successor where it stands. Every other rule follows
    // the successor there: another name, a lower value, an account that moves and a missing named
    // controller are refused as they are with the successor at the controller's index. This is a
    // list of attempts, not a proof.
    let misplaced_spend = |scene: &Scene| misplaced(scene.payment(Some(&scene.spender)));
    let misplaced_recovery = |scene: &Scene| {
        misplaced(scene.recovery(&scene.renamed(scene.unnamed.id), Some(&scene.recoverer)))
    };
    let scene = scene();
    let names = scene.controller.state;
    let (tx, entries) = misplaced_spend(&scene).build();
    tx.assert_accepted(&entries);
    assert_eq!(
        scene.controller.successor(&names, &tx).unwrap().coin.outpoint.index as usize,
        AT_NAMED
    );
    let next = scene.renamed(scene.unnamed.id);
    let (tx, entries) = misplaced_recovery(&scene).build();
    tx.assert_accepted(&entries);
    assert_eq!(
        scene.controller.successor(&next, &tx).unwrap().coin.outpoint.index as usize,
        AT_NAMED
    );

    // On the spend path.
    let mut renamed = misplaced_spend(&scene);
    let other = Recoverable { recovery: Recovery::Controller(scene.unnamed.id), ..names };
    renamed.outputs[AT_NAMED] = scene.controller.back(&scene.kit, &other, AT_CONTROLLER);
    let mut lowered = misplaced_spend(&scene);
    lowered.outputs[AT_NAMED].value -= KAS;
    lowered.outputs[3].value += KAS;
    let mut moving = misplaced_spend(&scene);
    let elsewhere = scene.kit.framework.account(scene.unnamed.id).unwrap();
    moving.inputs[AT_ACCOUNT] =
        Extra::account(&scene.account, ChangeController(elsewhere.controller));
    moving.outputs[AT_ACCOUNT] = scene.account.successor_output(&elsewhere, AT_ACCOUNT).unwrap();
    moving.inputs[AT_CONTROLLER] =
        Extra::spending_asked(&scene.kit, &scene.controller, caller_at(AT_ACCOUNT, true));
    let unseen = misplaced(scene.payment(Some(&scene.unnamed)));
    for attempt in [renamed, lowered, moving, unseen] {
        let (tx, entries) = attempt.build();
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }

    // On the recovery path: other names than the witness gives, a lower value and a missing
    // recovery controller.
    let mut renamed = misplaced_recovery(&scene);
    renamed.outputs[AT_NAMED] = scene.controller.back(
        &scene.kit,
        &Recoverable { recovery: Recovery::Controller(scene.unnamed.id), ..next },
        AT_CONTROLLER,
    );
    let mut lowered = misplaced_recovery(&scene);
    lowered.outputs[AT_NAMED].value -= KAS;
    lowered.outputs[0].value += KAS;
    let unseen = misplaced(scene.recovery(&next, Some(&scene.unnamed)));
    for attempt in [renamed, lowered, unseen] {
        let (tx, entries) = attempt.build();
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
}

// ---------------------------------------------------------------------------
// Copies with one rule removed
// ---------------------------------------------------------------------------

const SOURCE: &str = "policy.ag";

/// The spend path's rule that the spend controller receives the reference to the policy: as only
/// spent, by the input the policy stands at.
const SPEND_TEXT: &str = "require(OpTxInputScriptSigSubstr(OpCovInputIdx(spend, 0), 0, 3) == byte[](byte[1](0x02) + OpNum2Bin(2 * this.activeInputIndex + 1, 2)));";
const SPEND_RULE: Cut =
    Cut { text: SPEND_TEXT, count: 1, entry: "spend", replacement: "", compiled: SPEND_TEXT };
/// The recovery path's rule that the recovery controller receives the reference to the policy: as
/// changed or as only spent, by the input the policy stands at.
const RECOVERY_TEXT: &str = "require(OpTxInputScriptSigSubstr(OpCovInputIdx(recovery, 0), 0, 3) == byte[](byte[1](0x02) + OpNum2Bin(2 * this.activeInputIndex + spent, 2)));";
const RECOVERY_RULE: Cut = Cut {
    text: RECOVERY_TEXT,
    count: 1,
    entry: "recover",
    replacement: "",
    compiled: RECOVERY_TEXT,
};
/// The spend path answers a caller that is only spent.
const ONLY_SPENT_TEXT: &str = "require(int(caller_ref) % 2 == 1);";
const ONLY_SPENT: Cut = Cut {
    text: ONLY_SPENT_TEXT,
    count: 1,
    entry: "spend",
    replacement: "",
    compiled: ONLY_SPENT_TEXT,
};

/// The value rule stands once in each entry. The compiler insists that an entry mentions the value
/// of what it emits, so the rule is replaced and not just removed.
const VALUE_TEXT: &str = "require(next.value == self.value);";
const VALUE_COMPILED: &str =
    "require(tx.outputs[gen__next_output_idx].value == tx.inputs[this.activeInputIndex].value);";
const VALUE_IN_SPEND: Cut = Cut {
    text: VALUE_TEXT,
    count: 2,
    entry: "spend",
    replacement: "unrestricted(next.value);",
    compiled: VALUE_COMPILED,
};
const VALUE_IN_RECOVER: Cut = Cut { entry: "recover", ..VALUE_IN_SPEND };

/// Every `require` of the source.
const CUTS: [&Cut; 5] =
    [&ONLY_SPENT, &SPEND_RULE, &VALUE_IN_SPEND, &RECOVERY_RULE, &VALUE_IN_RECOVER];

/// Where entry declarations start in the source.
const ENTRY: &str = "\n    entry ";

// ---------------------------------------------------------------------------
// What the recovery path asks
// ---------------------------------------------------------------------------

/// The line of the recover entry that reads the caller's change.
const CALLERS_CHANGE: &str = "int spent = int(caller_ref) % 2;";
/// The lines of the recover entry that count the policy's own change.
const OWN_CHANGE: &str = "if (tx.outputs[OpAuthOutputIdx(this.activeInputIndex, 0)].scriptPubKey != tx.inputs[this.activeInputIndex].scriptPubKey) {
            spent = 0;
        }";
