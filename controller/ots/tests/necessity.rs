//! Each rule in the one-time-signature controller's script is there for a
//! reason, and the tests can tell.
//!
//! The subject is the script that signs: `contracts/ots_controller.ag`. In
//! every case here the account names the controller directly: the account
//! is input 0 and the controller stands right after it at input 1. A
//! controller that holds no key can stand between the two. The rules of such a one are removed one by
//! one in its own package (`controller/recoverable/tests/necessity.rs`).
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
//! kaa-account): its successor stands at the output of its own index with
//! the same value, and the controller it names stands right after it. A
//! transaction that broke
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
//! - `OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex`:
//!   the controller's successor sits behind the payee.
//! - the check of the helper signature against the engine's signing hash
//!   (`checkSig`): a payee is redirected under the owner's witness.
//! - the check of the helper signature against `m` (`checkMsgSig`): the
//!   same, with a fresh helper signature beside the signed `m`.
//! - `m` in the message: the one-time signature serves any transaction.
//!
//! One case cuts the check of the one-time signature as a whole, to show
//! that a fresh helper signature with the new hash as `m` passes both
//! helper checks and is refused by that check alone.
//!
//! No rule says at which input the controller stands. So a second
//! one-time-signature controller can sign along in the same transaction,
//! each under its own ID. One case builds that transaction against the
//! shipped script, with nothing cut, and every input passes. Nobody gains
//! by it: each signature covers the whole transaction, and the account
//! still asks for the controller it names right after it.
//!
//! Rules with no attack found (and what covers for each):
//!
//! - `id != zero`: the entry returns a successor, and an input outside
//!   every covenant has none. The engine counts only outputs that continue
//!   the input's own covenant.
//! - the controller ID in the message: the signing hash covers the
//!   controller's outpoint and its successor's covenant ID. And the account
//!   names one controller:
//!   `require(OpInputCovenantId(this.activeInputIndex + 1) == controller)`
//!   in its script refuses any other right after it. The field, the hash
//!   or that rule would each do alone. With all three gone a signature passes with
//!   another controller that holds the same guard.
//! - the account ID in the message: the signing hash covers the account's
//!   outpoint and its successor's covenant ID. Either would do alone.
//! - the guard in the message: the signing hash covers the controller's
//!   outpoint and the script it spends, which holds the guard.
//! - `previous` in the message: the successor's script holds it, and the
//!   signing hash covers output 1 like every output.
//! - the `KOA1/spend` tag: it separates these bytes from anything else the
//!   same key might sign. Nothing here signs anything else.

mod common;

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

use argent_runtime::TxBuilder;
use common::*;
use kaa_account::Framework;
use kaa_controller_ots::{
    Account, Coin, OtsController, OtsKit, OtsState, Scripts, Signature, SpendMessage, Word, link, message::helper_signature,
};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, GenesisCovenantGroup, ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry},
};

// ---------------------------------------------------------------------------
// Weakened builds
// ---------------------------------------------------------------------------

const OTS: &str = "ots_controller.ag";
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
fn necessary_in(cuts: &[Cut], weak: Fields, attack: impl Fn(&OtsKit<'_>, Fields) -> Attack) -> &'static Weak {
    necessary_with(cuts, ALL, weak, attack)
}

// ---------------------------------------------------------------------------
// What is signed, field by field
// ---------------------------------------------------------------------------

/// Which parts a signed message holds. The shipped script's message holds
/// all of them.
#[derive(Clone, Copy)]
struct Fields {
    tag: bool,
    signer: bool,
    account: bool,
    guard: bool,
    previous: bool,
    /// `m`, the engine's signing hash of the controller's input.
    sighash: bool,
}

const ALL: Fields = Fields { tag: true, signer: true, account: true, guard: true, previous: true, sighash: true };

/// The cut that takes each field out of the script.
const NO_SIGNER: Cut = cut(OTS, "byte[](\"KOA1/spend\") + id + account").with("byte[](\"KOA1/spend\") + account");
const NO_ACCOUNT: Cut = cut(OTS, " + id + account + guard").with(" + id + guard");
const NO_GUARD: Cut = cut(OTS, " + account + guard + previous").with(" + account + previous");
const NO_PREVIOUS: Cut = cut(OTS, " + guard + previous + m").with(" + guard + m");
const NO_SIGHASH: Cut = cut(OTS, " + m);").with(");");

/// The two helper checks and the check of the one-time signature.
const ENGINE_CHECK: Cut = cut(OTS, "        require(checkSig(sig(byte[65](byte[](helper + byte[1](0x01)))), helper_key));\n");
const STACK_CHECK: Cut = cut(OTS, "        require(checkMsgSig(datasig(helper), m, helper_key));\n");
const ONE_TIME_CHECK: Cut = cut(
    OTS,
    "        byte[32] digest = blake3(byte[](byte[](\"KOC2/msg\") + salt + message));
        byte[32] pk = recover_key(digest, proof);
        if (blake3(byte[](byte[](\"KOC1/link\") + previous + pk)) != guard) {
            require(blake3(byte[](byte[](\"KOC1/link\") + zero + pk)) == guard);
        }
",
);

/// The message bytes for `layout` with only `fields` in them, assembled
/// without the wallet-side sanity checks.
fn message(layout: &Raw, fields: Fields) -> Vec<u8> {
    let mut bytes = if fields.tag { b"KOA1/spend".to_vec() } else { Vec::new() };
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
    if fields.sighash {
        bytes.extend_from_slice(&layout.sighash());
    }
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

/// What an attacker puts in the witness, from the `m` the owner signed and
/// the signing hash of the changed transaction: an `m` and a helper
/// signature.
type Rewitness = fn(signed: Word, new: Word) -> (Word, [u8; 64]);

/// That payment signed by the owner, with its first payee then sent to
/// another script. The one-time signature is kept, and the witness carries
/// `m` and the helper signature `helper` makes for the changed
/// transaction: `None` keeps the owner's witness as it is.
fn redirected(kit: &OtsKit<'_>, helper: Option<Rewitness>) -> Attack {
    let (chain, layout) = payment(kit);
    let signature = signature(&layout, &chain, 0, ALL);
    let mut tx = layout.build(kit, &signature);
    let entries = layout.entries();
    assert_accepted(&tx, &entries);
    tx.outputs[FIRST_FREE].script_public_key = other_script();
    tx.finalize();
    if let Some(helper) = helper {
        let (m, helper) = helper(layout.sighash(), sighash(&tx, &entries, AT_OTS_CONTROLLER));
        tx.inputs[AT_OTS_CONTROLLER].signature_script =
            kit.ots_controller_unlock_with_helper(&layout.signer.state, AT_ACCOUNT, layout.previous, &signature, m, &helper).unwrap();
        tx.finalize();
    }
    (tx, entries, AT_OTS_CONTROLLER)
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
    // account has the same rule for itself and none for the controller.
    necessary(cut(OTS, "require(next.value == self.value);").with("unrestricted(next.value);"), |kit| {
        let (chain, account, signer, asset) = funded(kit);
        let mut layout = Raw::honest(kit, &spend(&account, &signer, chain.after(0), vec![asset], vec![pay(10 * KAS)]));
        layout.outputs[AT_OTS_CONTROLLER].value = RESERVE - FEE;
        (layout.owner_signed(kit, chain.key(0)), layout.entries(), AT_OTS_CONTROLLER)
    });
}

#[test]
fn a_controller_acts_for_an_account_in_front_of_it() {
    // Signed by a careless owner. Whatever sits at the input the witness
    // points at is the account a controller signs for, and what it signs
    // names that covenant ID. A coin outside every covenant carries zero. Nobody is robbed: without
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
    // The controller stands at input 1, where an account at input 0 would
    // ask for it, and its witness points at input 0. No account is there
    // to ask, and the coin's script asks for nothing but its own
    // signature.
    necessary(cut(OTS, "require(account != zero);"), |kit| {
        let (chain, account, signer, _) = funded(kit);
        let front = ordinary_coin(0x7c, KAS);
        let mut layout = Raw::honest(kit, &spend(&account, &signer, chain.after(0), vec![], vec![]));
        layout.account = Account { id: Hash::default(), coin: front.clone(), state: account.state };
        layout.outputs[AT_ACCOUNT] = TransactionOutput::new(KAS - FEE, ordinary_script());
        let m = layout.sighash();
        let signature = chain.key(0).sign_v2(&layout.message_with(m));
        let inputs = [
            Extra::ordinary(front),
            Extra {
                coin: signer.coin.clone(),
                unlock: kit.ots_controller_unlock(&signer.state, AT_ACCOUNT, layout.previous, &signature, m).unwrap(),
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

/// A payment of the account's asset with two one-time-signature
/// controllers in it: `front` at input 1 and `behind` at input 2, each with
/// its successor at the output of its own index. Each signs the engine's
/// signing hash of its own input under its own ID with the first key of
/// its chain.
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
    // The same account as the controller at input 1 signs for, under the
    // other controller's ID, guard and successor guard, and the signing
    // hash of input 2.
    let m = sighash(&layout.unsigned(), &layout.entries(), FIRST_FREE);
    let theirs = SpendMessage {
        controller_id: other.id.as_bytes(),
        account_id: account.id.as_bytes(),
        guard: other.state.guard,
        previous: chain.after(0),
        sighash: m,
    };
    let signature = chain.key(0).sign_v2(&theirs.bytes().unwrap());
    layout.extras[0].unlock = kit.ots_controller_unlock(&other.state, AT_ACCOUNT, chain.after(0), &signature, m).unwrap();
    (layout.owner_signed(kit, front.1.key(0)), layout.entries())
}

#[test]
fn a_second_controller_may_sign_along() {
    // Nothing is cut here. No rule says at which input a controller
    // stands, so two one-time-signature controllers can stand in one
    // transaction: the one the account names right after it, and a second
    // one behind that, which signs the same transaction under its own ID.
    // Every input of it passes the shipped script.
    //
    // Nobody gains by it. Each signature covers the whole transaction
    // through the signing hash of its own input, so the second controller
    // adds nothing that the first has not signed and takes nothing away.
    // And the account still asks for the controller it names right after
    // it, so the second one decides nothing for the account.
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
    // refuses: `require(OpInputCovenantId(this.activeInputIndex + 1) ==
    // controller);` in its script.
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
    necessary(cut(OTS, "require(OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex);"), |kit| {
        let (chain, account, signer, asset) = funded(kit);
        let mut layout = Raw::honest(kit, &spend(&account, &signer, chain.after(0), vec![asset], vec![pay(10 * KAS - FEE)]));
        layout.outputs.swap(AT_OTS_CONTROLLER, FIRST_FREE);
        (layout.owner_signed(kit, chain.key(0)), layout.entries(), AT_OTS_CONTROLLER)
    });
}

// ---------------------------------------------------------------------------
// The helper signature
// ---------------------------------------------------------------------------

#[test]
fn without_the_check_against_the_engine_a_redirected_payee_passes() {
    // Nobody's key: somebody who saw the signed transaction sends the
    // payee's output elsewhere and keeps the owner's witness. Without the
    // check against the engine's signing hash, `m` is whatever the witness
    // says, and the witness still holds the `m` the owner signed.
    necessary(ENGINE_CHECK, |kit| redirected(kit, None));
}

#[test]
fn without_the_check_against_m_a_fresh_helper_signature_with_the_signed_m_passes() {
    // Nobody's key: the same, with a helper signature made afresh over the
    // changed transaction, which anyone can make. The check against the
    // engine's hash passes. Without the check against `m`, the `m` the
    // owner signed is never compared with that hash.
    necessary(STACK_CHECK, |kit| redirected(kit, Some(|signed, new| (signed, helper_signature(&new)))));
}

#[test]
fn a_fresh_helper_signature_with_the_new_hash_passes_both_helper_checks() {
    // Nobody's key: the same, with the new hash as `m`. Both helper checks
    // pass, and the one-time signature, which is over the message with the
    // signed `m`, is what refuses it. A copy without that check takes it.
    necessary(ONE_TIME_CHECK, |kit| redirected(kit, Some(|_, new| (new, helper_signature(&new)))));
}

#[test]
fn the_signing_hash_in_the_message_ties_the_signature_to_the_transaction() {
    // Nobody's key: without `m` in the message the one-time signature says
    // nothing about the transaction. Whoever holds it builds another
    // transaction, puts that one's hash and a helper signature over it in
    // the witness, and pays itself.
    necessary_in(&[NO_SIGHASH], Fields { sighash: false, ..ALL }, |kit, fields| {
        let (chain, layout) = payment(kit);
        let signature = signature(&layout, &chain, 0, fields);
        assert_accepted(&layout.build(kit, &signature), &layout.entries());
        let mut theirs = layout.clone();
        theirs.outputs[FIRST_FREE].script_public_key = other_script();
        (theirs.build(kit, &signature), theirs.entries(), AT_OTS_CONTROLLER)
    });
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
    let build = weakened(&[own, cut(OTS, "require(OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex);")]);
    build.refuses(orphaned);
    build.refuses(born);

    // In these transactions the account at input 0 refuses as well: it
    // asks for the ID it names right after it, and the copy carries none.
    // That is no cover for the rule. A copy need not stand behind that
    // account: whatever carries a covenant ID at the input its witness
    // points at is an account to its script, and then only the copy's own
    // script refuses.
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
    // Two things say which. The message names the account. And the
    // engine's signing hash covers the account's outpoint, its asset's
    // outpoint and the covenant ID of its successor.
    let (tx, entries, index) = other_account_pays(&kit(), ALL);
    assert_rejected(&tx, &entries, index);
    // Without the field the hash still says it.
    let build = weakened(&[NO_ACCOUNT]);
    let fields = Fields { account: false, ..ALL };
    build.works(fields);
    build.refuses(|kit| other_account_pays(kit, fields));
    // Without the hash in the message the field still says it.
    let unhashed = Fields { sighash: false, ..ALL };
    let build = weakened(&[NO_SIGHASH]);
    build.works(unhashed);
    build.refuses(|kit| other_account_pays(kit, unhashed));
    // Without both, nothing does: the account has no objection either,
    // since both accounts hold the same script and name this controller.
    // Either alone is enough. The field stays because it is the one a
    // signer can read: an account ID in a fixed place, not a property of a
    // hash over the whole transaction.
    necessary_with(&[NO_SIGHASH, NO_ACCOUNT], ALL, Fields { account: false, ..unhashed }, other_account_pays);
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
    // another account, and the signing hash covers other outpoints and
    // other covenant IDs at outputs 0 and 1.
    build.refuses(|kit| shown_to_a_twin(kit, fields, [1, 1]));
    // The second controller in the place of the first, behind the first
    // account. Two inputs refuse. The account does: it names one
    // controller and asks for that ID at the input right after it
    // (`require(OpInputCovenantId(this.activeInputIndex + 1) == controller);`
    // in account.ag). The
    // controller does: the signing hash covers the first controller's
    // outpoint and its covenant ID at output 1.
    let (tx, entries, _) = shown_to_a_twin(&kit, fields, [0, 1]);
    assert_rejected(&tx, &entries, AT_ACCOUNT);
    assert_rejected(&tx, &entries, AT_OTS_CONTROLLER);
    // So three things say which controller a signature is for: the field,
    // the signing hash, and the account, which is not this script.
    //
    // Without the field and without the hash in the message, the second
    // controller behind the first account is to its own script the
    // transaction that was signed. It passes. The account's rule alone
    // refuses.
    let unnamed = Fields { sighash: false, ..fields };
    let build = weakened(&[NO_SIGNER, NO_SIGHASH]);
    build.works(unnamed);
    let (tx, entries, _) = shown_to_a_twin(&build.kit(), unnamed, [0, 1]);
    for index in [AT_OTS_CONTROLLER, FIRST_FREE] {
        run(&tx, &entries, index).unwrap();
    }
    assert_rejected(&tx, &entries, AT_ACCOUNT);
    // With the field back, the controller refuses by itself.
    let build = weakened(&[NO_SIGHASH]);
    build.refuses(|kit| shown_to_a_twin(kit, Fields { signer: true, ..unnamed }, [0, 1]));
    // Without all three, nothing says it. This copy cuts a rule of the
    // account too, the one above, which no other case here does. The
    // payment is the one the owner signed. What moves is the wrong
    // controller: the second gives up a key nobody used for it, and the
    // first still waits for a key that has signed.
    let naming = cut(ACCOUNT, "require(OpInputCovenantId(this.activeInputIndex + 1) == controller);");
    necessary_with(&[NO_SIGNER, NO_SIGHASH, naming], ALL, unnamed, |kit, fields| shown_to_a_twin(kit, fields, [0, 1]));
}

#[test]
fn the_guard_in_the_message_is_covered_by_the_signing_hash() {
    // One key opens two guards: the one that commits to its predecessor,
    // and the one a chain's last key would have, which commits to zero.
    // The message names the guard, so a signature is for one of them.
    //
    // On a chain the field adds nothing. The signing hash covers the
    // controller's outpoint and the script it spends, and that script
    // holds the guard. The twin below is fabricated: the same outpoint
    // holding the other guard. A copy without the field refuses it. A copy
    // without the field and without the hash in the message takes the
    // signature for it. No chain holds such a twin, so this is no attack.
    // It shows what the field would be for if the hash did not cover the
    // spent script.
    let twin = |kit: &OtsKit<'_>, fields: Fields| {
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
    };
    let fields = Fields { guard: false, ..ALL };
    let build = weakened(&[NO_GUARD]);
    build.works(fields);
    build.refuses(|kit| twin(kit, fields));
    necessary_in(&[NO_GUARD, NO_SIGHASH], Fields { sighash: false, ..fields }, twin);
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
    // signing hash covers the script of every output.
    let fields = Fields { previous: false, ..ALL };
    let build = weakened(&[NO_PREVIOUS]);
    build.works(fields);
    build.refuses(|kit| another_chain_installed(kit, fields));
    // Take the hash out of the message too, and whoever sees the signature
    // installs its own chain. The controller is then theirs, and with it
    // the account and everything it holds.
    necessary_with(&[NO_PREVIOUS, NO_SIGHASH], ALL, Fields { sighash: false, ..fields }, another_chain_installed);
}

#[test]
fn the_tag_separates_domains_and_nothing_else() {
    // The tag is a constant prefix. Removing it lets nothing through that
    // could be built here. What it does is keep these bytes apart from
    // anything else the same key might sign. That matters because the
    // signature is upstream's and is made in upstream's digest domain,
    // "KOC2/msg", which upstream's vault also signs in.
    let untagged = Fields { tag: false, ..ALL };
    let build = weakened(&[cut(OTS, "byte[](\"KOA1/spend\") + ")]);
    build.works(untagged);
    for (kit, own, foreign) in [(kit(), ALL, untagged), (build.kit(), untagged, ALL)] {
        let (chain, layout) = payment(&kit);
        // A message in the other format is another message.
        assert_rejected(&sign(&kit, &layout, &chain, 0, foreign), &layout.entries(), AT_OTS_CONTROLLER);
        // Tried: an intent of upstream's vault, signed by the same key for
        // the same covenant ID, guard and predecessor. Its bytes start
        // "KOC2/pay" and it is refused with or without the tag.
        let mut intent = b"KOC2/pay".to_vec();
        intent.extend_from_slice(&layout.signer.id.as_bytes());
        intent.extend_from_slice(&layout.signer.state.guard);
        intent.extend_from_slice(&layout.previous);
        for number in [1u64, 10 * KAS - FEE, FEE] {
            intent.extend_from_slice(&number.to_le_bytes());
        }
        intent.push(0);
        let payee = other_script();
        intent.extend_from_slice(&payee.version().to_be_bytes());
        intent.extend_from_slice(payee.script());
        assert_rejected(&layout.build(&kit, &chain.key(0).sign_v2(&intent)), &layout.entries(), AT_OTS_CONTROLLER);
        // The tampering every other case tries is refused all the same.
        let mut tx = sign(&kit, &layout, &chain, 0, own);
        assert_accepted(&tx, &layout.entries());
        tx.outputs[FIRST_FREE].script_public_key = other_script();
        tx.finalize();
        assert_rejected(&tx, &layout.entries(), AT_OTS_CONTROLLER);
    }
}
