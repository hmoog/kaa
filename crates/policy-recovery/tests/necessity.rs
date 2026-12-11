//! Each `require` of `contracts/policy.ag` is there for a reason, and the
//! tests can tell.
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
//! | `require(tx.outputs[OpAuthOutputIdx(this.activeInputIndex - 1, 0)].scriptPubKey == tx.inputs[this.activeInputIndex - 1].scriptPubKey);` | `spend` | `without_the_pin_the_spend_path_moves_the_account` | A spend in which the account comes back naming another controller. The recovery controller has no say over it afterwards. The copy keeps the `if (this.activeInputIndex > 0)` around the rule, with nothing in it. |
//! | `require(next.value == self.value);` | `spend` | `without_the_value_rules_the_controllers_value_leaves_on_either_path` | A spend that pays part of the controller's value to whoever builds it. |
//! | `require(next.value == self.value);` | `recover` | the same test | A recovery that does the same. |
//!
//! `every_require_of_the_source_is_in_the_table` counts the `require`s of
//! the source against this table.
//!
//! Two more tests say what the rule about the input before the controller
//! rests on. `with_input_0_refused_a_repair_through_a_lower_level_needs_one_more_input`
//! compares the condition around it with a copy that refuses input 0
//! instead. `with_a_decoy_at_the_accounts_index_the_pin_holds_the_real_successor`
//! puts an output with the account's script at output 0 and the account's
//! real successor further back: the pin finds the real one by its binding.
//!
//! Where a successor stands is no rule of the script: it is the one output
//! bound to its input, at any index. Every rule follows it there
//! (`the_successor_stands_at_any_output_and_every_rule_follows_it`).
//!
//! The value rule cannot simply be cut. The compiler refuses an entry
//! that says nothing about the value of its successor, so the copy says
//! `unrestricted(next.value);` in its place.
//!
//! Rules that are no `require` and cannot be taken out here: the
//! controller comes back as exactly one output, and that output holds the
//! controller's script with the names the entry gives it. The compiler
//! writes them for `emits next: Policy`. See
//! `on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`
//! and `a_recovery_installs_the_names_its_witness_gives` in
//! `tests/paths.rs`.
//!
//! **Both slots hold a fixture that checks nothing here**
//! (`tests/contracts/open.ag`), except in the test of the condition, whose
//! repairs are signed by key chains of kaa-sigscheme-ots. Anybody can
//! build every other transaction below, so each refusal is the
//! recovery policy's own.
//!
//! Every result is an execution in Rusty Kaspa's script engine with
//! covenant rules on. That is not acceptance by a node. Nothing is
//! submitted anywhere.

mod common;
mod keys;

use std::{collections::BTreeMap, fmt, fs, path::Path, sync::OnceLock};

use common::*;
use kaa_devkit_argent::{AccountCoin, Controller, Result};
use kaa_policy_recovery::{Kit, Recoverable, RecoverableState, Recovery, SOURCES, Scripts};
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};

// ---------------------------------------------------------------------------
// Copies with one rule removed
// ---------------------------------------------------------------------------

const SOURCE: &str = "policy.ag";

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
const PIN_TEXT: &str = "require(tx.outputs[OpAuthOutputIdx(this.activeInputIndex - 1, 0)].scriptPubKey == tx.inputs[this.activeInputIndex - 1].scriptPubKey);";
const PIN: Cut =
    Cut { text: PIN_TEXT, count: 1, entry: "spend", replacement: "", compiled: PIN_TEXT };

/// The value rule stands once in each entry. The compiler insists that an
/// entry mentions the value of what it emits, so the rule is replaced and
/// not just removed.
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
const CUTS: [&Cut; 5] = [&SPEND_RULE, &PIN, &VALUE_IN_SPEND, &RECOVERY_RULE, &VALUE_IN_RECOVER];

/// Where entry declarations start in the source.
const ENTRY: &str = "\n    entry ";

impl Cut {
    /// Where in `source` the rule stands that this cut removes. The text
    /// must stand in the source exactly as often as stated, and exactly
    /// once in the entry, so that a stale cut cannot silently do nothing.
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

    /// Assert that the copy's generated Silverscript is the shipped one
    /// without the one line this rule compiles to, in this entry, so that
    /// a cut cannot silently do more.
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

/// The Silverscript the compiler wrote for the recovery policy of the
/// copy compiled in `work`.
fn silverscript(work: &Path) -> String {
    fs::read_to_string(work.join("build/policy/sil/Policy.sil")).unwrap()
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

/// The scripts with one rule of `policy.ag` removed, in a kit that also
/// knows the fixture. Whatever is opened with it is not a controller of
/// this crate.
fn weakened(cut: &Cut) -> Kit<'static> {
    assert!(SOURCES.contains(&SOURCE));
    let work = tempfile::tempdir().unwrap();
    let copy = Scripts::compile_edited(work.path(), |name, source| {
        if name == SOURCE { cut.apply(&source) } else { Ok(source) }
    })
    .unwrap_or_else(|error| panic!("no copy without {cut}: {error}"));
    cut.assert_cuts_one_line(&silverscript(work.path()));
    // Leaked so that the kit can outlive this function. Tests only.
    let weak = kit_of(Box::leak(Box::new(copy)));
    // A copy is another script: the same names give another output script.
    let names = RecoverableState {
        spend: Hash::from_bytes([1; 32]),
        recovery: Recovery::Controller(Hash::from_bytes([2; 32])),
    };
    assert_ne!(
        Recoverable::script(&weak, &names).unwrap(),
        Recoverable::script(&kit(), &names).unwrap()
    );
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
    // `policy.ag`, each at a place of its own. A rule added to the source
    // fails here until it has a case.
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
fn without_the_spend_rule_the_spend_path_asks_for_nobody() {
    // Shows: `require(spend.co_spent());` is what ties the spend path to
    // the spend controller. The transaction is the account, the
    // controller on its spend path and a coin, which leaves to whoever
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
    let theirs = |scene: &Scene| RecoverableState {
        spend: scene.unnamed.id,
        recovery: Recovery::Controller(scene.unnamed.id),
    };
    let takeover = |scene: &Scene| scene.recovery(&theirs(scene), None).build();
    let (shipped, weak) = shipped_and_without(&RECOVERY_RULE);
    let (tx, entries) = takeover(&shipped);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    let (tx, entries) = takeover(&weak);
    assert_accepted(&tx, &entries);

    // From there on the stranger's output opens both paths of the copy,
    // and the coin at the account's address leaves beside it.
    let names = theirs(&weak);
    let taken = Scene {
        controller: weak.controller.successor(&names, &tx, AT_CONTROLLER).unwrap(),
        ..weak
    };
    let (tx, entries) = taken.payment(Some(&taken.unnamed)).build();
    assert_accepted(&tx, &entries);
}

// ---------------------------------------------------------------------------
// The rule that holds the account in place
// ---------------------------------------------------------------------------

#[test]
fn without_the_pin_the_spend_path_moves_the_account() {
    // Shows: the pin, `require(tx.outputs[OpAuthOutputIdx(0,
    // 0)].scriptPubKey == tx.inputs[0].scriptPubKey);` with the controller
    // at input 1, is what keeps the account naming this controller on the
    // spend path. The transaction is a payment beside
    // the spend controller in which the account comes back naming another
    // controller. The account's own script allows that.
    let elsewhere = |scene: &Scene| scene.kit.account(scene.unnamed.id).unwrap();
    let moving = |scene: &Scene| {
        let mut layout = scene.payment(Some(&scene.spender));
        layout.inputs[AT_ACCOUNT] = Extra::account(&scene.account, elsewhere(scene).controller);
        layout.outputs[AT_ACCOUNT] = account_output(&scene.account, &elsewhere(scene));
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
    let moved = weak.account.successor(&elsewhere(&weak), &tx, 0).unwrap();
    let coin = deposit(&weak.kit, moved.id, 0x52, 10 * KAS);
    let (tx, entries) = direct_payment(&weak.kit, &moved, &weak.unnamed, &coin).build();
    assert_accepted(&tx, &entries);
}

/// The condition around the pin as the source spells it, and the pin
/// inside it.
const CONDITION: &str = "if (this.activeInputIndex > 0) {
            require(tx.outputs[OpAuthOutputIdx(this.activeInputIndex - 1, 0)].scriptPubKey == tx.inputs[this.activeInputIndex - 1].scriptPubKey);
        }";

/// What stands beside the four parts of the repair below, if anything.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fifth {
    Nothing,
    /// A coin of whoever pays the fee, whose change comes back to its own
    /// script. It belongs to no covenant, so the engine counts no output
    /// for it.
    Coin,
    /// The fixture that checks nothing: a covenant input that comes back as
    /// it was.
    Fixture,
}

#[test]
fn with_input_0_refused_a_repair_through_a_lower_level_needs_one_more_input() {
    // Shows what the condition around the pin is for. At input 0 nothing
    // stands before the controller, and no account that names it can be
    // in the transaction. A copy that refuses input 0 instead
    // (`require(this.activeInputIndex > 0);` before the pin) costs fewer
    // bytes and refuses no transaction that moves an account. But a level
    // on its spend path then needs an input right before it whose first
    // authorized output holds the script it had.
    //
    // The repair: the account, the first level on its recovery path, the
    // second level on its spend path and the second level's key chain,
    // whose guard moves on. The account must stand right before the first
    // level, and nothing else comes back as it was. In all 24 orders the
    // copy refuses at least one input. The shipped script accepts the two
    // orders with the second level at input 0, which is where the signing
    // library puts it. Parts are numbered: 0 the account, 1 the first
    // level, 2 the second level, 3 its key chain, 4 a coin or a fixture.
    let work = tempfile::tempdir().unwrap();
    let refusing_input_0 = Scripts::compile_edited(work.path(), |name, source| {
        Ok(if name == SOURCE {
            assert_eq!(source.matches(CONDITION).count(), 1);
            source.replace(
                CONDITION,
                "require(this.activeInputIndex > 0);
        require(tx.outputs[OpAuthOutputIdx(this.activeInputIndex - 1, 0)].scriptPubKey == tx.inputs[this.activeInputIndex - 1].scriptPubKey);",
            )
        } else {
            source
        })
    })
    .unwrap();
    let copy: &'static Scripts = Box::leak(Box::new(refusing_input_0));
    let (shipped_bytes, copy_bytes) =
        (scripts().script_bytes().unwrap(), copy.script_bytes().unwrap());
    println!("recovery policy: shipped {shipped_bytes} bytes, refusing input 0 {copy_bytes} bytes");
    assert!(copy_bytes < shipped_bytes);

    let accepted = |scripts: &'static Scripts, fifth: Fifth| {
        let ots = keys::ots_scripts();
        let kits = keys::Kits {
            rec: scripts.kit(&[&ots.ots, open_fixture()]).unwrap(),
            ots: ots.kit(&[&scripts.recoverable]).unwrap(),
        };
        let kit = &kits.rec;
        let fresh = keys::Keys::open(&kits, 0x93);
        let second_keys = keys::Keys::open(&kits, 0x92);
        let second = open_recoverable(kit, 0x92, second_keys.id(), Recovery::Never);
        let first_keys = keys::Keys::open(&kits, 0x91);
        let first = open_recoverable(kit, 0x91, first_keys.id(), Recovery::Controller(second.id));
        let account = open_account_naming(kit, 0x91, first.id);
        let next =
            RecoverableState { spend: fresh.id(), recovery: Recovery::Controller(second.id) };
        let fixture = Fixture::open(kit, 0x95);
        let part = |which: usize, at: usize| match which {
            0 => (
                Extra::account(&account, account.account.controller),
                back(&account.coin, account.coin.utxo.script_public_key.clone(), account.id, at),
            ),
            1 => {
                (Extra::recovering(kit, &first, &next), recoverable_output(kit, &first, &next, at))
            }
            2 => {
                (Extra::spending(kit, &second), recoverable_output(kit, &second, &second.state, at))
            }
            3 => second_keys.by_hand(&kits, at),
            _ if fifth == Fifth::Coin => payer(),
            _ => (fixture.input(), fixture.output(at)),
        };
        let parts = if fifth == Fifth::Nothing { 4 } else { 5 };
        let mut accepted = vec![];
        for order in orders(parts) {
            let place = |which: usize| order.iter().position(|part| *part == which).unwrap();
            let (mut tx, entries) = Layout::paired(
                order.iter().enumerate().map(|(at, which)| part(*which, at)).collect(),
            )
            .build();
            second_keys.sign_exactly(&kits, &mut tx, &entries, place(3), place(0));
            if (0..entries.len()).all(|index| run(&tx, &entries, index).is_ok()) {
                accepted.push(order.clone());
            }
        }
        accepted
    };
    let mut shipped = accepted(scripts(), Fifth::Nothing);
    shipped.sort();
    assert_eq!(shipped, [vec![2, 0, 1, 3], vec![2, 3, 0, 1]]);
    assert!(accepted(copy, Fifth::Nothing).is_empty());
    // A coin of whoever pays the fee does not help the copy: it belongs to
    // no covenant, so the engine counts no output for it, and the second
    // level right after it refuses. Beside a covenant input that comes back
    // as it was, the fixture, the copy has layouts: the second level right
    // after it.
    assert!(accepted(copy, Fifth::Coin).is_empty());
    let with_fixture = accepted(copy, Fifth::Fixture);
    assert!(!with_fixture.is_empty());
    assert!(with_fixture.iter().all(|order| order.windows(2).any(|pair| pair == [4, 2])));
}

#[test]
fn with_a_decoy_at_the_accounts_index_the_pin_holds_the_real_successor() {
    // Shows: the pin finds the account's successor by its binding, not by
    // its place. A decoy, an output outside every covenant that holds the
    // account's script as it was, stands at output 0, the account's
    // index, and in four other places. The account's real successor
    // stands elsewhere. Naming another controller, it is refused by the
    // controller wherever the two stand. Naming this controller, the
    // transaction passes, and the library finds the real successor and
    // lays the controller in.
    let scene = scene();
    let kit = &scene.kit;
    let account: &AccountCoin = &scene.account;
    let policy = scene.controller.spend_policy(kit).unwrap();
    let elsewhere = kit.account(scene.unnamed.id).unwrap();
    for (state, moved) in [(elsewhere, true), (account.account, false)] {
        let payer = ordinary_coin(0xe1, 3 * KAS);
        let inputs = vec![
            Extra::account(account, state.controller),
            Extra::spending(kit, &scene.controller),
            scene.spender.input(),
            Extra::ordinary(payer),
        ];
        // Parts: 0 the decoy, 1 the account's real successor, 2 the
        // controller's, 3 the fixture's, 4 the change.
        let parts = [
            TransactionOutput::new(
                account.coin.utxo.amount,
                account.coin.utxo.script_public_key.clone(),
            ),
            back(&account.coin, state.script_public_key(), account.id, AT_ACCOUNT),
            scene.controller_out(),
            scene.spender.output(AT_NAMED),
            pay(3 * KAS - RESERVE - FEE),
        ];
        for order in
            [[0, 2, 3, 1, 4], [1, 2, 3, 0, 4], [0, 2, 3, 4, 1], [2, 3, 1, 4, 0], [3, 1, 0, 2, 4]]
        {
            let outputs = order.iter().map(|part| parts[*part].clone()).collect();
            let (tx, entries) = Layout { inputs: inputs.clone(), outputs }.build();
            let real_at = order.iter().position(|part| *part == 1).unwrap();
            if moved {
                assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
                assert!(policy.check_laid_in(&tx, &entries, AT_CONTROLLER).is_err());
            } else {
                assert_accepted(&tx, &entries);
                policy.check_laid_in(&tx, &entries, AT_CONTROLLER).unwrap();
                assert_eq!(
                    account.successor(&state, &tx, AT_ACCOUNT).unwrap().coin.outpoint.index
                        as usize,
                    real_at
                );
            }
        }
    }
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
        let compiled = Scripts::compile_edited(work.path(), |name, source| {
            if name == SOURCE { bare.apply(&source) } else { Ok(source) }
        });
        let error = compiled
            .err()
            .expect("an entry that does not mention its successor's value compiled")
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

/// A layout with the successor of the controller and the successor of the
/// fixture beside it in each other's places. Each is still bound to its
/// own input.
fn misplaced(mut layout: Layout) -> Layout {
    layout.outputs.swap(AT_CONTROLLER, AT_NAMED);
    layout
}

#[test]
fn the_successor_stands_at_any_output_and_every_rule_follows_it() {
    // Shows: the script asks nothing about the index of its successor.
    // With the successor of the controller and the successor of the
    // fixture beside it in each other's places, a spend and a recovery
    // pass, and the library finds the successor where it stands. Every
    // other rule follows the successor there: another name, a lower
    // value, an account that moves and a missing named controller are
    // refused as they are with the successor at the controller's index.
    // This is a list of attempts, not a proof.
    let misplaced_spend = |scene: &Scene| misplaced(scene.payment(Some(&scene.spender)));
    let misplaced_recovery = |scene: &Scene| {
        misplaced(scene.recovery(&scene.renamed(scene.unnamed.id), Some(&scene.recoverer)))
    };
    let scene = scene();
    let names = scene.controller.state;
    let (tx, entries) = misplaced_spend(&scene).build();
    assert_accepted(&tx, &entries);
    assert_eq!(
        scene.controller.successor(&names, &tx, AT_CONTROLLER).unwrap().coin.outpoint.index
            as usize,
        AT_NAMED
    );
    let next = scene.renamed(scene.unnamed.id);
    let (tx, entries) = misplaced_recovery(&scene).build();
    assert_accepted(&tx, &entries);
    assert_eq!(
        scene.controller.successor(&next, &tx, AT_CONTROLLER).unwrap().coin.outpoint.index as usize,
        AT_NAMED
    );

    // On the spend path.
    let mut renamed = misplaced_spend(&scene);
    let other = RecoverableState { recovery: Recovery::Controller(scene.unnamed.id), ..names };
    renamed.outputs[AT_NAMED] =
        recoverable_output(&scene.kit, &scene.controller, &other, AT_CONTROLLER);
    let mut lowered = misplaced_spend(&scene);
    lowered.outputs[AT_NAMED].value -= KAS;
    lowered.outputs[3].value += KAS;
    let mut moving = misplaced_spend(&scene);
    let elsewhere = scene.kit.account(scene.unnamed.id).unwrap();
    moving.inputs[AT_ACCOUNT] = Extra::account(&scene.account, elsewhere.controller);
    moving.outputs[AT_ACCOUNT] = account_output(&scene.account, &elsewhere);
    let unseen = misplaced(scene.payment(Some(&scene.unnamed)));
    for attempt in [renamed, lowered, moving, unseen] {
        let (tx, entries) = attempt.build();
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }

    // On the recovery path: other names than the witness gives, a lower
    // value and a missing recovery controller.
    let mut renamed = misplaced_recovery(&scene);
    renamed.outputs[AT_NAMED] =
        recoverable_output(&scene.kit, &scene.controller, &names, AT_CONTROLLER);
    let mut lowered = misplaced_recovery(&scene);
    lowered.outputs[AT_NAMED].value -= KAS;
    lowered.outputs[0].value += KAS;
    let unseen = misplaced(scene.recovery(&next, Some(&scene.unnamed)));
    for attempt in [renamed, lowered, unseen] {
        let (tx, entries) = attempt.build();
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }
}
