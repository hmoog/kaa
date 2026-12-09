//! Each `require` in the two contracts is there for a reason, and the tests
//! can tell.
//!
//! Every case compiles a copy of the contracts with one `require` taken
//! out, then builds one concrete transaction against both. The real
//! contracts must refuse it, and the weakened copy must accept every input
//! of it. The two differ in that one line, so that line is what refuses.
//!
//! Every controller here is of the open test type, which checks nothing.
//! Nobody signs for an account below: whoever writes a transaction holds no
//! key but the one to their own coins. So each refusal is the account's own
//! or the address's own. Some rules are there for what a type may rely on.
//! The open type cannot show that, and those cases say in words what the
//! rule is for.
//!
//! This runs the script engine locally with covenant rules on. It is not
//! acceptance by a node.
//!
//! Checks with no attack found:
//!
//! - `require(id != zero);` in the account. It refuses a coin that holds
//!   the account's script and belongs to no covenant. The weakened copy
//!   refuses the same coin, because the compiler writes a rule of its own
//!   into every entry that emits a successor: the input must authorize
//!   exactly one output. An input outside every covenant authorizes none
//!   that the script engine counts. See
//!   `a_copy_of_the_account_outside_every_covenant_is_never_spent`.
//!
//! Rules that are no `require` and cannot be taken out here: the account
//! comes back as exactly one output, and that output holds the account's
//! script. The compiler writes both for `emits next: Account`. See
//! `the_lineage_stays_one_output_of_the_account_script`.

mod common;

use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::{Mutex, OnceLock, PoisonError},
};

use argent_runtime::state;
use common::*;
use kaa_account::{
    Account, AccountState, Coin, Framework, Kit,
    framework::{ACCOUNT, ADDRESS, SOURCES},
    genesis::verify_singleton_genesis,
};
use kaspa_consensus_core::{
    Hash,
    hashing::covenant_id::covenant_id,
    tx::{CovenantBinding, Transaction, TransactionOutput, UtxoEntry},
};

// ---------------------------------------------------------------------------
// Weakened copies
// ---------------------------------------------------------------------------

const ACCOUNT_SOURCE: &str = "account.ag";
const ADDRESS_SOURCE: &str = "address.ag";

/// Every `require` of the account, and what stands in its place in the
/// weakened copy. The compiler insists that an entry mentions the value of
/// what it emits, so the value rule is replaced and not just removed.
const ID_IS_NOT_ZERO: (&str, &str) = ("require(id != zero);", "");
const SUCCESSOR_AT_ITS_INDEX: (&str, &str) = ("require(OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex);", "");
const CONTROLLER_RIGHT_AFTER: (&str, &str) = ("require(OpInputCovenantId(this.activeInputIndex + 1) == controller);", "");
const NEXT_IS_NOT_ZERO: (&str, &str) = ("require(next_controller != zero);", "");
const VALUE_IS_KEPT: (&str, &str) = ("require(next.value == self.value);", "unrestricted(next.value);");
const ACCOUNT_CHECKS: [(&str, &str); 5] =
    [ID_IS_NOT_ZERO, SUCCESSOR_AT_ITS_INDEX, CONTROLLER_RIGHT_AFTER, NEXT_IS_NOT_ZERO, VALUE_IS_KEPT];

/// The one `require` of the address.
const ACCOUNT_IS_SPENT: (&str, &str) = ("require(account_id.co_spent());", "");

/// Compile a copy of the framework in which `from` in `file` became `to`.
///
/// The text must occur exactly once, so that a stale cut cannot silently do
/// nothing. The generated Silverscript of the copy must differ from the
/// checked-in one in exactly one line, so that a cut cannot silently do
/// more.
fn compile_without(file: &str, from: &str, to: &str) -> Framework {
    assert!(SOURCES.contains(&file), "{file} is no contract source");
    let directory = tempfile::tempdir().unwrap();
    let framework = Framework::compile_edited(directory.path(), |name, source| {
        if name != file {
            return Ok(source);
        }
        assert_eq!(source.matches(from).count(), 1, "`{from}` must occur exactly once in {file}");
        Ok(source.replace(from, to))
    })
    .unwrap_or_else(|error| panic!("the copy without `{from}` does not compile: {error}"));

    let generated = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts/generated");
    for (source, app, contract) in [(ACCOUNT_SOURCE, "account", "Account"), (ADDRESS_SOURCE, "address", "Address")] {
        let real = fs::read_to_string(generated.join(format!("{contract}.sil"))).unwrap();
        let copy = fs::read_to_string(directory.path().join("build").join(app).join("sil").join(format!("{contract}.sil"))).unwrap();
        let gone = real.lines().filter(|line| !copy.lines().any(|other| other == *line)).count();
        let new = copy.lines().filter(|line| !real.lines().any(|other| other == *line)).count();
        if source == file {
            assert_eq!(gone, 1, "the copy without `{from}` lost {gone} lines of {contract}.sil");
            assert!(new <= 1, "the copy without `{from}` gained {new} lines of {contract}.sil");
        } else {
            assert!(real == copy, "the copy without `{from}` changed {contract}.sil");
        }
    }
    framework
}

/// The copy of the framework without one check of `file`. Each copy is
/// compiled once and kept for the whole run.
fn weakened(file: &'static str, (from, to): (&'static str, &'static str)) -> &'static Framework {
    static BUILT: OnceLock<Mutex<BTreeMap<(&'static str, &'static str), &'static Framework>>> = OnceLock::new();
    let mut built = BUILT.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner);
    built.entry((file, from)).or_insert_with(|| Box::leak(Box::new(compile_without(file, from, to))))
}

/// What a case hands back: the transaction, what it spends, and the input
/// whose script has to refuse it.
type Attack = (Transaction, Vec<UtxoEntry>, usize);

/// Run `attack` against the real contracts, which must refuse it at the
/// input it names, and against the weakened copy, which must accept every
/// input. The attack builds its whole scene from the kit it is given: a
/// weakened script is another script, with other addresses.
fn admits(weak: &'static Framework, attack: impl Fn(&Kit<'static>) -> Attack) {
    let (tx, entries, index) = attack(&kit());
    assert_rejected(&tx, &entries, index);
    let (tx, entries, _) = attack(&kit_of(weak));
    assert_accepted(&tx, &entries);
}

/// The reverse finding: the weakened copy refuses `attack` as the real
/// contracts do, at the same input.
fn still_refuses(weak: &'static Framework, attack: impl Fn(&Kit<'static>) -> Attack) {
    for kit in [kit(), kit_of(weak)] {
        let (tx, entries, index) = attack(&kit);
        assert_rejected(&tx, &entries, index);
    }
}

/// An output that pays `value` to whoever wrote the transaction.
fn taken(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, other_script())
}

// ---------------------------------------------------------------------------
// The address
// ---------------------------------------------------------------------------

#[test]
fn a_coin_at_the_address_leaves_only_beside_its_account() {
    // The coin at the address is spent alone. Its account is not in the
    // transaction, so no controller is, and no type is asked.
    admits(weakened(ADDRESS_SOURCE, ACCOUNT_IS_SPENT), |kit| {
        let (account, _) = open_account(kit, 0x11);
        let coin = deposit(kit, account.id, 0x12, 5 * KAS);
        let (tx, entries) = raw(&[Extra::address(kit, account.id, coin)], &[taken(5 * KAS - FEE)]);
        (tx, entries, 0)
    });
}

// ---------------------------------------------------------------------------
// The account
// ---------------------------------------------------------------------------

#[test]
fn the_account_follows_only_the_controller_it_names() {
    // The account is spent beside one of its coins and nothing else, and
    // comes back naming a controller of the writer's. The coin sees its
    // account. No controller is in the transaction, so whatever its type
    // asks for, it is not asked. This check is the only thing between an
    // account and whoever writes that transaction.
    //
    // Why the controller must stand right after the account, and not just
    // anywhere among the inputs, cannot be shown with the open type: a
    // controller that holds no key reads the input before its own as the
    // account it serves. `crates/policy-recoverable/tests/relative.rs` runs
    // the account that asks for its controller anywhere, and a key that
    // spends moves it away from its recovery controller.
    admits(weakened(ACCOUNT_SOURCE, CONTROLLER_RIGHT_AFTER), |kit| {
        let (account, _) = open_account(kit, 0x21);
        let coin = deposit(kit, account.id, 0x22, 5 * KAS);
        let theirs = open_controller(kit, 0x23);
        let (tx, entries) = raw(
            &[Extra::account(kit, &account, theirs.id.as_bytes()), Extra::address(kit, account.id, coin)],
            &[account_output(kit, &account, &AccountState::naming(theirs.id), RESERVE, 0), taken(5 * KAS - FEE)],
        );
        (tx, entries, 0)
    });
}

#[test]
fn the_account_comes_back_at_the_output_of_its_own_index() {
    let weak = weakened(ACCOUNT_SOURCE, SUCCESSOR_AT_ITS_INDEX);

    // The account is input 0, output 0 is somebody's coin and the
    // account's successor is further back.
    admits(weak, |kit| {
        let (account, controller) = open_account(kit, 0x41);
        let coin = deposit(kit, account.id, 0x42, 5 * KAS);
        let (inputs, mut outputs) = honest(kit, &account, &controller, std::slice::from_ref(&coin), &[taken(5 * KAS - FEE)]);
        outputs.swap(0, 2);
        let (tx, entries) = raw(&inputs, &outputs);
        (tx, entries, 0)
    });

    // What the rule is for cannot be shown with the open type, where
    // nothing is signed. A type may authenticate "the script of the output
    // with the account's index" as the account's next state, as the spend
    // path of a recoverable policy does. That is sound only because the
    // account puts its successor there. Without the rule that output can be
    // a decoy: a coin outside every covenant that holds the script a signer
    // approved, while the real successor sits further back and names a
    // controller of whoever carries the signature. A type that reads only
    // the script of that output finds what was signed. Here is that layout,
    // with the account at input 0. The decoy holds the account's present
    // script, and the account leaves for another controller.
    // `crates/policy-recoverable/tests/necessity.rs` runs it against a
    // recoverable policy.
    admits(weak, |kit| {
        let (account, controller) = open_account(kit, 0x43);
        let theirs = open_controller(kit, 0x44);
        let decoy = TransactionOutput::new(KAS, account.coin.utxo.script_public_key.clone());
        let (tx, entries) = raw(
            &[
                Extra::account(kit, &account, theirs.id.as_bytes()),
                Extra::controller(&controller),
                Extra::ordinary(ordinary_coin(0x45, KAS + FEE)),
            ],
            &[
                decoy,
                controller_output(kit, &controller, 1),
                account_output(kit, &account, &AccountState::naming(theirs.id), RESERVE, 0),
            ],
        );
        (tx, entries, 0)
    });
}

#[test]
fn an_account_never_comes_to_name_zero() {
    let weak = weakened(ACCOUNT_SOURCE, NEXT_IS_NOT_ZERO);
    let zero = AccountState { controller: [0; 32] };

    // First step: the account is made to name zero. With the open type
    // anybody does it. Behind a real type it takes one careless approval.
    let zeroed = |kit: &Kit<'static>| {
        let (account, controller) = open_account(kit, 0x51);
        let (tx, entries) = raw(
            &[Extra::account(kit, &account, zero.controller), Extra::controller(&controller)],
            &[account_output(kit, &account, &zero, RESERVE, 0), controller_output(kit, &controller, 1)],
        );
        (account, tx, entries)
    };
    admits(weak, |kit| {
        let (_, tx, entries) = zeroed(kit);
        (tx, entries, 0)
    });

    // Second step, on the weakened copy, where the first one passes. Zero
    // is no output, and it is worse than a dead end: zero is what the
    // covenant ID of an input outside every covenant reads as. The account
    // now follows any coin at all. No controller is in this transaction.
    let copy = kit_of(weak);
    let (account, tx, _) = zeroed(&copy);
    let open = Account { id: account.id, coin: Coin::from_output(&tx, 0).unwrap(), state: zero };
    let coin = deposit(&copy, account.id, 0x52, 5 * KAS);
    let theirs = open_controller(&copy, 0x53);
    let (tx, entries) = raw(
        &[
            Extra::account(&copy, &open, theirs.id.as_bytes()),
            Extra::ordinary(ordinary_coin(0x54, KAS)),
            Extra::address(&copy, open.id, coin),
        ],
        &[account_output(&copy, &open, &AccountState::naming(theirs.id), RESERVE, 0), taken(6 * KAS - FEE)],
    );
    assert_accepted(&tx, &entries);
    // The same at another index: the coin right after the account is all
    // it asks for.
    let (tx, entries) = raw(
        &[
            Extra::ordinary(ordinary_coin(0x58, KAS)),
            Extra::account(&copy, &open, open.state.controller),
            Extra::ordinary(ordinary_coin(0x59, KAS)),
        ],
        &[taken(KAS - FEE), account_output(&copy, &open, &zero, RESERVE, 1), taken(KAS - FEE)],
    );
    assert_accepted(&tx, &entries);

    // What the rule does not reach, on the real contracts. It guards every
    // step of an account and cannot guard the start: a script does not run
    // when its output is funded. Anybody can fund an account that names
    // zero, and it follows any coin from its first transaction on. Nobody
    // is robbed by that. Whoever relies on an account checks how it began,
    // and the library's check refuses this one.
    let kit = kit();
    let start = state! { controller: zero.controller };
    let funded = kit.launch(&funding(0x55, 3, RESERVE + FEE), ordinary_unlock(), ACCOUNT, start, RESERVE, &[]).unwrap();
    assert!(Account::verify_genesis(&funded, &kit, &AccountState::naming(Hash::default())).is_err());
    let (id, coin) = verify_singleton_genesis(&funded, &Account::script(&kit, &zero).unwrap(), "account").unwrap();
    let open = Account { id, coin, state: zero };
    let theirs = open_controller(&kit, 0x56);
    let (tx, entries) = raw(
        &[Extra::account(&kit, &open, theirs.id.as_bytes()), Extra::ordinary(ordinary_coin(0x57, KAS))],
        &[account_output(&kit, &open, &AccountState::naming(theirs.id), RESERVE, 0), taken(KAS - FEE)],
    );
    assert_accepted(&tx, &entries);
}

#[test]
fn the_account_keeps_its_value() {
    let weak = weakened(ACCOUNT_SOURCE, VALUE_IS_KEPT);

    // The reserve is drained to one sompi, and whoever writes the
    // transaction takes the rest. With the open type the reserve is
    // anybody's in any case, so this shows the rule and not a theft. What
    // it is for: the account keeps its own reserve, whatever its type
    // signs or leaves unsigned, and whoever assembles a transaction cannot
    // shave it.
    admits(weak, |kit| {
        let (account, controller) = open_account(kit, 0x61);
        let (inputs, mut outputs) = honest(kit, &account, &controller, &[], &[taken(RESERVE - 1 - FEE)]);
        outputs[0].value = 1;
        let (tx, entries) = raw(&inputs, &outputs);
        (tx, entries, 0)
    });

    // The other direction: a coin's value is folded into the account
    // output. An account's funds are its coins. The account output holds
    // the reserve it was opened with, and the rule keeps it there.
    admits(weak, |kit| {
        let (account, controller) = open_account(kit, 0x62);
        let coin = deposit(kit, account.id, 0x63, 5 * KAS);
        let (inputs, mut outputs) = honest(kit, &account, &controller, std::slice::from_ref(&coin), &[]);
        outputs[0].value = RESERVE + 5 * KAS - FEE;
        let (tx, entries) = raw(&inputs, &outputs);
        (tx, entries, 0)
    });
}

// ---------------------------------------------------------------------------
// Checks with no attack found
// ---------------------------------------------------------------------------

#[test]
fn a_copy_of_the_account_outside_every_covenant_is_never_spent() {
    let weak = weakened(ACCOUNT_SOURCE, ID_IS_NOT_ZERO);

    // Anybody can pay to the account's script in an output that belongs to
    // no covenant. `require(id != zero);` refuses to run on such a coin.
    // The copy without it refuses too. Every entry that emits a successor
    // starts with the compiler's own rule, that the input authorizes
    // exactly one output, and an input outside every covenant authorizes
    // none that the script engine counts.
    //
    // The coin gets every chance here: it is input 0, the controller it
    // names is right after it, and output 0 holds its script and its
    // value.
    let orphan = |kit: &Kit<'static>| {
        let (account, controller) = open_account(kit, 0x71);
        let coin = Coin {
            outpoint: ordinary_coin(0x72, 0).outpoint,
            utxo: UtxoEntry::new(RESERVE, account.coin.utxo.script_public_key.clone(), 0, false, None),
        };
        (Account { coin, ..account }, controller)
    };

    // Output 0 belongs to no covenant either.
    still_refuses(weak, |kit| {
        let (copy, controller) = orphan(kit);
        let (inputs, mut outputs) = honest(kit, &copy, &controller, &[], &[]);
        outputs[0].covenant = None;
        let (tx, entries) = raw(&inputs, &outputs);
        assert_passes(&tx, &entries, 1);
        (tx, entries, 0)
    });

    // Output 0 starts a lineage of its own, authorized by the coin. The
    // binding is a valid one, and the controller beside it passes. The
    // engine does not count the first output of a lineage as authorized
    // the way a successor is.
    still_refuses(weak, |kit| {
        let (copy, controller) = orphan(kit);
        let (inputs, mut outputs) = honest(kit, &copy, &controller, &[], &[]);
        outputs[0].covenant = None;
        let started = covenant_id(copy.coin.outpoint, std::iter::once((0, &outputs[0])));
        outputs[0].covenant = Some(CovenantBinding::new(0, started));
        let (tx, entries) = raw(&inputs, &outputs);
        assert_passes(&tx, &entries, 1);
        (tx, entries, 0)
    });
}

// ---------------------------------------------------------------------------
// Rules that are no `require`
// ---------------------------------------------------------------------------

#[test]
fn the_lineage_stays_one_output_of_the_account_script() {
    // The address trusts any input that carries the account's ID. That is
    // sound while the ID is on one output and that output runs the account
    // script. No `require` in `account.ag` says so: the compiler writes
    // both rules for `emits next: Account`. So there is no line to take
    // out, and the rules hold in every weakened copy of the account as
    // well.
    let mut copies: Vec<(&str, Kit<'static>)> = vec![("the real contracts", kit())];
    copies.extend(ACCOUNT_CHECKS.iter().map(|cut| (cut.0, kit_of(weakened(ACCOUNT_SOURCE, *cut)))));
    for (name, kit) in &copies {
        let (account, controller) = open_account(kit, 0x81);
        let theirs = open_controller(kit, 0x82);
        let coin = deposit(kit, account.id, 0x83, 5 * KAS);
        let (inputs, honest_outputs) = honest(kit, &account, &controller, std::slice::from_ref(&coin), &[taken(5 * KAS - FEE)]);
        let refused = |outputs: &[TransactionOutput], what: &str| {
            let (tx, entries) = raw(&inputs, outputs);
            assert!(run(&tx, &entries, 0).is_err(), "{name}: the account accepts {what}");
            assert_rejected(&tx, &entries, 0);
        };
        let under_the_id = |script, value| TransactionOutput::with_covenant(value, script, Some(CovenantBinding::new(0, account.id)));

        // The honest transaction passes in every copy.
        let (tx, entries) = raw(&inputs, &honest_outputs);
        assert_accepted(&tx, &entries);

        // A second successor, the same as the first.
        let mut outputs = honest_outputs.clone();
        outputs.push(honest_outputs[0].clone());
        refused(&outputs, "two successors");

        // A second successor that names another controller. Each of the
        // two would release the coins at the account's address, under two
        // controllers.
        let mut outputs = honest_outputs.clone();
        outputs.push(account_output(kit, &account, &AccountState::naming(theirs.id), RESERVE, 0));
        refused(&outputs, "two successors that name two controllers");

        // The successor, and a second output under the ID that holds some
        // other script. A coin that carries the account's ID and can be
        // spent by anybody would release every coin from then on.
        for script in [other_script(), kit.address_script(account.id).unwrap(), controller.script(kit)] {
            let mut outputs = honest_outputs.clone();
            outputs.push(under_the_id(script, KAS));
            refused(&outputs, "a second output under the account's ID");
        }

        // One output under the ID, and it is not an account.
        for script in [other_script(), controller.script(kit)] {
            let mut outputs = honest_outputs.clone();
            outputs[0] = under_the_id(script, RESERVE);
            refused(&outputs, "a successor that is not an account");
        }

        // No output under the ID: the account would end, and its coins
        // would stay where they are for good.
        let mut outputs = honest_outputs.clone();
        outputs[0].covenant = None;
        refused(&outputs, "no successor");
    }

    // The address has the mirror rule, written by the compiler for `emits
    // none`: an input at the address authorizes no output. A coin under a
    // covenant ID that holds the address script cannot hand that ID on.
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x84);
    let funded = kit
        .launch(
            &funding(0x85, 1, 5 * KAS + FEE),
            ordinary_unlock(),
            ADDRESS,
            state! { account_id: account.id.as_bytes() },
            5 * KAS,
            &[],
        )
        .unwrap();
    let bound = Coin::from_output(&funded, 0).unwrap();
    let id = bound.utxo.covenant_id.unwrap();
    let (mut inputs, mut outputs) = honest(&kit, &account, &controller, &[], &[]);
    inputs.push(Extra::address(&kit, account.id, bound.clone()));
    outputs.push(taken(5 * KAS - FEE));
    let (tx, entries) = raw(&inputs, &outputs);
    assert_accepted(&tx, &entries);
    outputs[2] = TransactionOutput::with_covenant(5 * KAS - FEE, bound.utxo.script_public_key, Some(CovenantBinding::new(2, id)));
    let (tx, entries) = raw(&inputs, &outputs);
    assert_passes(&tx, &entries, 0);
    assert_rejected(&tx, &entries, 2);
}
