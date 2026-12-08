//! Each rule in the one-time-signature controller's script is there for a
//! reason, and the tests can tell.
//!
//! The subject is the script that signs: `contracts/ots_controller.ag` with
//! `contracts/effects.ag`. In every case here the account names the
//! controller directly: the account is input 0 and the controller is
//! input 1. A controller that holds no key can stand between the two. The
//! rules of such a one are removed one by one in its own package
//! (`controller/recoverable/tests/necessity.rs`).
//!
//! Every case compiles a copy of the script with one rule removed, then runs
//! one concrete transaction against both. The shipped script must refuse it
//! and the weakened copy must accept the whole transaction, every input of
//! it. If a weakened copy still refused, either the rule would be redundant
//! or the transaction would be failing for some unrelated reason and
//! proving nothing. A weakened copy is another script, so each case opens
//! its own controller and account for it.
//!
//! "Every input" includes the account at input 0, which stands there as it
//! is shipped. The account has rules of its own (`contracts/account.ag` in
//! kaa-account): it is input 0, its successor is output 0 with the same
//! value, and the controller it names is input 1. A transaction that broke
//! one of them would show nothing about the controller, so no transaction
//! that a weakened copy must accept does. Two cases differ and say so. One
//! has no account in its transaction: it is about the rule that asks for
//! one. The other cuts a rule of the account as well. It shows what a field
//! of the message would be for if the account did not cover it.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant
//! rules on. It is not acceptance by a node.
//!
//! Who attacks differs, and each case says who:
//!
//! - somebody with no key at all, or with nothing but a signature they saw;
//! - a careless holder of the right key, who signs a state the controller
//!   could not get out of, or uses a key where no account is;
//! - the holder of the right key signing an odd layout. Nobody is robbed in
//!   these. The rule is what makes a position mean what the documents say.
//!
//! Rules with a working attack (what the weakened copy lets through):
//!
//! - `previous != zero`: the last key of a chain installs a zero guard,
//!   which no key opens.
//! - `previous != guard`: the last key of a chain leaves its guard in place
//!   and signs a second transaction.
//! - `account != zero`: a key signs with an ordinary coin where the account
//!   should be.
//! - the link rule: a stranger's key signs, pays itself and installs its
//!   own chain.
//! - `next.value == self.value`: the fee is taken out of the controller.
//! - the version, subnetwork, gas and payload pins: a relayer changes a
//!   field nobody signed. (At the script level. See the case.)
//! - `OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex`:
//!   the controller's successor sits behind the payee.
//! - every field of the effects: the outpoint's transaction and index, the
//!   input's value and sequence, the output's value, covenant ID, script
//!   length and script, and the lock time.
//!
//! No rule says at which input the controller stands. So a second
//! one-time-signature controller can sign along in the same transaction,
//! each under its own ID. One case builds that transaction against the
//! shipped script, with nothing cut, and every input passes. Nobody gains
//! by it: each signature covers the whole transaction, and the account
//! still asks for the controller it names at input 1.
//!
//! Rules with no attack found (and what covers for each):
//!
//! - `id != zero`: the entry returns a successor, and an input outside
//!   every covenant has none. The engine counts only outputs that continue
//!   the input's own covenant.
//! - the controller ID in the message: the controller's outpoint and its
//!   successor's covenant ID are in the effects. And the account names one
//!   controller: `require(OpInputCovenantId(1) == controller)` in its
//!   script refuses any other at input 1. The field, the effects or that
//!   rule would each do alone. With all three gone a signature passes with
//!   another controller that holds the same guard.
//! - the account ID in the message: the account's outpoint and its
//!   successor's covenant ID are in the effects. Either the field or those
//!   two would do alone.
//! - the guard in the message: the controller's outpoint is in the
//!   effects, and an outpoint holds one guard.
//! - `previous` in the message: the successor's script holds it, and
//!   output 1 is signed like every output.
//! - the `KOA1/*` tags: they separate these bytes from anything else the
//!   same key might sign. Nothing here signs anything else.
//! - the two explicit bounds (`tx.inputs.length <= MAX_INPUTS` and
//!   `tx.outputs.length <= MAX_OUTPUTS`): the compiler writes a range check
//!   of its own for every loop over a range read at run time. They are
//!   kept because that check is the compiler's to remove.
//!
//! The case about the two bounds goes one step further. It compiles copies
//! whose loops are written out the way the compiler would unroll them
//! without its range check. In such a copy each explicit bound has its
//! attack: an asset nobody signed for leaves as fee, an appended output
//! pockets the fee, and with both bounds gone the asset goes to whoever
//! appends it.

mod common;

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

use argent_runtime::{TxBuilder, TxContext};
use common::*;
use kaa_account::Framework;
use kaa_controller_ots::{
    Account, Coin, OtsController, OtsKit, OtsState, Scripts, Signature, SpendMessage, Word, link, message::versioned_script,
};
use kaspa_consensus_core::{
    Hash,
    subnets::SubnetworkId,
    tx::{CovenantBinding, GenesisCovenantGroup, ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry},
};

// ---------------------------------------------------------------------------
// Weakened builds
// ---------------------------------------------------------------------------

const OTS: &str = "ots_controller.ag";
const EFFECTS: &str = "effects.ag";
/// The account's source, in the framework's package. One case cuts a
/// rule there and says so.
const ACCOUNT: &str = "account.ag";

/// One rule to take out: in `file`, the text `from` becomes `to`. The text
/// must occur exactly once, so that a stale cut cannot silently do nothing.
#[derive(Clone, Copy)]
struct Cut {
    file: &'static str,
    from: &'static str,
    to: &'static str,
}

const fn cut(file: &'static str, from: &'static str) -> Cut {
    Cut { file, from, to: "" }
}

impl Cut {
    const fn with(self, to: &'static str) -> Self {
        Self { to, ..self }
    }

    fn apply(&self, source: &str) -> String {
        assert_eq!(source.matches(self.from).count(), 1, "`{}` must occur exactly once in {}", self.from, self.file);
        source.replace(self.from, self.to)
    }
}

/// A weakened build of the script.
struct Weak {
    ots: Scripts,
    /// A copy of the framework, when a cut is made in the account's script.
    framework: Option<Framework>,
    removed: Vec<&'static str>,
}

/// Compile the script without `cuts`. Each distinct set is compiled once.
fn weakened(cuts: &[Cut]) -> &'static Weak {
    static BUILT: OnceLock<Mutex<HashMap<String, &'static Weak>>> = OnceLock::new();
    let key: String = cuts.iter().map(|cut| format!("{}\u{0}{}\u{0}{}\u{1}", cut.file, cut.from, cut.to)).collect();
    let built = BUILT.get_or_init(Default::default);
    if let Some(found) = built.lock().unwrap().get(&key) {
        return found;
    }
    // Compiled outside the lock, so that other cases are not held up.
    let directory = tempfile::tempdir().unwrap();
    let applied = std::cell::Cell::new(0);
    let edit = |name: &str, mut source: String| {
        for cut in cuts.iter().filter(|cut| cut.file == name) {
            source = cut.apply(&source);
            applied.set(applied.get() + 1);
        }
        Ok(source)
    };
    let ots = Scripts::compile_edited(&directory.path().join("ots"), edit)
        .unwrap_or_else(|error| panic!("the weakened script does not compile: {error}"));
    let framework = cuts.iter().any(|cut| cut.file == ACCOUNT).then(|| {
        Framework::compile_edited(&directory.path().join("framework"), edit)
            .unwrap_or_else(|error| panic!("the weakened account does not compile: {error}"))
    });
    assert_eq!(applied.get(), cuts.len(), "a cut names a file that is no contract source");
    let weak: &'static Weak = Box::leak(Box::new(Weak { ots, framework, removed: cuts.iter().map(|cut| cut.from).collect() }));
    // Another case may have compiled the same cuts meanwhile. Keep one.
    let mut built = built.lock().unwrap();
    if let Some(found) = built.get(&key) {
        return found;
    }
    built.insert(key, weak);
    weak
}

/// What an attack hands back: the transaction, its spent entries and the
/// input whose script has to refuse it.
type Attack = (Transaction, Vec<UtxoEntry>, usize);

impl Weak {
    fn kit(&'static self) -> OtsKit<'static> {
        self.ots.kit(self.framework.as_ref().unwrap_or(framework()), &[]).unwrap()
    }

    /// Run `attack` against the shipped script, which must refuse it, and
    /// against this build, which must accept every input. `real` and `weak`
    /// tell the attack which of the two it faces, for a cut that changes
    /// what is signed.
    fn admits_with<F: Copy>(&'static self, real: F, weak: F, attack: impl Fn(&OtsKit<'_>, F) -> Attack) {
        let (tx, entries, index) = attack(&kit(), real);
        assert_rejected(&tx, &entries, index);
        let (tx, entries, _) = attack(&self.kit(), weak);
        for index in 0..entries.len() {
            if let Err(error) = run(&tx, &entries, index) {
                panic!("removing {:?} did not let the attack through: input {index}: {error}", self.removed);
            }
        }
    }

    /// The reverse finding: this build still refuses `attack`.
    fn refuses(&'static self, attack: impl Fn(&OtsKit<'_>) -> Attack) {
        let (tx, entries, index) = attack(&self.kit());
        assert_rejected(&tx, &entries, index);
    }

    /// The build is not simply broken: an honest payment signed in the
    /// format it expects passes.
    fn works(&'static self, fields: Fields) {
        let kit = self.kit();
        let (chain, layout) = payment(&kit);
        assert_accepted(&sign(&kit, &layout, &chain, 0, fields), &layout.entries());
    }
}

/// One concrete attack per removed rule: the shipped script refuses it, and
/// a copy without `cuts` accepts the whole transaction. Returns that copy.
fn necessary_with<F: Copy>(cuts: &[Cut], real: F, weak: F, attack: impl Fn(&OtsKit<'_>, F) -> Attack) -> &'static Weak {
    let build = weakened(cuts);
    build.admits_with(real, weak, attack);
    build
}

fn necessary(cut: Cut, attack: impl Fn(&OtsKit<'_>) -> Attack) -> &'static Weak {
    necessary_with(&[cut], (), (), |kit, ()| attack(kit))
}

/// As [`necessary`], for a cut that changes what the message holds. The
/// owner of the weakened copy signs in `weak`, as its script expects.
fn necessary_in(cut: Cut, weak: Fields, attack: impl Fn(&OtsKit<'_>, Fields) -> Attack) -> &'static Weak {
    necessary_with(&[cut], ALL, weak, attack)
}

// ---------------------------------------------------------------------------
// What is signed, field by field
// ---------------------------------------------------------------------------

/// Which parts a signed message holds. The shipped script's message holds
/// all of them.
#[derive(Clone, Copy)]
struct Fields {
    tags: bool,
    signer: bool,
    account: bool,
    guard: bool,
    previous: bool,
    txid: bool,
    index: bool,
    value: bool,
    sequence: bool,
    amount: bool,
    binding: bool,
    length: bool,
    script: bool,
    lock_time: bool,
}

const ALL: Fields = Fields {
    tags: true,
    signer: true,
    account: true,
    guard: true,
    previous: true,
    txid: true,
    index: true,
    value: true,
    sequence: true,
    amount: true,
    binding: true,
    length: true,
    script: true,
    lock_time: true,
};

/// The cut that takes each field out of the script.
const NO_SIGNER: Cut = cut(OTS, "byte[](\"KOA1/spend\") + id + account").with("byte[](\"KOA1/spend\") + account");
const NO_ACCOUNT: Cut = cut(OTS, " + id + account + guard").with(" + id + guard");
const NO_GUARD: Cut = cut(OTS, " + account + guard + previous").with(" + account + previous");
const NO_PREVIOUS: Cut = cut(OTS, " + guard + previous + effects").with(" + guard + effects");
const NO_TXID: Cut = cut(EFFECTS, "spent + tx.inputs[i].outpointTxId\n            + (tx.inputs[i].outpointIndex as byte[8])")
    .with("spent + (tx.inputs[i].outpointIndex as byte[8])");
const NO_INDEX: Cut = cut(EFFECTS, "\n            + (tx.inputs[i].outpointIndex as byte[8])");
const NO_OUTPOINT: Cut = cut(
    EFFECTS,
    "spent + tx.inputs[i].outpointTxId\n            + (tx.inputs[i].outpointIndex as byte[8])\n            + (tx.inputs[i].value as byte[8])",
)
.with("spent + (tx.inputs[i].value as byte[8])");
const NO_VALUE: Cut = cut(EFFECTS, "\n            + (tx.inputs[i].value as byte[8])").with("\n           ");
const NO_SEQUENCE: Cut = cut(EFFECTS, " + OpTxInputSeq(i)");
const NO_AMOUNT: Cut =
    cut(EFFECTS, "created + (tx.outputs[j].value as byte[8]) + OpOutputCovenantId(j)").with("created + OpOutputCovenantId(j)");
const NO_BINDING: Cut = cut(EFFECTS, " + OpOutputCovenantId(j)");
const NO_LENGTH: Cut = cut(EFFECTS, "\n            + (script.length as byte[8]) + script);").with("\n            + script);");
const NO_SCRIPT: Cut = cut(EFFECTS, "(script.length as byte[8]) + script);").with("(script.length as byte[8]));");
const NO_LOCK_TIME: Cut = cut(EFFECTS, " + (OpTxLockTime() as byte[8])");

/// The message bytes for `layout` with only `fields` in them, assembled
/// without the wallet-side sanity checks.
fn message(layout: &Raw, fields: Fields) -> Vec<u8> {
    let effects = layout.effects();
    let tag = |tag: &[u8]| if fields.tags { tag.to_vec() } else { Vec::new() };
    let mut spent = tag(b"KOA1/in");
    for input in &effects.inputs {
        if fields.txid {
            spent.extend_from_slice(&input.outpoint.transaction_id.as_bytes());
        }
        if fields.index {
            spent.extend_from_slice(&u64::from(input.outpoint.index).to_le_bytes());
        }
        if fields.value {
            spent.extend_from_slice(&input.value.to_le_bytes());
        }
        if fields.sequence {
            spent.extend_from_slice(&input.sequence.to_le_bytes());
        }
    }
    let mut created = tag(b"KOA1/out");
    for output in &effects.outputs {
        let script = versioned_script(&output.script);
        if fields.amount {
            created.extend_from_slice(&output.value.to_le_bytes());
        }
        if fields.binding {
            created.extend_from_slice(&output.covenant_id().as_bytes());
        }
        if fields.length {
            created.extend_from_slice(&(script.len() as u64).to_le_bytes());
        }
        if fields.script {
            created.extend_from_slice(&script);
        }
    }
    let mut commitment = tag(b"KOA1/fx");
    if fields.lock_time {
        commitment.extend_from_slice(&effects.lock_time.to_le_bytes());
    }
    commitment.extend_from_slice(blake3::hash(&spent).as_bytes());
    commitment.extend_from_slice(blake3::hash(&created).as_bytes());
    let mut bytes = tag(b"KOA1/spend");
    if fields.signer {
        bytes.extend_from_slice(&layout.signer.id.as_bytes());
    }
    if fields.account {
        bytes.extend_from_slice(&layout.account.id.as_bytes());
    }
    if fields.guard {
        bytes.extend_from_slice(&layout.signer.state.guard);
    }
    if fields.previous {
        bytes.extend_from_slice(&layout.previous);
    }
    bytes.extend_from_slice(blake3::hash(&commitment).as_bytes());
    bytes
}

/// The signature of key `index` of `chain` over `layout` in `fields`.
fn signature(layout: &Raw, chain: &Chain, index: usize, fields: Fields) -> Signature {
    chain.key(index).sign_v2(&message(layout, fields))
}

/// Sign `layout` in `fields` with key `index` of `chain` and build it.
fn sign(kit: &OtsKit<'_>, layout: &Raw, chain: &Chain, index: usize, fields: Fields) -> Transaction {
    layout.build(kit, &signature(layout, chain, index, fields))
}

// ---------------------------------------------------------------------------
// Scenes
// ---------------------------------------------------------------------------

/// An account on a three-key chain with one 10 KAS asset: the account, the
/// controller it names, which holds the chain, and the asset.
fn funded(kit: &OtsKit<'_>) -> (Chain, Account, OtsController, Coin) {
    let chain = Chain::new(0x10, 3);
    let (account, signer) = open_account(kit, 0x71, chain.head());
    let asset = deposit(kit, account.id, 0x72, 10 * KAS);
    (chain, account, signer, asset)
}

/// An honest payment to two payees from that asset, by key 0.
fn payment(kit: &OtsKit<'_>) -> (Chain, Raw) {
    let (chain, account, signer, asset) = funded(kit);
    let plan = spend(&account, &signer, chain.after(0), vec![asset], vec![pay(6 * KAS), pay(4 * KAS - FEE)]);
    (chain, Raw::honest(kit, &plan))
}

/// That payment signed in `fields`, then altered by `tamper` with the
/// witness kept.
fn tampered_in(kit: &OtsKit<'_>, fields: Fields, tamper: impl FnOnce(&mut Transaction, &mut Vec<UtxoEntry>)) -> Attack {
    let (chain, layout) = payment(kit);
    let mut tx = sign(kit, &layout, &chain, 0, fields);
    let mut entries = layout.entries();
    assert_accepted(&tx, &entries);
    tamper(&mut tx, &mut entries);
    tx.finalize();
    (tx, entries, AT_OTS_CONTROLLER)
}

fn tampered(kit: &OtsKit<'_>, tamper: impl FnOnce(&mut Transaction)) -> Attack {
    tampered_in(kit, ALL, |tx, _| tamper(tx))
}

/// The last key of a one-key chain signs a spend that installs `previous`.
fn terminal_installs(kit: &OtsKit<'_>, previous: Word) -> Attack {
    let chain = Chain::new(0x10, 1);
    let (account, signer) = open_account(kit, 0x71, chain.head());
    assert_eq!(chain.head(), link([0; 32], chain.key(0).public_key()));
    let asset = deposit(kit, account.id, 0x72, 10 * KAS);
    let layout = Raw::honest(kit, &spend(&account, &signer, previous, vec![asset], vec![pay(10 * KAS - FEE)]));
    (layout.owner_signed(kit, chain.key(0)), layout.entries(), AT_OTS_CONTROLLER)
}

/// Two assets of `value` each, created by one transaction.
fn double_deposit(kit: &OtsKit<'_>, account_id: Hash, tag: u8, value: u64) -> [Coin; 2] {
    let funding = ordinary_coin(tag, 2 * value + FEE);
    let script = kit.asset_script(account_id).unwrap();
    let context = TxContext::new()
        .input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0)
        .output(script.clone(), None, value)
        .output(script, None, value);
    let tx = kit.build(&context).unwrap();
    [Coin::from_output(&tx, 0).unwrap(), Coin::from_output(&tx, 1).unwrap()]
}

/// The script of a controller holding `guard`.
fn holding(kit: &OtsKit<'_>, guard: Word) -> ScriptPublicKey {
    kit.ots_controller_script(&OtsState { guard }).unwrap()
}

#[test]
fn the_test_message_is_the_shipped_message() {
    let kit = kit();
    let (chain, account, signer, asset) = funded(&kit);
    let plan = spend(&account, &signer, chain.after(0), vec![asset], vec![pay(6 * KAS), pay(4 * KAS - FEE)]);
    let layout = Raw::honest(&kit, &plan);
    assert_eq!(message(&layout, ALL), plan.message(&kit).unwrap().bytes().unwrap());
    assert_eq!(message(&layout, ALL), layout.message());
}

// ---------------------------------------------------------------------------
// The controller's own state
// ---------------------------------------------------------------------------

#[test]
fn a_zero_guard_cannot_be_installed() {
    // Signed by the owner. A chain's last key commits to a zero
    // predecessor, so "install your predecessor" would install zero.
    let build = necessary(cut(OTS, "require(previous != zero);"), |kit| terminal_installs(kit, [0; 32]));

    // What that state means: the controller waits for a key whose link to
    // some predecessor hashes to zero. Nobody has one, so nothing signs
    // for the account again. An account that names this controller
    // directly has no second way, so it is frozen with everything it
    // holds. One try, by the key that put it there.
    let kit = build.kit();
    let chain = Chain::new(0x10, 1);
    let (tx, _, _) = terminal_installs(&kit, [0; 32]);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let account = account.successor(&account.state, &tx).unwrap();
    let signer = signer.successor(&OtsState { guard: [0; 32] }, &tx, AT_OTS_CONTROLLER).unwrap();
    let asset = deposit(&kit, account.id, 0x73, 5 * KAS);
    let fresh = Chain::new(0x40, 2);
    let layout = Raw::honest(&kit, &spend(&account, &signer, fresh.head(), vec![asset], vec![pay(5 * KAS - FEE)]));
    assert_rejected(&layout.owner_signed(&kit, chain.key(0)), &layout.entries(), AT_OTS_CONTROLLER);
}

#[test]
fn a_guard_left_in_place_lets_its_key_sign_twice() {
    // Signed by the owner. Only a chain's last key can do this: any other
    // key opens its guard through the predecessor it installs, and a guard
    // is not its own predecessor.
    let build = necessary(cut(OTS, "require(previous != guard);"), |kit| terminal_installs(kit, Chain::new(0x10, 1).head()));

    // What that state means: the controller comes back waiting for the
    // key that has just signed. The owner's next spend uses it again, and
    // the chain accepts a second signature of a one-time key. Two
    // signatures under one key can expose enough chain values to forge a
    // third.
    let kit = build.kit();
    let chain = Chain::new(0x10, 1);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let first = deposit(&kit, account.id, 0x72, 10 * KAS);
    let second = deposit(&kit, account.id, 0x73, 5 * KAS);
    let layout = Raw::honest(&kit, &spend(&account, &signer, chain.head(), vec![first], vec![pay(10 * KAS - FEE)]));
    let tx = layout.owner_signed(&kit, chain.key(0));
    assert_accepted(&tx, &layout.entries());

    let account = account.successor(&account.state, &tx).unwrap();
    let again = signer.successor(&signer.state, &tx, AT_OTS_CONTROLLER).unwrap();
    assert_eq!(again.coin.utxo.script_public_key, signer.coin.utxo.script_public_key);
    let layout = Raw::honest(&kit, &spend(&account, &again, chain.head(), vec![second], vec![pay(5 * KAS - FEE)]));
    let tx = layout.owner_signed(&kit, chain.key(0));
    assert_accepted(&tx, &layout.entries());
}

#[test]
fn the_one_time_key_must_open_the_guard() {
    // Nobody's key: a valid signature by a key the guard does not commit
    // to. The stranger pays itself and installs a chain of its own, which
    // makes the controller the stranger's, and with it the account and
    // everything it holds or comes to hold.
    let fallback = "require(blake3(byte[](byte[](\"KOC1/link\") + zero + pk)) == guard);";
    // The rule is an `if` around this line. With the line gone, a key that
    // fails the first comparison is asked nothing more.
    necessary(cut(OTS, fallback).with("require(previous != zero);"), |kit| {
        let (_, account, signer, asset) = funded(kit);
        let stranger = Chain::new(0xc0, 1);
        let theirs = Chain::new(0xd0, 2);
        let plan = spend(
            &account,
            &signer,
            theirs.head(),
            vec![asset],
            vec![kaa_controller_ots::Output::unbound(10 * KAS - FEE, other_script())],
        );
        let layout = Raw::honest(kit, &plan);
        (layout.owner_signed(kit, stranger.key(0)), layout.entries(), AT_OTS_CONTROLLER)
    });

    // On the shipped script a key that is not its chain's last cannot leave
    // the chain either: its guard commits to the predecessor it installs.
    let kit = kit();
    let (chain, account, signer, asset) = funded(&kit);
    let fresh = Chain::new(0x40, 2);
    let layout = Raw::honest(&kit, &spend(&account, &signer, fresh.head(), vec![asset], vec![pay(10 * KAS - FEE)]));
    assert_rejected(&layout.owner_signed(&kit, chain.key(0)), &layout.entries(), AT_OTS_CONTROLLER);
}

#[test]
fn each_branch_of_the_link_rule_admits_one_kind_of_key() {
    // Not an attack: what each half of the rule is for. The first
    // comparison admits a key whose guard commits to the predecessor it
    // installs. The second admits a chain's last key, whose guard commits
    // to zero, and lets it install the head of a fresh chain. A script with
    // one half only refuses the other kind of key outright.
    let rule = "        if (blake3(byte[](byte[](\"KOC1/link\") + previous + pk)) != guard) {\n            \
                require(blake3(byte[](byte[](\"KOC1/link\") + zero + pk)) == guard);\n        }\n";
    let continuing = |kit: &OtsKit<'_>| {
        let (chain, layout) = payment(kit);
        (sign(kit, &layout, &chain, 0, ALL), layout.entries(), AT_OTS_CONTROLLER)
    };
    let last = |kit: &OtsKit<'_>| terminal_installs(kit, Chain::new(0x40, 2).head());

    let chain_only =
        weakened(&[cut(OTS, rule).with("        require(blake3(byte[](byte[](\"KOC1/link\") + previous + pk)) == guard);\n")]);
    let (tx, entries, _) = continuing(&chain_only.kit());
    assert_accepted(&tx, &entries);
    // Its accounts would freeze at the last key of their first chain.
    chain_only.refuses(last);

    let last_only = weakened(&[cut(OTS, rule).with("        require(blake3(byte[](byte[](\"KOC1/link\") + zero + pk)) == guard);\n")]);
    let (tx, entries, _) = last(&last_only.kit());
    assert_accepted(&tx, &entries);
    last_only.refuses(continuing);

    // The shipped script takes both.
    for attack in [continuing(&kit()), last(&kit())] {
        assert_accepted(&attack.0, &attack.1);
    }
}

#[test]
fn the_controller_keeps_its_reserve() {
    // Signed by the owner: the fee comes out of what the controller holds.
    // A controller is recreated by every spend, so a reserve that may
    // shrink shrinks until the output is too small to recreate. The
    // account at input 0 has the same rule for itself and none for
    // output 1.
    necessary(cut(OTS, "require(next.value == self.value);").with("unrestricted(next.value);"), |kit| {
        let (chain, account, signer, asset) = funded(kit);
        let mut layout = Raw::honest(kit, &spend(&account, &signer, chain.after(0), vec![asset], vec![pay(10 * KAS)]));
        layout.outputs[AT_OTS_CONTROLLER].value = RESERVE - FEE;
        (layout.owner_signed(kit, chain.key(0)), layout.entries(), AT_OTS_CONTROLLER)
    });
}

#[test]
fn a_controller_acts_for_an_account_in_front_of_it() {
    // Signed by a careless owner. Whatever sits at input 0 is the account
    // a controller signs for, and what it signs names that covenant ID. A
    // coin outside every covenant carries zero. Nobody is robbed: without
    // this rule a key is used up, and the controller moves on, with no
    // account in the transaction and under a message that names none.
    //
    // The rule does not keep a key from being used up with no account in
    // the transaction. The shipped script lets the controller stand at
    // input 0, where the message names the controller's own ID
    // (`the_account_cannot_be_left_out` in `tests/adversarial.rs`). What
    // the rule keeps out is a message that names no covenant at all.
    //
    // The transaction has two inputs: an ordinary coin and the controller.
    // The controller stands at input 1, where an account would ask for it.
    // No account is there to ask, and the coin's script asks for nothing
    // but its own signature.
    necessary(cut(OTS, "require(account != zero);"), |kit| {
        let (chain, account, signer, _) = funded(kit);
        let front = ordinary_coin(0x7c, KAS);
        let mut layout = Raw::honest(kit, &spend(&account, &signer, chain.after(0), vec![], vec![]));
        layout.account = Account { id: Hash::default(), coin: front.clone(), state: account.state };
        layout.outputs[AT_ACCOUNT] = TransactionOutput::new(KAS - FEE, ordinary_script());
        let signature = chain.key(0).sign_v2(&layout.message());
        let inputs = [
            Extra::ordinary(front),
            Extra {
                coin: signer.coin.clone(),
                unlock: kit.ots_controller_unlock(&signer.state, layout.previous, &signature).unwrap(),
            },
        ];
        let (tx, entries) = raw(&inputs, &layout.outputs, &[], 0);
        assert_eq!((tx.inputs.len(), tx.outputs.len()), (2, 2));
        (tx, entries, AT_OTS_CONTROLLER)
    });
}

// ---------------------------------------------------------------------------
// The layout
// ---------------------------------------------------------------------------

#[test]
fn version_subnetwork_gas_and_payload_are_pinned() {
    // None of these fields is in the message, so the owner's witness stays
    // valid when a relayer changes them. The pins are the only thing in
    // the transaction that objects: neither the account nor the asset
    // looks at these fields.
    //
    // A payload is part of the transaction ID, so an added one gives a
    // spend an ID its signer did not know. It is also something another
    // covenant in the same transaction may read and act on: an unsigned
    // payload beside a signed output of such a covenant would be an
    // instruction nobody authorized.
    necessary(cut(EFFECTS, "require(OpTxPayloadLen() == 0);"), |kit| tampered(kit, |tx| tx.payload = b"note".to_vec()));

    // The script engine runs whatever transaction it is handed, so these
    // three pass a weakened copy here. Rusty Kaspa has transaction rules of
    // its own for them: kaspa-consensus-core's `TxRuleError` names
    // `TxHasGas`, `SubnetworksDisabled` and `UnknownTxVersion`. The
    // validator that raises them is not linked into these tests, so what a
    // node would refuse first is not shown here. Whatever it refuses, the
    // script does not rest on it.
    necessary(cut(EFFECTS, "require(OpTxGas() == 0);"), |kit| tampered(kit, |tx| tx.gas = 7));
    necessary(cut(EFFECTS, "require(OpTxSubnetId() == byte[20](zero.slice(0, 20)));"), |kit| {
        tampered(kit, |tx| tx.subnetwork_id = SubnetworkId::from_byte(3))
    });
    necessary(cut(EFFECTS, "require(tx.version == 1);"), |kit| tampered(kit, |tx| tx.version = 2));
}

/// A payment of the account's asset with two one-time-signature
/// controllers in it: `front` at input 1 and `behind` at input 2, each with
/// its successor at the output of its own index. Each signs the whole
/// transaction under its own ID with the first key of its chain.
fn two_sign(
    kit: &OtsKit<'_>,
    account: &Account,
    asset: Coin,
    front: (&OtsController, &Chain),
    behind: (&OtsController, &Chain),
) -> (Transaction, Vec<UtxoEntry>) {
    let mut layout = Raw::honest(kit, &spend(account, front.0, front.1.after(0), vec![asset], vec![pay(10 * KAS - FEE)]));
    let (other, chain) = behind;
    layout.extras.insert(0, Extra { coin: other.coin.clone(), unlock: vec![] });
    layout.outputs.insert(
        FIRST_FREE,
        TransactionOutput::with_covenant(
            other.coin.utxo.amount,
            holding(kit, chain.after(0)),
            Some(CovenantBinding::new(FIRST_FREE as u16, other.id)),
        ),
    );
    // The same account and the same effects as the controller at input 1
    // signs, under the other controller's ID, guard and successor guard.
    let theirs = SpendMessage {
        controller_id: other.id.as_bytes(),
        account_id: account.id.as_bytes(),
        guard: other.state.guard,
        previous: chain.after(0),
        effects: layout.commitment(),
    };
    let signature = chain.key(0).sign_v2(&theirs.bytes().unwrap());
    layout.extras[0].unlock = kit.ots_controller_unlock(&other.state, chain.after(0), &signature).unwrap();
    (layout.owner_signed(kit, front.1.key(0)), layout.entries())
}

#[test]
fn a_second_controller_may_sign_along() {
    // Nothing is cut here. No rule says at which input a controller
    // stands, so two one-time-signature controllers can stand in one
    // transaction: the one the account names at input 1, and a second one
    // at input 2 that signs the same transaction under its own ID. Every
    // input of it passes the shipped script.
    //
    // Nobody gains by it. Each signature covers the whole transaction, so
    // the second controller adds nothing that the first has not signed and
    // takes nothing away. And the account still asks for the controller it
    // names at input 1, so the second one decides nothing for the account.
    // It uses up a key of its own chain.
    let kit = kit();
    let (chain, account, signer, asset) = funded(&kit);
    let other = Chain::new(0x30, 2);
    let second = open_ots_controller(&kit, 0x75, other.head());
    let (tx, entries) = two_sign(&kit, &account, asset.clone(), (&signer, &chain), (&second, &other));
    // The account, the two controllers and the asset.
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (4, 4));
    assert_accepted(&tx, &entries);

    // The other half: the second controller in the place of the first. The
    // one the account names still signs, at input 2. Both signatures are
    // good and both controllers pass, and the asset passes. The account
    // refuses: `require(OpInputCovenantId(1) == controller);` in its
    // script.
    let (tx, entries) = two_sign(&kit, &account, asset, (&second, &other), (&signer, &chain));
    assert_eq!(entries.len(), 4);
    assert_rejected(&tx, &entries, AT_ACCOUNT);
    for index in 1..entries.len() {
        run(&tx, &entries, index).unwrap();
    }
}

#[test]
fn the_controllers_successor_stands_at_its_own_index() {
    // Signed by the owner: a layout with the controller's successor behind
    // the payee. Nobody is robbed. Every output is signed wherever it
    // sits, and with it the guard the successor holds. Other outputs may
    // belong to covenants, so nothing but this rule says where the
    // successor sits, and wallets read it at the output with the index the
    // controller was spent at: output 1 here.
    necessary(cut(EFFECTS, "require(OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex);"), |kit| {
        let (chain, account, signer, asset) = funded(kit);
        let mut layout = Raw::honest(kit, &spend(&account, &signer, chain.after(0), vec![asset], vec![pay(10 * KAS - FEE)]));
        layout.outputs.swap(AT_OTS_CONTROLLER, FIRST_FREE);
        (layout.owner_signed(kit, chain.key(0)), layout.entries(), AT_OTS_CONTROLLER)
    });
}

// ---------------------------------------------------------------------------
// The bounds
// ---------------------------------------------------------------------------

/// The input loop as the compiler would unroll it without its range check:
/// `MAX_INPUTS` copies of the body, each behind a test of its index, and
/// no `require` in front. A loop over a constant range gets no check, so
/// the test of the index is written out.
const UNCHECKED_INPUTS: Cut = cut(
    EFFECTS,
    "    for (i, 0, tx.inputs.length, MAX_INPUTS) {\n        \
     spent = byte[](spent + tx.inputs[i].outpointTxId\n            \
     + (tx.inputs[i].outpointIndex as byte[8])\n            \
     + (tx.inputs[i].value as byte[8]) + OpTxInputSeq(i));\n    }\n",
)
.with(
    "    for (i, 0, MAX_INPUTS, MAX_INPUTS) {\n        if (i < tx.inputs.length) {\n            \
     spent = byte[](spent + tx.inputs[i].outpointTxId\n                \
     + (tx.inputs[i].outpointIndex as byte[8])\n                \
     + (tx.inputs[i].value as byte[8]) + OpTxInputSeq(i));\n        }\n    }\n",
);

/// The output loop, likewise.
const UNCHECKED_OUTPUTS: Cut = cut(
    EFFECTS,
    "    for (j, 0, tx.outputs.length, MAX_OUTPUTS) {\n        \
     byte[] script = tx.outputs[j].scriptPubKey;\n        \
     created = byte[](created + (tx.outputs[j].value as byte[8]) + OpOutputCovenantId(j)\n            \
     + (script.length as byte[8]) + script);\n    }\n",
)
.with(
    "    for (j, 0, MAX_OUTPUTS, MAX_OUTPUTS) {\n        if (j < tx.outputs.length) {\n            \
     byte[] script = tx.outputs[j].scriptPubKey;\n            \
     created = byte[](created + (tx.outputs[j].value as byte[8]) + OpOutputCovenantId(j)\n                \
     + (script.length as byte[8]) + script);\n        }\n    }\n",
);

/// A spend of `assets` assets of 10 KAS each to `payees` payees, with one
/// fee left over.
fn sized(kit: &OtsKit<'_>, assets: usize, payees: usize) -> (Chain, Raw) {
    let chain = Chain::new(0x10, 3);
    let (account, signer) = open_account(kit, 0x71, chain.head());
    let coins: Vec<Coin> = (0..assets).map(|index| deposit(kit, account.id, 0xb0 + index as u8, 10 * KAS)).collect();
    let total = 10 * KAS * assets as u64 - FEE;
    let each = total / payees as u64;
    let mut outputs = vec![pay(each); payees];
    outputs[0].value += total - each * payees as u64;
    let layout = Raw::honest(kit, &spend(&account, &signer, chain.after(0), coins, outputs));
    (chain, layout)
}

/// That spend, signed by the owner whatever its size.
fn signed_in_full(kit: &OtsKit<'_>, assets: usize, payees: usize) -> Attack {
    let (chain, layout) = sized(kit, assets, payees);
    (layout.owner_signed(kit, chain.key(0)), layout.entries(), AT_OTS_CONTROLLER)
}

/// That spend, signed by the owner and then added to by somebody who keeps
/// the witness: with `asset`, a further asset of the account as the last
/// input, and with `pocketed`, a last output that takes so many sompi.
fn appended(kit: &OtsKit<'_>, assets: usize, payees: usize, asset: bool, pocketed: Option<u64>) -> Attack {
    let (chain, mut layout) = sized(kit, assets, payees);
    let signature = chain.key(0).sign_v2(&layout.message());
    assert_accepted(&layout.build(kit, &signature), &layout.entries());
    if asset {
        let unsigned = deposit(kit, layout.account.id, 0x73, 5 * KAS);
        layout.extras.push(Extra::asset(kit, layout.account.id, unsigned));
    }
    if let Some(value) = pocketed {
        layout.outputs.push(TransactionOutput::new(value, other_script()));
    }
    (layout.build(kit, &signature), layout.entries(), AT_OTS_CONTROLLER)
}

#[test]
fn the_explicit_bounds_repeat_what_the_compiler_checks() {
    // The loops that rebuild the message run over every input and every
    // output, so within the bounds a transaction has nothing unsigned. A
    // loop covers no more than its bound. Two rules say outright that the
    // transaction has no more: `tx.inputs.length <= MAX_INPUTS` and
    // `tx.outputs.length <= MAX_OUTPUTS`. Without them an input or an
    // output past a bound would be one that nobody signed and no rule
    // looked at, and such an input could be an asset.
    //
    // Under the pinned compiler each rule repeats a check the compiler
    // writes itself: Silverscript lowers `for (i, start, end, MAX)` with a
    // range read at run time to `require(end - start <= MAX)` followed by
    // MAX guarded copies of the body (silverscript-lang 1.0.2,
    // compiler/for.rs). So with both rules removed, nothing gets through.
    // They are kept because the compiler's source marks its own check as
    // one that may move to debug builds. If it goes, the first part of
    // this case starts to fail on the weakened copy and the shipped script
    // still refuses.
    let inputs = cut(EFFECTS, "    require(tx.inputs.length <= MAX_INPUTS);\n");
    let outputs = cut(EFFECTS, "    require(tx.outputs.length <= MAX_OUTPUTS);\n");
    let bounds = bounds();
    assert_eq!((bounds.inputs, bounds.outputs), (16, 8));

    // Three transactions past the bounds. In each the owner signed a spend
    // that fills a loop: 14 assets make 16 inputs, and 6 payees make 8
    // outputs. Then somebody appends, with the witness kept.
    let of_size = |attack: Attack, inputs: usize, outputs: usize| {
        assert_eq!((attack.0.inputs.len(), attack.0.outputs.len()), (inputs, outputs));
        attack
    };
    // An asset of the account as input 17. Every output is signed, so it
    // has nowhere to go but the fee: the miner that appends it takes it.
    let asset_to_fee = |kit: &OtsKit<'_>| of_size(appended(kit, 14, 1, true, None), 17, 3);
    // A ninth output that pockets the fee the owner signed away.
    let fee_pocketed = |kit: &OtsKit<'_>| of_size(appended(kit, 1, 6, false, Some(FEE)), 3, 9);
    // Both: the unsigned asset is paid to whoever appends it.
    let asset_taken = |kit: &OtsKit<'_>| of_size(appended(kit, 14, 6, true, Some(5 * KAS)), 17, 9);

    // Without the two rules: the compiler's check alone refuses all three.
    let build = weakened(&[inputs, outputs]);
    build.works(ALL);
    build.refuses(asset_to_fee);
    build.refuses(fee_pocketed);
    build.refuses(asset_taken);
    // It also refuses a spend past a bound that the owner signed in full:
    // 15 assets, or 7 payees.
    build.refuses(|kit| signed_in_full(kit, 15, 1));
    build.refuses(|kit| signed_in_full(kit, 1, 7));

    // Without the compiler's check: the two rules alone refuse all three.
    // The compiler's check cannot be switched off, so this copy has its
    // loops written out as the compiler would unroll them without it.
    let build = weakened(&[UNCHECKED_INPUTS, UNCHECKED_OUTPUTS]);
    build.works(ALL);
    build.refuses(asset_to_fee);
    build.refuses(fee_pocketed);
    build.refuses(asset_taken);

    // Without both, each of the three passes every input. This is what
    // the two rules are for on the day the compiler's check goes.
    necessary_with(&[inputs, UNCHECKED_INPUTS], (), (), |kit, ()| asset_to_fee(kit)).works(ALL);
    necessary_with(&[outputs, UNCHECKED_OUTPUTS], (), (), |kit, ()| fee_pocketed(kit)).works(ALL);
    necessary_with(&[inputs, outputs, UNCHECKED_INPUTS, UNCHECKED_OUTPUTS], (), (), |kit, ()| asset_taken(kit)).works(ALL);

    // The shipped script refuses a spend past a bound that the owner signed
    // in full, and accepts the largest spend.
    let kit = kit();
    for (assets, payees) in [(15, 1), (1, 7)] {
        let (tx, entries, index) = signed_in_full(&kit, assets, payees);
        assert_rejected(&tx, &entries, index);
    }
    let (tx, entries, _) = signed_in_full(&kit, 14, 6);
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (16, 8));
    assert_accepted(&tx, &entries);
    // Within the bounds the same three additions are refused by the
    // signature: the loops reach what was appended, and the message is
    // another one.
    for attack in [appended(&kit, 1, 1, true, None), appended(&kit, 1, 1, false, Some(FEE)), appended(&kit, 1, 1, true, Some(5 * KAS))]
    {
        assert_rejected(&attack.0, &attack.1, attack.2);
    }
}

// ---------------------------------------------------------------------------
// What the message holds
// ---------------------------------------------------------------------------

#[test]
fn an_input_is_signed_by_its_outpoint_value_and_sequence() {
    // A relayer spends another coin in place of the signed one. Here both
    // are assets of the same account and hold the same amount, so the
    // account gives up what the owner meant. What is not the same is which
    // coin: a coin that carries something besides KAS, such as a token
    // output, is not interchangeable with its neighbour.
    //
    // A coin from another transaction.
    necessary_in(NO_TXID, Fields { txid: false, ..ALL }, |kit, fields| {
        let (chain, account, signer, asset) = funded(kit);
        let other = double_deposit(kit, account.id, 0x7a, 10 * KAS);
        assert_eq!(other[0].outpoint.index, asset.outpoint.index);
        let layout = Raw::honest(kit, &spend(&account, &signer, chain.after(0), vec![asset], vec![pay(10 * KAS - FEE)]));
        let mut tx = sign(kit, &layout, &chain, 0, fields);
        tx.inputs[FIRST_FREE].previous_outpoint = other[0].outpoint;
        tx.finalize();
        (tx, layout.entries(), AT_OTS_CONTROLLER)
    });
    // Another output of the same transaction.
    necessary_in(NO_INDEX, Fields { index: false, ..ALL }, |kit, fields| {
        let (chain, account, signer, _) = funded(kit);
        let [signed, other] = double_deposit(kit, account.id, 0x7a, 10 * KAS);
        let layout = Raw::honest(kit, &spend(&account, &signer, chain.after(0), vec![signed], vec![pay(10 * KAS - FEE)]));
        let mut tx = sign(kit, &layout, &chain, 0, fields);
        tx.inputs[FIRST_FREE].previous_outpoint = other.outpoint;
        tx.finalize();
        (tx, layout.entries(), AT_OTS_CONTROLLER)
    });

    // The signer was told the asset holds 10 KAS. It really holds 50, and
    // the difference would go to fees. The outpoint is the one that was
    // signed.
    necessary_in(NO_VALUE, Fields { value: false, ..ALL }, |kit, fields| {
        tampered_in(kit, fields, |_, entries| entries[FIRST_FREE].amount = 50 * KAS)
    });

    // A relayer changes the sequence of the asset input.
    necessary_in(NO_SEQUENCE, Fields { sequence: false, ..ALL }, |kit, fields| {
        tampered_in(kit, fields, |tx, _| tx.inputs[FIRST_FREE].sequence = 9)
    });
}

#[test]
fn an_output_is_signed_by_its_value_binding_and_script() {
    // The payee of 6 KAS moves the other payee's money to itself. The
    // total is unchanged.
    necessary_in(NO_AMOUNT, Fields { amount: false, ..ALL }, |kit, fields| {
        tampered_in(kit, fields, |tx, _| {
            tx.outputs[FIRST_FREE].value += 3 * KAS;
            tx.outputs[FIRST_FREE + 1].value -= 3 * KAS;
        })
    });

    // Somebody pays itself: the payee's script replaced by one of the same
    // length.
    necessary_in(NO_SCRIPT, Fields { script: false, ..ALL }, |kit, fields| {
        tampered_in(kit, fields, |tx, _| {
            assert_eq!(tx.outputs[FIRST_FREE].script_public_key.script().len(), other_script().script().len());
            tx.outputs[FIRST_FREE].script_public_key = other_script();
        })
    });

    // A third party attaches a new covenant to a signed payment output,
    // started by the asset input. A signed output may belong to a
    // covenant, so no rule forbids a binding. What objects is the
    // signature: every output is signed with its covenant ID, zero for
    // none.
    let build = weakened(&[NO_BINDING]);
    for output in [FIRST_FREE, FIRST_FREE + 1] {
        build.admits_with(ALL, Fields { binding: false, ..ALL }, |kit, fields| {
            tampered_in(kit, fields, |tx, _| {
                let group = GenesisCovenantGroup::new(FIRST_FREE as u16, vec![output as u32]);
                TxBuilder::populate_genesis_covenants(tx, &[group]).unwrap();
            })
        });
    }
}

#[test]
fn the_script_length_frames_the_outputs() {
    // Signed: 3 KAS to a payee and the rest back to the account. A miner
    // folds the two outputs into one. The new output holds the payee's 3
    // KAS under a script made of the payee's script followed by the bytes
    // of the change record, and the change is gone: it has become fee.
    //
    // The number of outputs is not in the message. Without a length in
    // front of each script, the two lists of outputs are the same bytes.
    necessary_in(NO_LENGTH, Fields { length: false, ..ALL }, |kit, fields| {
        let (chain, account, signer, asset) = funded(kit);
        let outputs = vec![pay(3 * KAS), change(kit, account.id, 7 * KAS - FEE)];
        let honest = Raw::honest(kit, &spend(&account, &signer, chain.after(0), vec![asset], outputs));
        let signature = signature(&honest, &chain, 0, fields);
        assert_accepted(&honest.build(kit, &signature), &honest.entries());

        let mut folded = honest.clone();
        let back = folded.outputs.pop().unwrap();
        let payee = folded.outputs.pop().unwrap();
        let mut program = payee.script_public_key.script().to_vec();
        program.extend_from_slice(&back.value.to_le_bytes());
        program.extend_from_slice(&[0; 32]);
        program.extend_from_slice(&versioned_script(&back.script_public_key));
        let script = ScriptPublicKey::from_vec(payee.script_public_key.version(), program);
        folded.outputs.push(TransactionOutput::new(payee.value, script));
        assert_eq!(folded.outputs.len() + 1, honest.outputs.len());
        assert_eq!(message(&folded, Fields { length: false, ..ALL }), message(&honest, Fields { length: false, ..ALL }));
        assert_ne!(message(&folded, ALL), message(&honest, ALL));
        (folded.build(kit, &signature), folded.entries(), AT_OTS_CONTROLLER)
    });
}

#[test]
fn the_lock_time_is_signed() {
    // A relayer sets a lock time on a spend that was signed without one.
    necessary_in(NO_LOCK_TIME, Fields { lock_time: false, ..ALL }, |kit, fields| tampered_in(kit, fields, |tx, _| tx.lock_time = 500));
}

// ---------------------------------------------------------------------------
// Rules that another rule covers
// ---------------------------------------------------------------------------

#[test]
fn a_copy_outside_every_covenant_cannot_be_spent_anyway() {
    // Anyone can pay to a controller's script in an output that belongs
    // to no covenant. The script refuses to run on an output
    // without a covenant ID. Without that rule the copy still cannot be
    // spent: the entry returns a successor, the compiler asks for exactly
    // one output that continues the input's covenant, and an input without
    // a covenant ID has none. The owner signs here, under the zero ID the
    // script would read, to give the copy every chance.
    let copy = |kit: &OtsKit<'_>| {
        let (chain, account, mut signer, asset) = funded(kit);
        signer.coin.utxo.covenant_id = None;
        signer.id = Hash::default();
        let mut layout = Raw::honest(kit, &spend(&account, &signer, chain.after(0), vec![asset], vec![pay(10 * KAS - FEE)]));
        layout.outputs[AT_OTS_CONTROLLER].covenant = None;
        (chain, layout)
    };
    let orphaned = |kit: &OtsKit<'_>| {
        let (chain, layout) = copy(kit);
        (layout.owner_signed(kit, chain.key(0)), layout.entries(), AT_OTS_CONTROLLER)
    };
    // The same with output 1 starting a covenant that the copy authorizes,
    // which is the nearest thing to a successor it can have. The owner
    // signs the output with the covenant ID it starts. The engine counts
    // only outputs that continue the input's own covenant (kaspa-txscript,
    // `CovenantsContext::from_tx`), so the count is still zero.
    let born = |kit: &OtsKit<'_>| {
        let (chain, mut layout) = copy(kit);
        // The ID of a new covenant is fixed by the outpoint that starts it
        // and by the outputs it starts, so a draft gives it.
        let mut draft = layout.owner_signed(kit, chain.key(0));
        let group = GenesisCovenantGroup::new(AT_OTS_CONTROLLER as u16, vec![AT_OTS_CONTROLLER as u32]);
        TxBuilder::populate_genesis_covenants(&mut draft, std::slice::from_ref(&group)).unwrap();
        layout.outputs[AT_OTS_CONTROLLER].covenant = draft.outputs[AT_OTS_CONTROLLER].covenant;
        assert!(layout.outputs[AT_OTS_CONTROLLER].covenant.is_some());
        let tx = layout.owner_signed(kit, chain.key(0));
        // The binding the owner signed is the one the engine expects:
        // computed again from the signed transaction it is the same.
        let mut again = tx.clone();
        again.outputs[AT_OTS_CONTROLLER].covenant = None;
        TxBuilder::populate_genesis_covenants(&mut again, &[group]).unwrap();
        assert_eq!(again.outputs[AT_OTS_CONTROLLER].covenant, tx.outputs[AT_OTS_CONTROLLER].covenant);
        (tx, layout.entries(), AT_OTS_CONTROLLER)
    };
    let own = cut(OTS, "require(id != zero);");
    let build = weakened(&[own]);
    build.works(ALL);
    build.refuses(orphaned);
    build.refuses(born);
    // The rule about where the successor stands reads the same successor.
    // It is not what refuses: without it the copy is refused all the same.
    let build = weakened(&[own, cut(EFFECTS, "require(OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex);")]);
    build.refuses(orphaned);
    build.refuses(born);

    // In these transactions the account at input 0 refuses as well: it
    // asks for the ID it names at input 1, and the copy carries none.
    // That is no cover for the rule. A copy need not stand behind that
    // account: whatever carries a covenant ID at input 0 is an account to
    // its script, and then only the copy's own script refuses.
    for attack in [orphaned(&kit()), born(&kit())] {
        assert_rejected(&attack.0, &attack.1, AT_OTS_CONTROLLER);
        assert_rejected(&attack.0, &attack.1, AT_ACCOUNT);
    }
}

/// Two accounts that name one controller, each with a 10 KAS asset.
fn shared(kit: &OtsKit<'_>) -> (Chain, OtsController, [(Account, Coin); 2]) {
    let chain = Chain::new(0x10, 3);
    let (first, signer) = open_account(kit, 0x71, chain.head());
    let second = open_account_naming(kit, 0x81, signer.id);
    let held = [(first, 0x72), (second, 0x82)].map(|(account, tag)| {
        let asset = deposit(kit, account.id, tag, 10 * KAS);
        (account, asset)
    });
    (chain, signer, held)
}

/// A signature for a payment out of the first of two accounts that share a
/// controller, presented with the second account in its place. The second
/// account's coins hold the same amounts.
fn other_account_pays(kit: &OtsKit<'_>, fields: Fields) -> Attack {
    let (chain, signer, [(first, first_asset), (second, second_asset)]) = shared(kit);
    assert_ne!(first.id, second.id);
    let pays = |account: &Account, asset: Coin| {
        Raw::honest(kit, &spend(account, &signer, chain.after(0), vec![asset], vec![pay(10 * KAS - FEE)]))
    };
    let signed = pays(&first, first_asset);
    let signature = signature(&signed, &chain, 0, fields);
    assert_accepted(&signed.build(kit, &signature), &signed.entries());
    let moved = pays(&second, second_asset);
    (moved.build(kit, &signature), moved.entries(), AT_OTS_CONTROLLER)
}

#[test]
fn a_signature_is_for_one_account_twice_over() {
    // A controller does not name an account, so two accounts can name the
    // same one, and it then signs for both. A signature must be for one of
    // them, or whoever carries it chooses which account pays.
    //
    // Two things say which. The message names the account. And the effects
    // hold the account's outpoint, its asset's outpoint and the covenant ID
    // of its successor.
    let (tx, entries, index) = other_account_pays(&kit(), ALL);
    assert_rejected(&tx, &entries, index);

    // Without the field the effects still say it.
    let build = weakened(&[NO_ACCOUNT]);
    let fields = Fields { account: false, ..ALL };
    build.works(fields);
    build.refuses(|kit| other_account_pays(kit, fields));

    // Without outpoints and covenant IDs in the effects the field still
    // says it.
    let unnamed = Fields { txid: false, index: false, binding: false, ..ALL };
    let build = weakened(&[NO_OUTPOINT, NO_BINDING]);
    build.works(unnamed);
    build.refuses(|kit| other_account_pays(kit, unnamed));

    // Without both, nothing does: the account has no objection either,
    // since both accounts hold the same script and name this controller.
    // Either alone is enough. The field stays because it is the one a
    // signer can read: an account ID in a fixed place, not a property of a
    // hash over the whole transaction.
    necessary_with(&[NO_OUTPOINT, NO_BINDING, NO_ACCOUNT], ALL, Fields { account: false, ..unnamed }, other_account_pays);
}

/// One chain used for two accounts, which a wallet should never do: two
/// controllers that hold the same guard, each named by an account of its
/// own. The owner signs a payment out of the first account in `fields`.
/// Somebody shows the signature to the same payment with the account and
/// the controller each taken from the first pair (0) or from the second
/// (1), as `from` says.
fn shown_to_a_twin(kit: &OtsKit<'_>, fields: Fields, from: [usize; 2]) -> Attack {
    let chain = Chain::new(0x10, 3);
    let pairs = [open_account(kit, 0x71, chain.head()), open_account(kit, 0x81, chain.head())];
    assert_eq!(pairs[0].1.state, pairs[1].1.state);
    assert_ne!(pairs[0].1.id, pairs[1].1.id);
    let pays = |[account, signer]: [usize; 2]| {
        let asset = deposit(kit, pairs[account].0.id, 0x72 + 0x10 * account as u8, 10 * KAS);
        Raw::honest(kit, &spend(&pairs[account].0, &pairs[signer].1, chain.after(0), vec![asset], vec![pay(10 * KAS - FEE)]))
    };
    let signed = pays([0, 0]);
    let signature = signature(&signed, &chain, 0, fields);
    assert_accepted(&signed.build(kit, &signature), &signed.entries());
    let shown = pays(from);
    (shown.build(kit, &signature), shown.entries(), AT_OTS_CONTROLLER)
}

#[test]
fn a_signature_is_for_one_controller_by_more_than_the_field() {
    // Two controllers hold the same guard. A signature for the first
    // cannot be shown to the second. With the controller ID out of the
    // message that is still so.
    let fields = Fields { signer: false, ..ALL };
    let build = weakened(&[NO_SIGNER]);
    build.works(fields);
    let kit = build.kit();

    // The second controller behind its own account. The message names
    // another account, and the effects hold other outpoints and other
    // covenant IDs at outputs 0 and 1.
    build.refuses(|kit| shown_to_a_twin(kit, fields, [1, 1]));
    // The second controller in the place of the first, behind the first
    // account. Two inputs refuse. The account does: it names one
    // controller and asks for that ID at input 1
    // (`require(OpInputCovenantId(1) == controller);` in account.ag). The
    // controller does: the effects hold the first controller's outpoint
    // and its covenant ID at output 1.
    let (tx, entries, _) = shown_to_a_twin(&kit, fields, [0, 1]);
    assert_rejected(&tx, &entries, AT_ACCOUNT);
    assert_rejected(&tx, &entries, AT_OTS_CONTROLLER);

    // So three things say which controller a signature is for: the field,
    // the effects, and the account, which is not this script.
    //
    // Without the field, and without outpoints and covenant IDs in the
    // effects, the second controller behind the first account is to its
    // own script the transaction that was signed. It passes. The account's
    // rule alone refuses.
    let unnamed = Fields { txid: false, index: false, binding: false, ..fields };
    let build = weakened(&[NO_SIGNER, NO_OUTPOINT, NO_BINDING]);
    build.works(unnamed);
    let (tx, entries, _) = shown_to_a_twin(&build.kit(), unnamed, [0, 1]);
    for index in [AT_OTS_CONTROLLER, FIRST_FREE] {
        run(&tx, &entries, index).unwrap();
    }
    assert_rejected(&tx, &entries, AT_ACCOUNT);
    // With the field back, the controller refuses by itself.
    let build = weakened(&[NO_OUTPOINT, NO_BINDING]);
    build.refuses(|kit| shown_to_a_twin(kit, Fields { signer: true, ..unnamed }, [0, 1]));

    // Without all three, nothing says it. This copy cuts a rule of the
    // account too, the one above, which no other case here does. The
    // payment is the one the owner signed. What moves is the wrong
    // controller: the second gives up a key nobody used for it, and the
    // first still waits for a key that has signed.
    let naming = cut(ACCOUNT, "require(OpInputCovenantId(1) == controller);");
    necessary_with(&[NO_SIGNER, NO_OUTPOINT, NO_BINDING, naming], ALL, unnamed, |kit, fields| shown_to_a_twin(kit, fields, [0, 1]));
}

#[test]
fn the_guard_in_the_message_is_covered_by_the_controllers_outpoint() {
    // One key opens two guards: the one that commits to its predecessor,
    // and the one a chain's last key would have, which commits to zero.
    // The message names the guard, so a signature is for one of them.
    //
    // On a chain the field adds nothing. The effects hold the controller's
    // outpoint, and an outpoint is one output with one guard. The twin
    // below is fabricated: the same outpoint holding the other guard. The
    // weakened copy takes the signature for it. No chain holds such a
    // twin, so this is no attack. It shows what the field would be for if
    // the outpoint were not signed.
    necessary_in(NO_GUARD, Fields { guard: false, ..ALL }, |kit, fields| {
        let (chain, account, signer, asset) = funded(kit);
        let signed = Raw::honest(kit, &spend(&account, &signer, chain.after(0), vec![asset], vec![pay(10 * KAS - FEE)]));
        let signature = signature(&signed, &chain, 0, fields);
        assert_accepted(&signed.build(kit, &signature), &signed.entries());

        let other = link([0; 32], chain.key(0).public_key());
        assert_ne!(other, chain.head());
        let mut twin = signed.clone();
        twin.signer.state.guard = other;
        twin.signer.coin.utxo.script_public_key = holding(kit, other);
        assert_eq!(twin.signer.coin.outpoint, signed.signer.coin.outpoint);
        (twin.build(kit, &signature), twin.entries(), AT_OTS_CONTROLLER)
    });
}

/// A chain's last key signs a spend that installs the head of the owner's
/// fresh chain. Somebody rewrites the witness and output 1 to install a
/// chain of its own.
fn another_chain_installed(kit: &OtsKit<'_>, fields: Fields) -> Attack {
    let chain = Chain::new(0x10, 1);
    let (account, signer) = open_account(kit, 0x71, chain.head());
    let asset = deposit(kit, account.id, 0x72, 10 * KAS);
    let fresh = Chain::new(0x40, 2);
    let signed = Raw::honest(kit, &spend(&account, &signer, fresh.head(), vec![asset], vec![pay(10 * KAS - FEE)]));
    let signature = signature(&signed, &chain, 0, fields);
    assert_accepted(&signed.build(kit, &signature), &signed.entries());

    let theirs = Chain::new(0xd0, 2);
    let mut taken = signed.clone();
    taken.previous = theirs.head();
    taken.outputs[AT_OTS_CONTROLLER].script_public_key = holding(kit, theirs.head());
    (taken.build(kit, &signature), taken.entries(), AT_OTS_CONTROLLER)
}

#[test]
fn the_successor_guard_is_covered_by_the_signed_output() {
    // A key that is not its chain's last installs the predecessor its
    // guard commits to, and nothing else. A chain's last key installs
    // whatever `previous` says, so that word must be the signer's.
    //
    // The message names it. With the field out of the message it is still
    // signed: the successor holds it, the successor is output 1, and the
    // script of every output is in the effects.
    let fields = Fields { previous: false, ..ALL };
    let build = weakened(&[NO_PREVIOUS]);
    build.works(fields);
    build.refuses(|kit| another_chain_installed(kit, fields));

    // Take the scripts out of the effects too, and whoever sees the
    // signature installs its own chain. The controller is then theirs, and
    // with it the account and everything it holds.
    necessary_with(&[NO_PREVIOUS, NO_SCRIPT], ALL, Fields { script: false, ..fields }, another_chain_installed);
}

#[test]
fn the_tags_separate_domains_and_nothing_else() {
    // The four tags are constant prefixes. Removing them lets nothing
    // through that could be built here. What they do is keep these bytes
    // apart from anything else the same key might sign. That matters
    // because the signature is upstream's and is made in upstream's digest
    // domain, "KOC2/msg", which upstream's vault also signs in.
    let untagged = Fields { tags: false, ..ALL };
    let build = weakened(&[
        cut(EFFECTS, "byte[] spent = byte[](\"KOA1/in\");").with("byte[] spent = byte[](\"\");"),
        cut(EFFECTS, "byte[] created = byte[](\"KOA1/out\");").with("byte[] created = byte[](\"\");"),
        cut(EFFECTS, "byte[](\"KOA1/fx\") + "),
        cut(OTS, "byte[](\"KOA1/spend\") + "),
    ]);
    build.works(untagged);

    for (kit, own, foreign) in [(kit(), ALL, untagged), (build.kit(), untagged, ALL)] {
        let (chain, layout) = payment(&kit);
        // A message in the other format is another message.
        assert_rejected(&sign(&kit, &layout, &chain, 0, foreign), &layout.entries(), AT_OTS_CONTROLLER);
        // Tried: an intent of upstream's vault, signed by the same key for
        // the same covenant ID, guard and predecessor. Its bytes start
        // "KOC2/pay" and it is refused with or without the tags.
        let mut intent = b"KOC2/pay".to_vec();
        intent.extend_from_slice(&layout.signer.id.as_bytes());
        intent.extend_from_slice(&layout.signer.state.guard);
        intent.extend_from_slice(&layout.previous);
        for number in [1u64, 10 * KAS - FEE, FEE] {
            intent.extend_from_slice(&number.to_le_bytes());
        }
        intent.push(0);
        intent.extend_from_slice(&versioned_script(&other_script()));
        assert_rejected(&layout.build(&kit, &chain.key(0).sign_v2(&intent)), &layout.entries(), AT_OTS_CONTROLLER);
        // The tampering every other case tries is refused all the same.
        let mut tx = sign(&kit, &layout, &chain, 0, own);
        assert_accepted(&tx, &layout.entries());
        tx.outputs[FIRST_FREE].script_public_key = other_script();
        tx.finalize();
        assert_rejected(&tx, &layout.entries(), AT_OTS_CONTROLLER);
    }
}
