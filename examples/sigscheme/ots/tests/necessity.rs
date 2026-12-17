//! Each rule in the one-time-signature sigscheme's script is there for a reason, and the tests can
//! tell.
//!
//! The subject is the script that signs: `contracts/sigscheme.ag`. In every case here the account
//! names the sigscheme directly: the account is input 0 and the sigscheme input 1. A policy can
//! stand between the two. The rules of the recovery policy are removed one by one in its own crate,
//! `kaa-examples-policy-recovery`.
//!
//! Every case compiles a copy of the script with one rule removed, then runs one concrete
//! transaction against both. The shipped script must refuse it and the weakened copy must accept
//! the whole transaction, every input of it. If a weakened copy still refused, either the rule
//! would be redundant or the transaction would be failing for some unrelated reason and proving
//! nothing. A weakened copy is another script, so each case opens its own sigscheme and account for
//! it.
//!
//! "Every input" includes the account at input 0, which stands there as it is shipped. The account
//! has rules of its own (`src/account_rule.rs` in kaa-core-account): it comes back as one output
//! that holds its script, and the controller it names is among the inputs and receives the
//! reference to it. A transaction that broke one of them would show nothing about the sigscheme, so
//! no transaction that a weakened copy must accept does. Two cases differ and say so. One has no
//! account in its transaction: it is about the rule that asks for one. The other cuts a rule of the
//! account as well. It shows what a field of the message would be for if the account did not cover
//! it.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant rules on. It is not
//! acceptance by a node.
//!
//! Who attacks differs, and each case says who:
//!
//! - somebody with no key at all, or with nothing but a signature they saw;
//! - a careless holder of the right key, who signs a state the sigscheme could not get out of, or
//!   uses a key where no account is;
//! - the holder of the right key signing an odd layout. Nobody is robbed in these. The rule is what
//!   makes a position mean what the documents say.
//!
//! Rules with a working attack (what the weakened copy lets through):
//!
//! - `previous != zero`: the last key of a chain installs a zero guard, which no key opens.
//! - `previous != guard`: the last key of a chain leaves its guard in place and signs a second
//!   transaction.
//! - `account != zero`: a key signs with an ordinary coin where the account should be.
//! - the link rule: a stranger's key signs, pays itself and installs its own chain.
//! - `next.value == self.value`: the fee is taken out of the sigscheme.
//! - the check of the helper signature against the engine's signing hash (`checkSig`): a payee is
//!   redirected under the owner's witness.
//! - the check of the helper signature against `m` (`checkMsgSig`): the same, with a fresh helper
//!   signature beside the signed `m`.
//! - `m` in the message: the one-time signature serves any transaction.
//!
//! One case cuts the check of the one-time signature as a whole, to show that a fresh helper
//! signature with the new hash as `m` passes both helper checks and is refused by that check alone.
//!
//! No rule says at which input the sigscheme stands. So a second one-time-signature sigscheme can
//! sign along in the same transaction, each under its own ID. One case builds that transaction
//! against the shipped script, with nothing cut, and every input passes. Nobody gains by it: each
//! signature covers the whole transaction, and the account still asks the controller it names.
//!
//! Rules with no attack found (and what covers for each):
//!
//! - `id != zero`: the entry returns a successor, and an input outside every covenant has none. The
//!   engine counts only outputs that continue the input's own covenant.
//! - the sigscheme ID in the message: the signing hash covers the sigscheme's outpoint and its
//!   successor's covenant ID. And the account names one controller: its rule
//!   `ControllerReceivesCallerRef` asks the input that carries that ID and no other. The field, the
//!   hash or that rule would each do alone. With all three gone a signature passes with another
//!   sigscheme that holds the same guard.
//! - the account ID in the message: the signing hash covers the account's outpoint and its
//!   successor's covenant ID. Either would do alone.
//! - the guard in the message: the signing hash covers the sigscheme's outpoint and the script it
//!   spends, which holds the guard.
//! - `previous` in the message: the successor's script holds it, and the signing hash covers the
//!   successor like every output.
//! - the spend tag in the digest a key signs, which `contracts/sigscheme.ag` writes out: it keeps
//!   that digest apart from the other hashes of this crate. Nothing here hashes the same bytes
//!   otherwise.

mod common;

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

use argent_runtime::{Artifact, TxBuilder};
use common::*;
use kaa_core_account::{Account, AccountRule};
use kaa_devkit_argent::{Controller, Kit, LiveExt};
use kaa_devkit_wallet::{Coin, Live, Word};
use kaa_examples_sigscheme_ots::{Ots, Signature, SigningKey, SpendMessage};
use kaa_testing::WithoutRule;
use kaspa_consensus_core::{
    Hash,
    tx::{
        CovenantBinding, GenesisCovenantGroup, ScriptPublicKey, Transaction, TransactionOutput,
        UtxoEntry,
    },
};

/// One rule to take out: in `file`, the text `from` becomes `to`. The text must occur exactly once,
/// so that a stale cut cannot silently do nothing.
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
        assert_eq!(
            source.matches(self.from).count(),
            1,
            "`{}` must occur exactly once in {}",
            self.from,
            self.file
        );
        source.replace(self.from, self.to)
    }
}

/// A weakened build of the script.
struct Weak {
    ots: Artifact,
    /// The rule taken out of the account's script, when a cut is made there.
    account_rule: Option<AccountRule>,
    removed: Vec<&'static str>,
}

/// Compile the script without `cuts`. Each distinct set is compiled once.
fn weakened(cuts: &[Cut]) -> &'static Weak {
    static BUILT: OnceLock<Mutex<HashMap<String, &'static Weak>>> = OnceLock::new();
    let key: String = cuts
        .iter()
        .map(|cut| format!("{}\u{0}{}\u{0}{}\u{1}", cut.file, cut.from, cut.to))
        .collect();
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
    let ots = Ots::CONTRACTS
        .compile_edited(&directory.path().join("ots"), edit)
        .unwrap_or_else(|error| panic!("the weakened script does not compile: {error}"));
    let account_rule = cuts.iter().any(|cut| cut.file == ACCOUNT).then(|| {
        for cut in cuts.iter().filter(|cut| cut.file == ACCOUNT) {
            assert_eq!(
                cut.from, "ControllerReceivesCallerRef",
                "the one rule of the account a case takes out"
            );
            applied.set(applied.get() + 1);
        }
        AccountRule::ControllerReceivesCallerRef
    });
    assert_eq!(applied.get(), cuts.len(), "a cut names a file that is no contract source");
    let weak: &'static Weak = Box::leak(Box::new(Weak {
        ots,
        account_rule,
        removed: cuts.iter().map(|cut| cut.from).collect(),
    }));
    // Another case may have compiled the same cuts meanwhile. Keep one.
    let mut built = built.lock().unwrap();
    if let Some(found) = built.get(&key) {
        return found;
    }
    built.insert(key, weak);
    weak
}

/// What an attack hands back: the transaction, its spent entries and the input whose script has to
/// refuse it.
type Attack = (Transaction, Vec<UtxoEntry>, usize);

impl Weak {
    fn kit(&'static self) -> Kit<'static> {
        let kit = Kit::new(&[&self.ots]).unwrap();
        match self.account_rule {
            Some(rule) => kit.without_rule(rule),
            None => kit,
        }
    }

    /// Run `attack` against the shipped script, which must refuse it, and against this build, which
    /// must accept every input. `real` and `weak` tell the attack which of the two it faces, for a
    /// cut that changes what is signed.
    fn admits_with<F: Copy>(
        &'static self,
        real: F,
        weak: F,
        attack: impl Fn(&Kit<'_>, F) -> Attack,
    ) {
        let (tx, entries, index) = attack(&kit(), real);
        tx.assert_rejected(&entries, index);
        let (tx, entries, _) = attack(&self.kit(), weak);
        for index in 0..entries.len() {
            if let Err(error) = tx.run(&entries, index) {
                panic!(
                    "removing {:?} did not let the attack through: input {index}: {error}",
                    self.removed
                );
            }
        }
    }

    /// The reverse finding: this build still refuses `attack`.
    fn refuses(&'static self, attack: impl Fn(&Kit<'_>) -> Attack) {
        let (tx, entries, index) = attack(&self.kit());
        tx.assert_rejected(&entries, index);
    }

    /// The build is not simply broken: an honest payment signed in the format it expects passes.
    fn works(&'static self, fields: Fields) {
        let kit = self.kit();
        let (chain, layout) = payment(&kit);
        sign(&kit, &layout, &chain, 0, fields).assert_accepted(&layout.entries());
    }
}

/// One concrete attack per removed rule: the shipped script refuses it, and a copy without `cuts`
/// accepts the whole transaction. Returns that copy.
fn necessary_with<F: Copy>(
    cuts: &[Cut],
    real: F,
    weak: F,
    attack: impl Fn(&Kit<'_>, F) -> Attack,
) -> &'static Weak {
    let build = weakened(cuts);
    build.admits_with(real, weak, attack);
    build
}

fn necessary(cut: Cut, attack: impl Fn(&Kit<'_>) -> Attack) -> &'static Weak {
    necessary_with(&[cut], (), (), |kit, ()| attack(kit))
}

/// As [`necessary`], for a cut that changes what the message holds. The owner of the weakened copy
/// signs in `weak`, as its script expects.
fn necessary_in(
    cuts: &[Cut],
    weak: Fields,
    attack: impl Fn(&Kit<'_>, Fields) -> Attack,
) -> &'static Weak {
    necessary_with(cuts, ALL, weak, attack)
}

// ---------------------------------------------------------------------------
// What is signed, field by field
// ---------------------------------------------------------------------------

/// Which parts a signed message holds, and whether the digest a key signs holds the spend tag. The
/// shipped script's holds all of them.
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

/// The check of the one-time signature: the digest a key signs, the key recovered from the proof
/// and the link rule, as the script writes them out, from the line of the digest to the end of the
/// link rule.
fn one_time_check() -> Cut {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts").join(SOURCE),
    )
    .unwrap();
    let start = source.find("        byte[32] digest = ").unwrap();
    let last = "require(blake3(byte[](byte[1](0x02) + zero + pk)) == guard);\n        }\n";
    let end = start + source[start..].find(last).unwrap() + last.len();
    cut(SOURCE, Box::leak(source[start..end].to_string().into_boxed_str()))
}

/// The message bytes for `layout` with only `fields` in them, assembled without the wallet-side
/// sanity checks.
fn message(layout: &Raw, fields: Fields) -> Vec<u8> {
    let mut bytes = Vec::new();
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
    if fields.tag {
        chain.key(index).sign(&message(layout, fields))
    } else {
        untagged(chain, index, &message(layout, fields))
    }
}

/// The signature of key `index` of `chain` over `message` with no tag in the digest, `BLAKE3(salt
/// || message)`, as a script with the spend tag cut verifies it. The library signs with the tag
/// only, so the salt is ground here and the chain values come from the key.
fn untagged(chain: &Chain, index: usize, message: &[u8]) -> Signature {
    (0u64..)
        .find_map(|counter| {
            let salt = *blake3::hash(&counter.to_le_bytes()).as_bytes();
            let digest = *blake3::Hasher::new().update(&salt).update(message).finalize().as_bytes();
            let digits = Signature::digits_of(&digest);
            let sum: u16 = digits.iter().map(|digit| u16::from(*digit)).sum();
            (sum == Signature::TARGET_SUM)
                .then(|| Signature { salt, proof: chain.key(index).chain_values(&digits) })
        })
        .unwrap()
}

/// Sign `layout` in `fields` with key `index` of `chain` and build it.
fn sign(kit: &Kit<'_>, layout: &Raw, chain: &Chain, index: usize, fields: Fields) -> Transaction {
    layout.build(kit, &signature(layout, chain, index, fields))
}

// ---------------------------------------------------------------------------
// Scenes
// ---------------------------------------------------------------------------

/// An account on a three-key chain with one 10 KAS coin: the account, the controller it names,
/// which holds the chain, and the coin.
fn funded(kit: &Kit<'_>) -> (Chain, Live<Account>, Live<Ots>, Coin) {
    let chain = Chain::new(0x10, 3);
    let (account, signer) = open_account(kit, 0x71, chain.head());
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    (chain, account, signer, coin)
}

/// An honest payment to two payees from that coin, by key 0.
fn payment(kit: &Kit<'_>) -> (Chain, Raw) {
    let (chain, account, signer, coin) = funded(kit);
    let plan = spend(
        &account,
        &signer,
        chain.after(0),
        vec![coin],
        vec![pay(6 * KAS), pay(4 * KAS - FEE)],
    );
    (chain, Raw::honest(kit, &plan))
}

/// What an attacker puts in the witness, from the `m` the owner signed and the signing hash of the
/// changed transaction: an `m` and a helper signature.
type Rewitness = fn(signed: Word, new: Word) -> (Word, [u8; 64]);

/// That payment signed by the owner, with its first payee then sent to another script. The one-time
/// signature is kept, and the witness carries `m` and the helper signature `helper` makes for the
/// changed transaction: `None` keeps the owner's witness as it is.
fn redirected(kit: &Kit<'_>, helper: Option<Rewitness>) -> Attack {
    let (chain, layout) = payment(kit);
    let signature = signature(&layout, &chain, 0, ALL);
    let mut tx = layout.build(kit, &signature);
    let entries = layout.entries();
    tx.assert_accepted(&entries);
    tx.outputs[FIRST_FREE].script_public_key = ScriptPublicKey::other();
    tx.finalize();
    if let Some(helper) = helper {
        let (m, helper) = helper(layout.sighash(), sighash(&tx, &entries, AT_OTS));
        tx.inputs[AT_OTS].signature_script = signature_script(
            kit,
            &layout.signer.state,
            &layout.caller_ref(),
            AT_ACCOUNT,
            layout.previous,
            &signature,
            m,
            &helper,
        )
        .unwrap();
        tx.finalize();
    }
    (tx, entries, AT_OTS)
}

/// The last key of a one-key chain signs a spend that installs `previous`.
fn terminal_installs(kit: &Kit<'_>, previous: Word) -> Attack {
    let chain = Chain::new(0x10, 1);
    let (account, signer) = open_account(kit, 0x71, chain.head());
    assert_eq!(chain.head(), SigningKey::link([0; 32], chain.key(0).public_key()));
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    let layout = Raw::honest(
        kit,
        &spend(&account, &signer, previous, vec![coin], vec![pay(10 * KAS - FEE)]),
    );
    (layout.owner_signed(kit, chain.key(0)), layout.entries(), AT_OTS)
}

/// The script of a controller holding `guard`.
fn holding(kit: &Kit<'_>, guard: Word) -> ScriptPublicKey {
    Ots { guard }.script_public_key(kit).unwrap()
}

#[test]
fn the_test_message_is_the_shipped_message() {
    let kit = kit();
    let (chain, account, signer, coin) = funded(&kit);
    let plan = spend(
        &account,
        &signer,
        chain.after(0),
        vec![coin],
        vec![pay(6 * KAS), pay(4 * KAS - FEE)],
    );
    let layout = Raw::honest(&kit, &plan);
    assert_eq!(message(&layout, ALL), plan.message(&kit).unwrap().bytes().unwrap());
    assert_eq!(message(&layout, ALL), layout.message());
}

// ---------------------------------------------------------------------------
// The controller's own state
// ---------------------------------------------------------------------------

#[test]
fn a_zero_guard_cannot_be_installed() {
    // Signed by the owner. A chain's last key commits to a zero predecessor, so "install your
    // predecessor" would install zero.
    let build =
        necessary(cut(SOURCE, "require(previous != zero);"), |kit| terminal_installs(kit, [0; 32]));

    // What that state means: the controller waits for a key whose link to some predecessor hashes
    // to zero. Nobody has one, so nothing signs for the account again. An account that names this
    // controller directly has no second way, so it is frozen with everything it holds. One try, by
    // the key that put it there.
    let kit = build.kit();
    let chain = Chain::new(0x10, 1);
    let (tx, _, _) = terminal_installs(&kit, [0; 32]);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let account = account.successor(&account.state, &tx).unwrap();
    let signer = signer.successor(&Ots { guard: [0; 32] }, &tx).unwrap();
    let coin = kit.deposit(account.id, 0x73, 5 * KAS);
    let fresh = Chain::new(0x40, 2);
    let layout = Raw::honest(
        &kit,
        &spend(&account, &signer, fresh.head(), vec![coin], vec![pay(5 * KAS - FEE)]),
    );
    (layout.owner_signed(&kit, chain.key(0))).assert_rejected(&layout.entries(), AT_OTS);
}

#[test]
fn a_guard_left_in_place_lets_its_key_sign_twice() {
    // Signed by the owner. Only a chain's last key can do this: any other key opens its guard
    // through the predecessor it installs, and a guard is not its own predecessor.
    let build = necessary(cut(SOURCE, "require(previous != guard);"), |kit| {
        terminal_installs(kit, Chain::new(0x10, 1).head())
    });

    // What that state means: the controller comes back waiting for the key that has just signed.
    // The owner's next spend uses it again, and the chain accepts a second signature of a one-time
    // key. Two signatures under one key can expose enough chain values to forge a third.
    let kit = build.kit();
    let chain = Chain::new(0x10, 1);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let first = kit.deposit(account.id, 0x72, 10 * KAS);
    let second = kit.deposit(account.id, 0x73, 5 * KAS);
    let layout = Raw::honest(
        &kit,
        &spend(&account, &signer, chain.head(), vec![first], vec![pay(10 * KAS - FEE)]),
    );
    let tx = layout.owner_signed(&kit, chain.key(0));
    tx.assert_accepted(&layout.entries());

    let account = account.successor(&account.state, &tx).unwrap();
    let again = signer.successor(&signer.state, &tx).unwrap();
    assert_eq!(again.coin.utxo.script_public_key, signer.coin.utxo.script_public_key);
    let layout = Raw::honest(
        &kit,
        &spend(&account, &again, chain.head(), vec![second], vec![pay(5 * KAS - FEE)]),
    );
    let tx = layout.owner_signed(&kit, chain.key(0));
    tx.assert_accepted(&layout.entries());
}

#[test]
fn the_one_time_key_must_open_the_guard() {
    // Nobody's key: a valid signature by a key the guard does not commit to. The stranger pays
    // itself and installs a chain of its own, which makes the controller the stranger's, and with
    // it the account and everything it holds or comes to hold.
    let fallback = "require(blake3(byte[](byte[1](0x02) + zero + pk)) == guard);";
    // The rule is an `if` around this line. With the line gone, a key that fails the first
    // comparison is asked nothing more.
    necessary(cut(SOURCE, fallback).with("require(previous != zero);"), |kit| {
        let (_, account, signer, coin) = funded(kit);
        let stranger = Chain::new(0xc0, 1);
        let theirs = Chain::new(0xd0, 2);
        let plan = spend(
            &account,
            &signer,
            theirs.head(),
            vec![coin],
            vec![TransactionOutput::new(10 * KAS - FEE, ScriptPublicKey::other())],
        );
        let layout = Raw::honest(kit, &plan);
        (layout.owner_signed(kit, stranger.key(0)), layout.entries(), AT_OTS)
    });

    // On the shipped script a key that is not its chain's last cannot leave the chain either: its
    // guard commits to the predecessor it installs.
    let kit = kit();
    let (chain, account, signer, coin) = funded(&kit);
    let fresh = Chain::new(0x40, 2);
    let layout = Raw::honest(
        &kit,
        &spend(&account, &signer, fresh.head(), vec![coin], vec![pay(10 * KAS - FEE)]),
    );
    (layout.owner_signed(&kit, chain.key(0))).assert_rejected(&layout.entries(), AT_OTS);
}

#[test]
fn each_branch_of_the_link_rule_admits_one_kind_of_key() {
    // Not an attack: what each half of the rule is for. The first comparison admits a key whose
    // guard commits to the predecessor it installs. The second admits a chain's last key, whose
    // guard commits to zero, and lets it install the head of a fresh chain. A script with one half
    // only refuses the other kind of key outright.
    let rule = "        if (blake3(byte[](byte[1](0x02) + previous + pk)) != guard) {\n            require(blake3(byte[](byte[1](0x02) + zero + pk)) == guard);\n        }\n";
    let continuing = |kit: &Kit<'_>| {
        let (chain, layout) = payment(kit);
        (sign(kit, &layout, &chain, 0, ALL), layout.entries(), AT_OTS)
    };
    let last = |kit: &Kit<'_>| terminal_installs(kit, Chain::new(0x40, 2).head());

    let chain_only = weakened(&[cut(SOURCE, rule)
        .with("        require(blake3(byte[](byte[1](0x02) + previous + pk)) == guard);\n")]);
    let (tx, entries, _) = continuing(&chain_only.kit());
    tx.assert_accepted(&entries);
    // Its accounts would freeze at the last key of their first chain.
    chain_only.refuses(last);

    let last_only = weakened(&[cut(SOURCE, rule)
        .with("        require(blake3(byte[](byte[1](0x02) + zero + pk)) == guard);\n")]);
    let (tx, entries, _) = last(&last_only.kit());
    tx.assert_accepted(&entries);
    last_only.refuses(continuing);

    // The shipped script takes both.
    for attack in [continuing(&kit()), last(&kit())] {
        attack.0.assert_accepted(&attack.1);
    }
}

#[test]
fn the_controller_keeps_its_reserve() {
    // Signed by the owner: the fee comes out of what the controller holds. A controller is
    // recreated by every spend, so a reserve that may shrink shrinks until the output is too small
    // to recreate. The account has no rule on a value, neither on its own nor on the controller's.
    necessary(
        cut(SOURCE, "require(next.value == self.value);").with("unrestricted(next.value);"),
        |kit| {
            let (chain, account, signer, coin) = funded(kit);
            let mut layout = Raw::honest(
                kit,
                &spend(&account, &signer, chain.after(0), vec![coin], vec![pay(10 * KAS)]),
            );
            layout.outputs[AT_OTS].value = RESERVE - FEE;
            (layout.owner_signed(kit, chain.key(0)), layout.entries(), AT_OTS)
        },
    );
}

#[test]
fn a_controller_acts_for_an_account_in_front_of_it() {
    // Signed by a careless owner. Whatever sits at the input the witness points at is the account a
    // controller signs for, and what it signs names that covenant ID. A coin outside every covenant
    // carries zero. Nobody is robbed: without this rule a key is used up, and the controller moves
    // on, with no account in the transaction and under a message that names none.
    //
    // The rule does not keep a key from being used up with no account in the transaction. The
    // shipped script lets the controller stand at input 0, where the message names the controller's
    // own ID (`the_account_cannot_be_left_out` in `tests/adversarial.rs`). What the rule keeps out
    // is a message that names no covenant at all.
    //
    // The transaction has two inputs: an ordinary coin and the controller. The controller stands at
    // input 1, where an account at input 0 would ask for it, and its witness points at input 0. No
    // account is there to ask, and the coin's script asks for nothing but its own signature.
    necessary(cut(SOURCE, "require(account != zero);"), |kit| {
        let (chain, account, signer, _) = funded(kit);
        let front = Coin::ordinary(0x7c, KAS);
        let mut layout =
            Raw::honest(kit, &spend(&account, &signer, chain.after(0), vec![], vec![]));
        layout.account = Live { id: Hash::default(), coin: front.clone(), state: account.state };
        layout.outputs[AT_ACCOUNT] = TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary());
        let m = layout.sighash();
        let signature = chain.key(0).sign(&layout.message_with(m));
        let inputs = [
            Extra::ordinary(front),
            Extra {
                coin: signer.coin.clone(),
                signature_script: signature_script(
                    kit,
                    &signer.state,
                    &layout.caller_ref(),
                    AT_ACCOUNT,
                    layout.previous,
                    &signature,
                    m,
                    &Ots::helper_signature(&m),
                )
                .unwrap(),
            },
        ];
        let (tx, entries) = raw(&inputs, &layout.outputs);
        assert_eq!((tx.inputs.len(), tx.outputs.len()), (2, 2));
        (tx, entries, AT_OTS)
    });
}

// ---------------------------------------------------------------------------
// The layout
// ---------------------------------------------------------------------------

/// A payment of the coin at the account's address with two one-time-signature sigschemes in it:
/// `front` at input 1 and `behind` at input 2, each with its successor at the output of its own
/// index. Each signs the engine's signing hash of its own input under its own ID with the first key
/// of its chain.
fn two_sign(
    kit: &Kit<'_>,
    account: &Live<Account>,
    coin: Coin,
    front: (&Live<Ots>, &Chain),
    behind: (&Live<Ots>, &Chain),
) -> (Transaction, Vec<UtxoEntry>) {
    let mut layout = Raw::honest(
        kit,
        &spend(account, front.0, front.1.after(0), vec![coin], vec![pay(10 * KAS - FEE)]),
    );
    let (other, chain) = behind;
    layout.extras.insert(0, Extra { coin: other.coin.clone(), signature_script: vec![] });
    layout.outputs.insert(
        FIRST_FREE,
        TransactionOutput::with_covenant(
            other.coin.utxo.amount,
            holding(kit, chain.after(0)),
            Some(CovenantBinding::new(FIRST_FREE as u16, other.id)),
        ),
    );
    // The same account as the controller at input 1 signs for, under the other controller's ID,
    // guard and successor guard, and the signing hash of input 2.
    let m = sighash(&layout.unsigned(), &layout.entries(), FIRST_FREE);
    let theirs = SpendMessage {
        controller_id: other.id.as_bytes(),
        account_id: account.id.as_bytes(),
        guard: other.state.guard,
        previous: chain.after(0),
        sighash: m,
    };
    let signature = chain.key(0).sign(&theirs.bytes().unwrap());
    layout.extras[0].signature_script = signature_script(
        kit,
        &other.state,
        &layout.caller_ref(),
        AT_ACCOUNT,
        chain.after(0),
        &signature,
        m,
        &Ots::helper_signature(&m),
    )
    .unwrap();
    (layout.owner_signed(kit, front.1.key(0)), layout.entries())
}

#[test]
fn a_second_controller_may_sign_along() {
    // Nothing is cut here. No rule says at which input a controller stands, so two
    // one-time-signature sigschemes can stand in one transaction: the one the account names, and a
    // second one, which signs the same transaction under its own ID. Every input of it passes the
    // shipped script.
    //
    // Nobody gains by it. Each signature covers the whole transaction through the signing hash of
    // its own input, so the second controller adds nothing that the first has not signed and takes
    // nothing away. And the account still asks the controller it names, so the second one decides
    // nothing for the account. It uses up a key of its own chain.
    let kit = kit();
    let (chain, account, signer, coin) = funded(&kit);
    let other = Chain::new(0x30, 2);
    let second = open_ots(&kit, 0x75, other.head());
    let (tx, entries) =
        two_sign(&kit, &account, coin.clone(), (&signer, &chain), (&second, &other));
    // The account, the two controllers and the coin.
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (4, 4));
    tx.assert_accepted(&entries);

    // The other half: the second controller in front of the one the account names, which signs at
    // input 2. The account finds its controller there by its covenant ID, with the reference to the
    // account, and every input passes as before.
    let (tx, entries) =
        two_sign(&kit, &account, coin.clone(), (&second, &other), (&signer, &chain));
    assert_eq!(entries.len(), 4);
    tx.assert_accepted(&entries);

    // Without the one the account names, the second controller's signature opens nothing: the
    // account refuses, and nothing else does.
    let layout = Raw::honest(
        &kit,
        &spend(&account, &second, other.after(0), vec![coin], vec![pay(10 * KAS - FEE)]),
    );
    let tx = layout.owner_signed(&kit, other.key(0));
    assert_rejected_only_at(&tx, &layout.entries(), AT_ACCOUNT);
}

// ---------------------------------------------------------------------------
// The helper signature
// ---------------------------------------------------------------------------

#[test]
fn without_the_check_against_the_engine_a_redirected_payee_passes() {
    // Nobody's key: somebody who saw the signed transaction sends the payee's output elsewhere and
    // keeps the owner's witness. Without the check against the engine's signing hash, `m` is
    // whatever the witness says, and the witness still holds the `m` the owner signed.
    necessary(ENGINE_CHECK, |kit| redirected(kit, None));
}

#[test]
fn without_the_check_against_m_a_fresh_helper_signature_with_the_signed_m_passes() {
    // Nobody's key: the same, with a helper signature made afresh over the changed transaction,
    // which anyone can make. The check against the engine's hash passes. Without the check against
    // `m`, the `m` the owner signed is never compared with that hash.
    necessary(STACK_CHECK, |kit| {
        redirected(kit, Some(|signed, new| (signed, Ots::helper_signature(&new))))
    });
}

#[test]
fn a_fresh_helper_signature_with_the_new_hash_passes_both_helper_checks() {
    // Nobody's key: the same, with the new hash as `m`. Both helper checks pass, and the one-time
    // signature, which is over the message with the signed `m`, is what refuses it. A copy without
    // that check takes it.
    necessary(one_time_check(), |kit| {
        redirected(kit, Some(|_, new| (new, Ots::helper_signature(&new))))
    });
}

#[test]
fn the_signing_hash_in_the_message_ties_the_signature_to_the_transaction() {
    // Nobody's key: without `m` in the message the one-time signature says nothing about the
    // transaction. Whoever holds it builds another transaction, puts that one's hash and a helper
    // signature over it in the witness, and pays itself.
    necessary_in(&[NO_SIGHASH], Fields { sighash: false, ..ALL }, |kit, fields| {
        let (chain, layout) = payment(kit);
        let signature = signature(&layout, &chain, 0, fields);
        layout.build(kit, &signature).assert_accepted(&layout.entries());
        let mut theirs = layout.clone();
        theirs.outputs[FIRST_FREE].script_public_key = ScriptPublicKey::other();
        (theirs.build(kit, &signature), theirs.entries(), AT_OTS)
    });
}

// ---------------------------------------------------------------------------
// Rules that another rule covers
// ---------------------------------------------------------------------------

#[test]
fn a_copy_outside_every_covenant_cannot_be_spent_anyway() {
    // Anyone can pay to a controller's script in an output that belongs to no covenant. The script
    // refuses to run on an output without a covenant ID. Without that rule the copy still cannot be
    // spent: the entry returns a successor, the compiler asks for exactly one output that continues
    // the input's covenant, and an input without a covenant ID has none. The owner signs here,
    // under the zero ID the script would read, to give the copy every chance.
    let copy = |kit: &Kit<'_>| {
        let (chain, account, mut signer, coin) = funded(kit);
        signer.coin.utxo.covenant_id = None;
        signer.id = Hash::default();
        let mut layout = Raw::honest(
            kit,
            &spend(&account, &signer, chain.after(0), vec![coin], vec![pay(10 * KAS - FEE)]),
        );
        layout.outputs[AT_OTS].covenant = None;
        (chain, layout)
    };
    let orphaned = |kit: &Kit<'_>| {
        let (chain, layout) = copy(kit);
        (layout.owner_signed(kit, chain.key(0)), layout.entries(), AT_OTS)
    };
    // The same with output 1 starting a covenant that the copy authorizes, which is the nearest
    // thing to a successor it can have. The owner signs the output with the covenant ID it starts.
    // The engine counts only outputs that continue the input's own covenant (kaspa-txscript,
    // `CovenantsContext::from_tx`), so the count is still zero.
    let born = |kit: &Kit<'_>| {
        let (chain, mut layout) = copy(kit);
        // The ID of a new covenant is fixed by the outpoint that starts it and by the outputs it
        // starts, so a draft gives it.
        let mut draft = layout.owner_signed(kit, chain.key(0));
        let group = GenesisCovenantGroup::new(AT_OTS as u16, vec![AT_OTS as u32]);
        TxBuilder::populate_genesis_covenants(&mut draft, std::slice::from_ref(&group)).unwrap();
        layout.outputs[AT_OTS].covenant = draft.outputs[AT_OTS].covenant;
        assert!(layout.outputs[AT_OTS].covenant.is_some());
        let tx = layout.owner_signed(kit, chain.key(0));
        // The binding the owner signed is the one the engine expects: computed again from the
        // signed transaction it is the same.
        let mut again = tx.clone();
        again.outputs[AT_OTS].covenant = None;
        TxBuilder::populate_genesis_covenants(&mut again, &[group]).unwrap();
        assert_eq!(again.outputs[AT_OTS].covenant, tx.outputs[AT_OTS].covenant);
        (tx, layout.entries(), AT_OTS)
    };
    let own = cut(SOURCE, "require(id != zero);");
    let build = weakened(&[own]);
    build.works(ALL);
    build.refuses(orphaned);
    build.refuses(born);

    // In these transactions the account at input 0 refuses as well: it asks for an input that
    // carries the ID it names, and the copy carries none. That is no cover for the rule. A copy
    // need not stand behind that account: whatever carries a covenant ID at the input its witness
    // points at is an account to its script, and then only the copy's own script refuses.
    for attack in [orphaned(&kit()), born(&kit())] {
        attack.0.assert_rejected(&attack.1, AT_OTS);
        attack.0.assert_rejected(&attack.1, AT_ACCOUNT);
    }
}

/// An account and a coin at its address.
type Held = (Live<Account>, Coin);

/// Two accounts that name one controller, each with a 10 KAS coin.
fn shared(kit: &Kit<'_>) -> (Chain, Live<Ots>, [Held; 2]) {
    let chain = Chain::new(0x10, 3);
    let (first, signer) = open_account(kit, 0x71, chain.head());
    let second = kit.open_account(0x81, signer.id);
    let held = [(first, 0x72), (second, 0x82)].map(|(account, tag)| {
        let coin = kit.deposit(account.id, tag, 10 * KAS);
        (account, coin)
    });
    (chain, signer, held)
}

/// A signature for a payment out of the first of two accounts that share a controller, presented
/// with the second account in its place. The second account's coins hold the same amounts.
fn other_account_pays(kit: &Kit<'_>, fields: Fields) -> Attack {
    let (chain, signer, [(first, first_coin), (second, second_coin)]) = shared(kit);
    assert_ne!(first.id, second.id);
    let pays = |account: &Live<Account>, coin: Coin| {
        Raw::honest(
            kit,
            &spend(account, &signer, chain.after(0), vec![coin], vec![pay(10 * KAS - FEE)]),
        )
    };
    let signed = pays(&first, first_coin);
    let signature = signature(&signed, &chain, 0, fields);
    signed.build(kit, &signature).assert_accepted(&signed.entries());
    let moved = pays(&second, second_coin);
    (moved.build(kit, &signature), moved.entries(), AT_OTS)
}

#[test]
fn a_signature_is_for_one_account_twice_over() {
    // A controller does not name an account, so two accounts can name the same one, and it then
    // signs for both. A signature must be for one of them, or whoever carries it chooses which
    // account pays.
    //
    // Two things say which. The message names the account. And the engine's signing hash covers the
    // account's outpoint, its coin's outpoint and the covenant ID of its successor.
    let (tx, entries, index) = other_account_pays(&kit(), ALL);
    tx.assert_rejected(&entries, index);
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
    // Without both, nothing does: the account has no objection either, since both accounts hold the
    // same script and name this controller. Either alone is enough. The field stays because it is
    // the one a signer can read: an account ID in a fixed place, not a property of a hash over the
    // whole transaction.
    necessary_with(
        &[NO_SIGHASH, NO_ACCOUNT],
        ALL,
        Fields { account: false, ..unhashed },
        other_account_pays,
    );
}

/// One chain used for two accounts, which a wallet should never do: two controllers that hold the
/// same guard, each named by an account of its own. The owner signs a payment out of the first
/// account in `fields`. Somebody shows the signature to the same payment with the account and the
/// controller each taken from the first pair (0) or from the second (1), as `from` says.
fn shown_to_a_twin(kit: &Kit<'_>, fields: Fields, from: [usize; 2]) -> Attack {
    let chain = Chain::new(0x10, 3);
    let pairs = [open_account(kit, 0x71, chain.head()), open_account(kit, 0x81, chain.head())];
    assert_eq!(pairs[0].1.state, pairs[1].1.state);
    assert_ne!(pairs[0].1.id, pairs[1].1.id);
    let pays = |[account, signer]: [usize; 2]| {
        let coin = kit.deposit(pairs[account].0.id, 0x72 + 0x10 * account as u8, 10 * KAS);
        Raw::honest(
            kit,
            &spend(
                &pairs[account].0,
                &pairs[signer].1,
                chain.after(0),
                vec![coin],
                vec![pay(10 * KAS - FEE)],
            ),
        )
    };
    let signed = pays([0, 0]);
    let signature = signature(&signed, &chain, 0, fields);
    signed.build(kit, &signature).assert_accepted(&signed.entries());
    let shown = pays(from);
    (shown.build(kit, &signature), shown.entries(), AT_OTS)
}

#[test]
fn a_signature_is_for_one_controller_by_more_than_the_field() {
    // Two controllers hold the same guard. A signature for the first cannot be shown to the second.
    // With the controller ID out of the message that is still so.
    let fields = Fields { signer: false, ..ALL };
    let build = weakened(&[NO_SIGNER]);
    build.works(fields);
    let kit = build.kit();
    // The second controller behind its own account. The message names another account, and the
    // signing hash covers other outpoints and other covenant IDs at outputs 0 and 1.
    build.refuses(|kit| shown_to_a_twin(kit, fields, [1, 1]));
    // The second controller in the place of the first, behind the first account. Two inputs refuse.
    // The account does: it names one controller and asks the input that carries that ID (the rule
    // `ControllerReceivesCallerRef` of kaa-core-account's scripts). The controller does: the
    // signing hash covers the first controller's outpoint and its covenant ID at output 1.
    let (tx, entries, _) = shown_to_a_twin(&kit, fields, [0, 1]);
    tx.assert_rejected(&entries, AT_ACCOUNT);
    tx.assert_rejected(&entries, AT_OTS);
    // So three things say which controller a signature is for: the field, the signing hash, and the
    // account, which is not this script.
    //
    // Without the field and without the hash in the message, the second controller behind the first
    // account is to its own script the transaction that was signed. It passes. The account's rule
    // alone refuses.
    let unnamed = Fields { sighash: false, ..fields };
    let build = weakened(&[NO_SIGNER, NO_SIGHASH]);
    build.works(unnamed);
    let (tx, entries, _) = shown_to_a_twin(&build.kit(), unnamed, [0, 1]);
    for index in [AT_OTS, FIRST_FREE] {
        tx.run(&entries, index).unwrap();
    }
    tx.assert_rejected(&entries, AT_ACCOUNT);
    // With the field back, the controller refuses by itself.
    let build = weakened(&[NO_SIGHASH]);
    build.refuses(|kit| shown_to_a_twin(kit, Fields { signer: true, ..unnamed }, [0, 1]));
    // Without all three, nothing says it. This copy cuts a rule of the account too, the one above,
    // which no other case here does. The payment is the one the owner signed. What moves is the
    // wrong controller: the second gives up a key nobody used for it, and the first still waits for
    // a key that has signed.
    let naming = cut(ACCOUNT, "ControllerReceivesCallerRef");
    necessary_with(&[NO_SIGNER, NO_SIGHASH, naming], ALL, unnamed, |kit, fields| {
        shown_to_a_twin(kit, fields, [0, 1])
    });
}

#[test]
fn the_guard_in_the_message_is_covered_by_the_signing_hash() {
    // One key opens two guards: the one that commits to its predecessor, and the one a chain's last
    // key would have, which commits to zero. The message names the guard, so a signature is for one
    // of them.
    //
    // On a chain the field adds nothing. The signing hash covers the controller's outpoint and the
    // script it spends, and that script holds the guard. The twin below is fabricated: the same
    // outpoint holding the other guard. A copy without the field refuses it. A copy without the
    // field and without the hash in the message takes the signature for it. No chain holds such a
    // twin, so this is no attack. It shows what the field would be for if the hash did not cover
    // the spent script.
    let twin = |kit: &Kit<'_>, fields: Fields| {
        let (chain, account, signer, coin) = funded(kit);
        let signed = Raw::honest(
            kit,
            &spend(&account, &signer, chain.after(0), vec![coin], vec![pay(10 * KAS - FEE)]),
        );
        let signature = signature(&signed, &chain, 0, fields);
        signed.build(kit, &signature).assert_accepted(&signed.entries());
        let other = SigningKey::link([0; 32], chain.key(0).public_key());
        assert_ne!(other, chain.head());
        let mut twin = signed.clone();
        twin.signer.state.guard = other;
        twin.signer.coin.utxo.script_public_key = holding(kit, other);
        assert_eq!(twin.signer.coin.outpoint, signed.signer.coin.outpoint);
        (twin.build(kit, &signature), twin.entries(), AT_OTS)
    };
    let fields = Fields { guard: false, ..ALL };
    let build = weakened(&[NO_GUARD]);
    build.works(fields);
    build.refuses(|kit| twin(kit, fields));
    necessary_in(&[NO_GUARD, NO_SIGHASH], Fields { sighash: false, ..fields }, twin);
}

/// A chain's last key signs a spend that installs the head of the owner's fresh chain. Somebody
/// rewrites the witness and output 1 to install a chain of its own.
fn another_chain_installed(kit: &Kit<'_>, fields: Fields) -> Attack {
    let chain = Chain::new(0x10, 1);
    let (account, signer) = open_account(kit, 0x71, chain.head());
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    let fresh = Chain::new(0x40, 2);
    let signed = Raw::honest(
        kit,
        &spend(&account, &signer, fresh.head(), vec![coin], vec![pay(10 * KAS - FEE)]),
    );
    let signature = signature(&signed, &chain, 0, fields);
    signed.build(kit, &signature).assert_accepted(&signed.entries());

    let theirs = Chain::new(0xd0, 2);
    let mut taken = signed.clone();
    taken.previous = theirs.head();
    taken.outputs[AT_OTS].script_public_key = holding(kit, theirs.head());
    (taken.build(kit, &signature), taken.entries(), AT_OTS)
}

#[test]
fn the_successor_guard_is_covered_by_the_signed_output() {
    // A key that is not its chain's last installs the predecessor its guard commits to, and nothing
    // else. A chain's last key installs whatever `previous` says, so that word must be the
    // signer's.
    //
    // The message names it. With the field out of the message it is still signed: the successor
    // holds it, the successor is output 1, and the signing hash covers the script of every output.
    let fields = Fields { previous: false, ..ALL };
    let build = weakened(&[NO_PREVIOUS]);
    build.works(fields);
    build.refuses(|kit| another_chain_installed(kit, fields));
    // Take the hash out of the message too, and whoever sees the signature installs its own chain.
    // The controller is then theirs, and with it the account and everything it holds.
    necessary_with(
        &[NO_PREVIOUS, NO_SIGHASH],
        ALL,
        Fields { sighash: false, ..fields },
        another_chain_installed,
    );
}

#[test]
fn the_tag_separates_domains_and_nothing_else() {
    // The spend tag is the first byte of what the digest a key signs hashes. Removing it lets
    // nothing through that could be built here. What it does is keep that digest apart from the
    // other hashes of this crate: a guard, the commitment to the chain ends, a chain step. In this
    // script their inputs also differ from the digest's in length.
    let untagged = Fields { tag: false, ..ALL };
    let build = weakened(&[NO_TAG]);
    build.works(untagged);
    for (kit, own, foreign) in [(kit(), ALL, untagged), (build.kit(), untagged, ALL)] {
        let (chain, layout) = payment(&kit);
        // A signature over the digest of the other format is refused.
        sign(&kit, &layout, &chain, 0, foreign).assert_rejected(&layout.entries(), AT_OTS);
        // The tampering every other case tries is refused all the same.
        let mut tx = sign(&kit, &layout, &chain, 0, own);
        tx.assert_accepted(&layout.entries());
        tx.outputs[FIRST_FREE].script_public_key = ScriptPublicKey::other();
        tx.finalize();
        tx.assert_rejected(&layout.entries(), AT_OTS);
    }
}

// ---------------------------------------------------------------------------
// Weakened builds
// ---------------------------------------------------------------------------

const SOURCE: &str = "sigscheme.ag";
/// The account's script, in kaa-core-account. One case takes a rule out of it and says so: the
/// cut's `from` names the rule.
const ACCOUNT: &str = "the account's script";

const ALL: Fields =
    Fields { tag: true, signer: true, account: true, guard: true, previous: true, sighash: true };

/// The cut that takes each field out of the script.
const NO_SIGNER: Cut = cut(SOURCE, "byte[](id + account").with("byte[](account");
const NO_ACCOUNT: Cut = cut(SOURCE, "byte[](id + account + guard").with("byte[](id + guard");
const NO_GUARD: Cut = cut(SOURCE, " + account + guard + previous").with(" + account + previous");
const NO_PREVIOUS: Cut = cut(SOURCE, " + guard + previous + m").with(" + guard + m");
const NO_SIGHASH: Cut = cut(SOURCE, " + m);").with(");");

/// The two helper checks and the check of the one-time signature.
const ENGINE_CHECK: Cut = cut(
    SOURCE,
    "        require(checkSig(sig(byte[65](byte[](helper + byte[1](0x01)))), helper_key));\n",
);
const STACK_CHECK: Cut =
    cut(SOURCE, "        require(checkMsgSig(datasig(helper), m, helper_key));\n");

/// The spend tag, out of the digest a key signs.
const NO_TAG: Cut =
    cut(SOURCE, "byte[](byte[1](0x01) + salt + message)").with("byte[](salt + message)");
