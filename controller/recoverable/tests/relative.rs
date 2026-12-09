//! Before the account gives up its fixed places: what they prevent.
//!
//! The shipped account is spent only as input 0, puts its successor at
//! output 0 and asks for its controller at input 1. The relative design
//! drops all three. The account stands at any input, puts its successor
//! at the output of its own index and asks for its controller anywhere
//! among the inputs (`cov_id(controller).co_spent()`). The
//! one-time-signature controller takes the index of the account it acts
//! for from its witness and puts that input's covenant ID into the signed
//! message. This file compiles copies of the two scripts in that design
//! and runs transactions against them. The recoverable controller, the
//! placeholder and the asset are the shipped scripts.
//!
//! The finding that stops the change: the spend path of the recoverable
//! controller requires that output 0 holds the script that input 0 held.
//! That rule keeps the account naming the recoverable controller only
//! while the account stands at input 0. In the relative design whoever
//! holds the key chain named for spending puts something else at input 0
//! and moves the account to a controller of their choosing. The recovery
//! controller has no say over the account from then on. Taking the
//! index of the account from the witness, as the one-time-signature
//! controller does, does not close it: the key that spends chooses the
//! witness.
//!
//! The other attacks tried here fail: two accounts with two controllers
//! pay in one transaction, each controller's signature is needed, neither
//! releases the other account, a witness index that points at another
//! input fails the signature, and a signature does not serve another
//! layout.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant
//! rules on. It is not acceptance by a node. Every key is a public test
//! value.

mod common;
mod keys;

use std::sync::OnceLock;

use argent_runtime::{ArtifactValue, state};
use common::*;
use kaa_account::{Account, AccountState, Framework, Word, framework::entry_witness};
use kaa_controller_ots::{
    self as ots, OtsController, OtsKit, OtsState, Signature, SpendMessage,
    message::{helper_signature, signing_hash},
    verify_ots_controller_genesis,
};
use kaa_controller_recoverable::{Recoverable, RecoverableKit, Scripts};
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};
use keys::{Chain, Keys};

// ---------------------------------------------------------------------------
// The copies
// ---------------------------------------------------------------------------

/// The account in the relative design. `id != zero` and the value rule
/// stay.
const ACCOUNT_EDITS: [(&str, &str); 4] = [
    ("        require(this.activeInputIndex == 0);\n", ""),
    ("require(OpAuthOutputIdx(0, 0) == 0);", "require(OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex);"),
    ("require(OpInputCovenantId(1) == controller);", "require(cov_id(controller).co_spent());"),
    ("        require(next_controller != zero);\n", ""),
];

/// The one-time-signature controller in the relative design: the witness
/// says at which input the account stands. `account != zero` stays.
const OTS_EDITS: [(&str, &str); 2] = [
    ("entry authorize(byte[32] previous,", "entry authorize(int account_input, byte[32] previous,"),
    ("byte[32] account = OpInputCovenantId(0);", "byte[32] account = OpInputCovenantId(account_input);"),
];

/// The recoverable controller with the index of its account in the
/// witness of its spend path, and the rule about input 0 moved there.
/// Only for the test that asks whether this closes the finding.
const RECOVERABLE_EDITS: [(&str, &str); 2] = [
    ("entry spend() emits next: Recoverable {", "entry spend(int account_input) emits next: Recoverable {"),
    (
        "require(tx.outputs[0].scriptPubKey == tx.inputs[0].scriptPubKey);",
        "require(tx.outputs[account_input].scriptPubKey == tx.inputs[account_input].scriptPubKey);",
    ),
];

fn edited(source: String, edits: &[(&str, &str)]) -> String {
    edits.iter().fold(source, |source, (from, to)| {
        assert_eq!(source.matches(from).count(), 1, "`{from}` must occur exactly once");
        source.replace(from, to)
    })
}

struct Copies {
    framework: Framework,
    ots: ots::Scripts,
    recoverable: Scripts,
}

fn copies() -> &'static Copies {
    static BUILT: OnceLock<Copies> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let framework = Framework::compile_edited(&directory.path().join("framework"), |name, source| {
            Ok(if name == "account.ag" { edited(source, &ACCOUNT_EDITS) } else { source })
        })
        .unwrap();
        let ots_scripts =
            ots::Scripts::compile_edited(&directory.path().join("ots"), |_, source| Ok(edited(source, &OTS_EDITS))).unwrap();
        let recoverable = Scripts::compile_edited(&directory.path().join("recoverable"), |name, source| {
            Ok(if name == "recoverable.ag" { edited(source, &RECOVERABLE_EDITS) } else { source })
        })
        .unwrap();
        // The copies hold the rules of the relative design, as the
        // compiler writes them.
        let sil = |path: &str| std::fs::read_to_string(directory.path().join(path)).unwrap();
        let account = sil("framework/build/account/sil/Account.sil");
        for line in [
            "require(OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex);",
            "require(OpCovInputCount(controller) > 0);",
            "require(id != zero);",
            "require(tx.outputs[gen__next_output_idx].value == tx.inputs[this.activeInputIndex].value);",
        ] {
            assert!(account.contains(line), "{line} in {account}");
        }
        for gone in ["this.activeInputIndex == 0", "OpAuthOutputIdx(0, 0)", "OpInputCovenantId(1)", "next_controller != zero"] {
            assert!(!account.contains(gone), "{gone} in {account}");
        }
        let ots = sil("ots/build/ots_controller/sil/OtsController.sil");
        assert!(ots.contains("byte[32] account = OpInputCovenantId(account_input);"), "{ots}");
        assert!(ots.contains("require(account != zero);"), "{ots}");
        Copies { framework, ots: ots_scripts, recoverable }
    })
}

/// One kit of each library over the copies of the account and of the
/// one-time-signature controller, with the recoverable controller of
/// `recoverable`.
struct Kits {
    rec: RecoverableKit<'static>,
    ots: OtsKit<'static>,
    /// Whether the recoverable controller is the copy with an index in
    /// the witness of its spend path.
    indexed: bool,
}

fn relative_kits() -> Kits {
    kits_with(scripts(), false)
}

fn kits_with(recoverable: &'static Scripts, indexed: bool) -> Kits {
    let copies = copies();
    Kits {
        rec: recoverable.kit(&copies.framework, &[copies.ots.app(), open_type()]).unwrap(),
        ots: copies.ots.kit(&copies.framework, &recoverable.apps()).unwrap(),
        indexed,
    }
}

impl Kits {
    /// The recoverable controller on its spend path. The copy with an
    /// index is told that the account stands at `account`.
    fn spending(&self, controller: &Recoverable, account: usize) -> Extra {
        if !self.indexed {
            return Extra::spending(&self.rec, controller);
        }
        let args = [ArtifactValue::Int(account as i64)];
        let unlock =
            entry_witness(&copies().recoverable.recoverable, "Recoverable", controller.state.artifact(), "spend", &args).unwrap();
        Extra { coin: controller.coin.clone(), unlock }
    }
}

// ---------------------------------------------------------------------------
// A key chain behind the copy of the one-time-signature controller
// ---------------------------------------------------------------------------

/// A chain of one-time keys and the controller copy that holds its next
/// guard.
struct Signer {
    chain: Chain,
    controller: OtsController,
    used: usize,
}

impl Signer {
    fn open(kits: &Kits, tag: u8) -> Self {
        let chain = Chain::new(tag, 3);
        let state = OtsState { guard: chain.head() };
        let tx = kits.ots.ots_controller_genesis(&funding(tag, 1, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
        Self { controller: verify_ots_controller_genesis(&tx, &kits.ots, &state).unwrap(), chain, used: 0 }
    }

    fn id(&self) -> Hash {
        self.controller.id
    }

    fn previous(&self) -> Word {
        self.chain.after(self.used)
    }

    /// As an input. The witness is written once the transaction is built.
    fn input(&self) -> Extra {
        Extra { coin: self.controller.coin.clone(), unlock: vec![] }
    }

    /// The successor, one key on, admitted by input `index`.
    fn output(&self, kits: &Kits, index: usize) -> TransactionOutput {
        let script = kits.ots.ots_controller_script(&OtsState { guard: self.previous() }).unwrap();
        back(&self.controller.coin, script, self.id(), index)
    }

    /// The next key's signature over the message for `account`, with the
    /// signing hash `m`.
    fn signature(&self, account: Hash, m: Word) -> Signature {
        let message = SpendMessage {
            controller_id: self.id().as_bytes(),
            account_id: account.as_bytes(),
            guard: self.controller.state.guard,
            previous: self.previous(),
            sighash: m,
        };
        self.chain.key(self.used).sign_v2(&message.bytes().unwrap())
    }

    /// The witness of the copy: the index of the account's input,
    /// `signature`, `m` and the helper signature over `m`.
    fn witness(&self, account: usize, signature: &Signature, m: Word) -> Vec<u8> {
        let args = [
            ArtifactValue::Int(account as i64),
            ArtifactValue::Bytes(self.previous().to_vec()),
            ArtifactValue::Bytes(signature.salt.to_vec()),
            ArtifactValue::Bytes(signature.proof.clone()),
            ArtifactValue::Bytes(m.to_vec()),
            ArtifactValue::Bytes(helper_signature(&m).to_vec()),
        ];
        entry_witness(&copies().ots.ots, "OtsController", state! { guard: self.controller.state.guard }, "authorize", &args).unwrap()
    }

    /// Sign exactly `tx` with the next key, for the account at input
    /// `account`, and write the witness of this controller at input
    /// `index`. Returns the signature and the `m` it covers.
    fn sign(&self, tx: &mut Transaction, entries: &[UtxoEntry], index: usize, account: usize) -> (Signature, Word) {
        let m = signing_hash(tx, entries, index).unwrap();
        let signature = self.signature(entries[account].covenant_id.unwrap(), m);
        tx.inputs[index].signature_script = self.witness(account, &signature, m);
        tx.finalize();
        (signature, m)
    }

    /// This chain one key on, after `tx` confirmed with its successor at
    /// output `index`.
    fn after(self, tx: &Transaction, index: usize) -> Self {
        let controller = self.controller.successor(&OtsState { guard: self.previous() }, tx, index).unwrap();
        Self { controller, used: self.used + 1, ..self }
    }
}

/// The account coming back holding `state`, admitted by input `index`.
fn account_back(kits: &Kits, account: &Account, state: &AccountState, index: usize) -> TransactionOutput {
    back(&account.coin, kits.rec.account_script(state).unwrap(), account.id, index)
}

/// The account as it is.
fn account_kept(kits: &Kits, account: &Account, index: usize) -> (Extra, TransactionOutput) {
    (Extra::account(&kits.rec, account, account.state.controller), account_back(kits, account, &account.state, index))
}

/// The account coming back naming `next`.
fn account_moved(kits: &Kits, account: &Account, next: Hash, index: usize) -> (Extra, TransactionOutput) {
    (Extra::account(&kits.rec, account, next.as_bytes()), account_back(kits, account, &AccountState::naming(next), index))
}

/// The account after `tx` confirmed with its successor at output `index`.
fn account_after(account: &Account, next: Hash, tx: &Transaction, index: usize) -> Account {
    Account { id: account.id, coin: kaa_account::Coin::from_output(tx, index as u32).unwrap(), state: AccountState::naming(next) }
}

// ---------------------------------------------------------------------------
// What the fixed places prevent: the spend path of a recoverable controller
// ---------------------------------------------------------------------------

/// An account behind a recoverable controller that names one key chain
/// for spending and another for recovery, all in the relative design. The
/// account holds one asset of 10 KAS.
struct Behind {
    kits: Kits,
    spending: Signer,
    rescue: Signer,
    controller: Recoverable,
    account: Account,
    asset: kaa_account::Coin,
}

fn behind(kits: Kits, tag: u8) -> Behind {
    let spending = Signer::open(&kits, tag);
    let rescue = Signer::open(&kits, tag + 0x08);
    let controller = open_recoverable(&kits.rec, tag, spending.id(), rescue.id());
    let account = open_account_naming(&kits.rec, tag, controller.id);
    let asset = deposit(&kits.rec, account.id, tag, 10 * KAS);
    Behind { kits, spending, rescue, controller, account, asset }
}

impl Behind {
    fn controller_kept(&self, index: usize, account: usize) -> (Extra, TransactionOutput) {
        let kit = &self.kits.rec;
        (self.kits.spending(&self.controller, account), recoverable_output(kit, &self.controller, &self.controller.state, index))
    }

    fn asset_paid(&self) -> (Extra, TransactionOutput) {
        (Extra::asset(&self.kits.rec, self.account.id, self.asset.clone()), pay(10 * KAS - FEE))
    }

    /// The transaction of `pairs`, signed by the key chain named for
    /// spending at input `signer` for the account at input `account`.
    fn signed(&self, pairs: Vec<(Extra, TransactionOutput)>, signer: usize, account: usize) -> (Transaction, Vec<UtxoEntry>) {
        let (mut tx, entries) = Layout::paired(pairs).build();
        self.spending.sign(&mut tx, &entries, signer, account);
        (tx, entries)
    }
}

#[test]
fn in_the_relative_design_the_key_chain_that_spends_moves_an_account_away_from_its_recovery_controller() {
    let scene = behind(relative_kits(), 0x10);
    let kits = &scene.kits;
    let theirs = Signer::open(kits, 0x20);

    // The honest payment as the library lays it out: the account at input
    // 0, the recoverable controller at 1, the key chain at 2.
    let (tx, entries) = scene.signed(
        vec![
            account_kept(kits, &scene.account, 0),
            scene.controller_kept(1, 0),
            (scene.spending.input(), scene.spending.output(kits, 2)),
            scene.asset_paid(),
        ],
        2,
        0,
    );
    assert_accepted(&tx, &entries);

    // The same payment with a coin of whoever pays the fee at input 0.
    // The account stands at input 1 and passes.
    let (coin, change) = payer();
    let (tx, entries) = scene.signed(
        vec![
            (coin, change),
            account_kept(kits, &scene.account, 1),
            scene.controller_kept(2, 1),
            (scene.spending.input(), scene.spending.output(kits, 3)),
            scene.asset_paid(),
        ],
        3,
        1,
    );
    assert_accepted(&tx, &entries);

    // With the account at input 0, the key chain that spends signs a
    // payment in which the account comes back naming another controller.
    // The recoverable controller refuses, as it does today.
    let (tx, entries) = scene.signed(
        vec![
            account_moved(kits, &scene.account, theirs.id(), 0),
            scene.controller_kept(1, 0),
            (scene.spending.input(), scene.spending.output(kits, 2)),
            scene.asset_paid(),
        ],
        2,
        0,
    );
    assert_refused_by(&tx, &entries, &[1]);

    // The attack. The same key signs the same move with the recoverable
    // controller at input 0 and the account at input 1. The rule of the
    // spend path compares the recoverable controller's own successor with
    // itself. Every input passes, and the account names `theirs`.
    let moved = vec![
        scene.controller_kept(0, 1),
        account_moved(kits, &scene.account, theirs.id(), 1),
        (scene.spending.input(), scene.spending.output(kits, 2)),
        scene.asset_paid(),
    ];
    let (tx, entries) = scene.signed(moved, 2, 1);
    assert_accepted(&tx, &entries);
    let account = account_after(&scene.account, theirs.id(), &tx, 1);
    let named = kits.rec.account_script(&AccountState::naming(theirs.id())).unwrap();
    assert_eq!(kaa_account::continued(&tx, 1, scene.account.id, "account").unwrap().utxo.script_public_key, named);
    // The recoverable controller in it is the shipped script, byte for
    // byte, and it comes back as it was.
    let shipped = keys::kits().rec.recoverable_script(&scene.controller.state).unwrap();
    assert_eq!(scene.controller.coin.utxo.script_public_key, shipped);
    assert_eq!(tx.outputs[0].script_public_key, shipped);

    // Anything else at input 0 that comes back with its script does as
    // well: here an ordinary coin and its change.
    let (coin, change) = payer();
    let (other, entries) = scene.signed(
        vec![
            (coin, change),
            account_moved(kits, &scene.account, theirs.id(), 1),
            scene.controller_kept(2, 1),
            (scene.spending.input(), scene.spending.output(kits, 3)),
            scene.asset_paid(),
        ],
        3,
        1,
    );
    assert_accepted(&other, &entries);

    // From then on `theirs` alone spends the account and what is paid to
    // it later. No recoverable controller is in that transaction.
    let later = deposit(&kits.rec, account.id, 0x11, 3 * KAS);
    let (mut tx, entries) = Layout::paired(vec![
        account_kept(kits, &account, 0),
        (theirs.input(), theirs.output(kits, 1)),
        (Extra::asset(&kits.rec, account.id, later), pay(3 * KAS - FEE)),
    ])
    .build();
    theirs.sign(&mut tx, &entries, 1, 0);
    assert_accepted(&tx, &entries);

    // The key chain named for recovery has no say over it any more. It
    // signs a repair that would move the account back: the recoverable
    // controller on its recovery path passes beside it, and the account,
    // which no longer names that controller, refuses.
    let back_home = Signer::open(kits, 0x21);
    let next = kaa_controller_recoverable::RecoverableState { spend: back_home.id(), ..scene.controller.state };
    let (mut tx, entries) = Layout::paired(vec![
        account_moved(kits, &account, scene.controller.id, 0),
        (Extra::recovering(&kits.rec, &scene.controller, &next), recoverable_output(&kits.rec, &scene.controller, &next, 1)),
        (scene.rescue.input(), scene.rescue.output(kits, 2)),
    ])
    .build();
    scene.rescue.sign(&mut tx, &entries, 2, 0);
    assert_refused_by(&tx, &entries, &[0]);
}

#[test]
fn the_shipped_account_refuses_the_same_move_because_it_is_not_at_input_0() {
    // The attack's layout against the shipped scripts: the recoverable
    // controller at input 0, the account at input 1 and the key chain
    // that spends at input 2, which signs exactly this transaction. Only
    // the account refuses. The shipped one-time-signature controller
    // takes input 0 as the account, which here is the recoverable
    // controller, and its signature passes.
    let kits = keys::kits();
    let spending = Keys::open(&kits, 0x30);
    let rescue = Keys::open(&kits, 0x38);
    let theirs = Keys::open(&kits, 0x40);
    let controller = keys::recoverable(&kits, 0x30, spending.id(), rescue.id());
    let account = open_account_naming(&kits.rec, 0x30, controller.id);
    let asset = deposit(&kits.rec, account.id, 0x30, 10 * KAS);
    let (signer, successor) = spending.by_hand(&kits, 2);
    let (mut tx, entries) = Layout::paired(vec![
        (Extra::spending(&kits.rec, &controller), recoverable_output(&kits.rec, &controller, &controller.state, 0)),
        (
            Extra::account(&kits.rec, &account, theirs.id().as_bytes()),
            back(&account.coin, kits.rec.account_script(&AccountState::naming(theirs.id())).unwrap(), account.id, 1),
        ),
        (signer, successor),
        (Extra::asset(&kits.rec, account.id, asset), pay(10 * KAS - FEE)),
    ])
    .build();
    spending.sign_exactly(&kits, &mut tx, &entries, 2);
    assert_refused_by(&tx, &entries, &[1]);
}

#[test]
fn an_index_of_the_account_in_the_witness_of_the_spend_path_does_not_close_it() {
    // A copy of the recoverable controller whose spend path takes the
    // index of its account from the witness and requires that output to
    // hold the script that input held. The witness is written by whoever
    // builds the transaction, here the holder of the key chain that
    // spends. They point it at an input that comes back as it was.
    let scene = behind(kits_with(&copies().recoverable, true), 0x50);
    let kits = &scene.kits;
    let theirs = Signer::open(kits, 0x60);

    // Pointed at the account, the copy refuses the move, as the shipped
    // script does at input 0.
    let (tx, entries) = scene.signed(
        vec![
            scene.controller_kept(0, 1),
            account_moved(kits, &scene.account, theirs.id(), 1),
            (scene.spending.input(), scene.spending.output(kits, 2)),
            scene.asset_paid(),
        ],
        2,
        1,
    );
    assert_refused_by(&tx, &entries, &[0]);

    // Pointed at the recoverable controller itself, or at the coin that
    // pays the fee, it passes, and the account names `theirs`.
    let (tx, entries) = scene.signed(
        vec![
            scene.controller_kept(0, 0),
            account_moved(kits, &scene.account, theirs.id(), 1),
            (scene.spending.input(), scene.spending.output(kits, 2)),
            scene.asset_paid(),
        ],
        2,
        1,
    );
    assert_accepted(&tx, &entries);
    let (coin, change) = payer();
    let (tx, entries) = scene.signed(
        vec![
            account_moved(kits, &scene.account, theirs.id(), 0),
            scene.controller_kept(1, 2),
            (coin, change),
            (scene.spending.input(), scene.spending.output(kits, 3)),
            scene.asset_paid(),
        ],
        3,
        0,
    );
    assert_accepted(&tx, &entries);
}

// ---------------------------------------------------------------------------
// Attacks that fail: two accounts in one transaction
// ---------------------------------------------------------------------------

/// Two accounts, each naming a key chain of its own, each with one asset
/// of 10 KAS.
struct Two {
    kits: Kits,
    first: Account,
    first_keys: Signer,
    first_asset: kaa_account::Coin,
    second: Account,
    second_keys: Signer,
    second_asset: kaa_account::Coin,
}

fn two(tag: u8) -> Two {
    let kits = relative_kits();
    let first_keys = Signer::open(&kits, tag);
    let second_keys = Signer::open(&kits, tag + 0x08);
    let first = open_account_naming(&kits.rec, tag, first_keys.id());
    let second = open_account_naming(&kits.rec, tag + 0x08, second_keys.id());
    let first_asset = deposit(&kits.rec, first.id, tag, 10 * KAS);
    let second_asset = deposit(&kits.rec, second.id, tag + 0x08, 10 * KAS);
    Two { kits, first, first_keys, first_asset, second, second_keys, second_asset }
}

/// Where `Two::both` puts each input. Each successor stands at the output
/// of the same index, and the two assets are paid out.
const FIRST: usize = 0;
const FIRST_KEYS: usize = 1;
const SECOND: usize = 2;
const SECOND_KEYS: usize = 3;
const FIRST_ASSET: usize = 4;
const SECOND_ASSET: usize = 5;

impl Two {
    fn both(&self) -> Layout {
        let kits = &self.kits;
        Layout::paired(vec![
            account_kept(kits, &self.first, FIRST),
            (self.first_keys.input(), self.first_keys.output(kits, FIRST_KEYS)),
            account_kept(kits, &self.second, SECOND),
            (self.second_keys.input(), self.second_keys.output(kits, SECOND_KEYS)),
            (Extra::asset(&kits.rec, self.first.id, self.first_asset.clone()), pay(10 * KAS - FEE)),
            (Extra::asset(&kits.rec, self.second.id, self.second_asset.clone()), pay(10 * KAS - FEE)),
        ])
    }
}

#[test]
fn two_accounts_pay_in_one_transaction_and_each_controller_signs_for_its_own() {
    let scene = two(0x70);
    let (mut tx, entries) = scene.both().build();
    let (first_signature, first_m) = scene.first_keys.sign(&mut tx, &entries, FIRST_KEYS, FIRST);
    scene.second_keys.sign(&mut tx, &entries, SECOND_KEYS, SECOND);
    assert_accepted(&tx, &entries);

    // Each signature is needed. A signature of the first chain's next key
    // over another message stands in the first controller's witness: the
    // first controller refuses, and every other input passes, the first
    // account and its asset included. They only ask that the controller
    // is an input.
    let (mut wrong, entries) = scene.both().build();
    let m = signing_hash(&wrong, &entries, FIRST_KEYS).unwrap();
    let other = scene.first_keys.signature(scene.second.id, m);
    wrong.inputs[FIRST_KEYS].signature_script = scene.first_keys.witness(FIRST, &other, m);
    scene.second_keys.sign(&mut wrong, &entries, SECOND_KEYS, SECOND);
    assert_refused_by(&wrong, &entries, &[FIRST_KEYS]);

    // The same for the second.
    let (mut wrong, entries) = scene.both().build();
    scene.first_keys.sign(&mut wrong, &entries, FIRST_KEYS, FIRST);
    let m = signing_hash(&wrong, &entries, SECOND_KEYS).unwrap();
    let other = scene.second_keys.signature(scene.first.id, m);
    wrong.inputs[SECOND_KEYS].signature_script = scene.second_keys.witness(SECOND, &other, m);
    assert_refused_by(&wrong, &entries, &[SECOND_KEYS]);

    // A witness index that points at another input: the second account,
    // the second controller, the first controller itself, either asset,
    // and an input that does not exist. The signature is the first key's
    // over the message for the first account. The first controller
    // refuses each: the message names another covenant ID, or zero.
    for pointed in [SECOND, SECOND_KEYS, FIRST_KEYS, FIRST_ASSET, SECOND_ASSET, 6] {
        let mut pointing = tx.clone();
        pointing.inputs[FIRST_KEYS].signature_script = scene.first_keys.witness(pointed, &first_signature, first_m);
        pointing.finalize();
        assert_refused_by(&pointing, &entries, &[FIRST_KEYS]);
    }

    // Another layout: the second account and its controller first. The
    // first key's signature for the layout above, with this
    // transaction's own signing hash beside it, or with the one it
    // signed, which is not this transaction's.
    let kits = &scene.kits;
    let swapped = Layout::paired(vec![
        account_kept(kits, &scene.second, 0),
        (scene.second_keys.input(), scene.second_keys.output(kits, 1)),
        account_kept(kits, &scene.first, 2),
        (scene.first_keys.input(), scene.first_keys.output(kits, 3)),
        (Extra::asset(&kits.rec, scene.second.id, scene.second_asset.clone()), pay(10 * KAS - FEE)),
        (Extra::asset(&kits.rec, scene.first.id, scene.first_asset.clone()), pay(10 * KAS - FEE)),
    ]);
    let (mut replayed, entries) = swapped.build();
    scene.second_keys.sign(&mut replayed, &entries, 1, 0);
    let own = signing_hash(&replayed, &entries, 3).unwrap();
    assert_ne!(own, first_m);
    for m in [own, first_m] {
        replayed.inputs[3].signature_script = scene.first_keys.witness(2, &first_signature, m);
        replayed.finalize();
        assert_refused_by(&replayed, &entries, &[3]);
    }

    // The first account alone, its controller and its asset: the same
    // signature does not serve it either.
    let (mut alone, entries) = Layout::paired(vec![
        account_kept(kits, &scene.first, 0),
        (scene.first_keys.input(), scene.first_keys.output(kits, 1)),
        (Extra::asset(&kits.rec, scene.first.id, scene.first_asset.clone()), pay(10 * KAS - FEE)),
    ])
    .build();
    alone.inputs[1].signature_script = scene.first_keys.witness(0, &first_signature, first_m);
    alone.finalize();
    assert_refused_by(&alone, &entries, &[1]);
}

#[test]
fn a_controller_does_not_release_another_account_or_its_assets() {
    let scene = two(0x78);
    let kits = &scene.kits;

    // The first account's asset beside the second account, its controller
    // and its asset. The second key signs all of it. The first asset
    // refuses: its account is not an input.
    let (mut tx, entries) = Layout::paired(vec![
        account_kept(kits, &scene.second, 0),
        (scene.second_keys.input(), scene.second_keys.output(kits, 1)),
        (Extra::asset(&kits.rec, scene.second.id, scene.second_asset.clone()), pay(10 * KAS - FEE)),
        (Extra::asset(&kits.rec, scene.first.id, scene.first_asset.clone()), pay(10 * KAS - FEE)),
    ])
    .build();
    scene.second_keys.sign(&mut tx, &entries, 1, 0);
    assert_refused_by(&tx, &entries, &[3]);

    // The first account too, without its controller. The second key signs
    // for the first account: its witness points at it and its message
    // names it. The second controller passes, and the first account
    // refuses, because the controller it names is not an input. Its
    // asset passes, because its account is an input.
    for next in [scene.first.state.controller, scene.second_keys.id().as_bytes()] {
        let next = Hash::from_bytes(next);
        let (mut tx, entries) = Layout::paired(vec![
            account_kept(kits, &scene.second, 0),
            (scene.second_keys.input(), scene.second_keys.output(kits, 1)),
            account_moved(kits, &scene.first, next, 2),
            (Extra::asset(&kits.rec, scene.second.id, scene.second_asset.clone()), pay(10 * KAS - FEE)),
            (Extra::asset(&kits.rec, scene.first.id, scene.first_asset.clone()), pay(10 * KAS - FEE)),
        ])
        .build();
        scene.second_keys.sign(&mut tx, &entries, 1, 2);
        assert_refused_by(&tx, &entries, &[2]);
    }
}

// ---------------------------------------------------------------------------
// What changes by design
// ---------------------------------------------------------------------------

#[test]
fn one_signature_moves_two_accounts_that_name_the_same_controller() {
    let kits = relative_kits();
    let keys = Signer::open(&kits, 0x90);
    let first = open_account_naming(&kits.rec, 0x90, keys.id());
    let second = open_account_naming(&kits.rec, 0x91, keys.id());
    let first_asset = deposit(&kits.rec, first.id, 0x90, 10 * KAS);
    let second_asset = deposit(&kits.rec, second.id, 0x91, 10 * KAS);
    let layout = Layout::paired(vec![
        account_kept(&kits, &first, 0),
        account_kept(&kits, &second, 1),
        (keys.input(), keys.output(&kits, 2)),
        (Extra::asset(&kits.rec, first.id, first_asset), pay(10 * KAS - FEE)),
        (Extra::asset(&kits.rec, second.id, second_asset), pay(10 * KAS - FEE)),
    ]);

    // The message names the first account, and the one signature moves
    // both.
    let (mut tx, entries) = layout.build();
    let (signature, m) = keys.sign(&mut tx, &entries, 2, 0);
    assert_accepted(&tx, &entries);

    // It covers both: the second account's payment changed after
    // signing, or the second account moved to another controller, and
    // the controller refuses.
    let mut paid_elsewhere = tx.clone();
    paid_elsewhere.outputs[4].script_public_key = kits.rec.asset_script(second.id).unwrap();
    paid_elsewhere.finalize();
    assert_refused_by(&paid_elsewhere, &entries, &[2]);
    let mut moved = layout.clone();
    (moved.inputs[1], moved.outputs[1]) = account_moved(&kits, &second, first.id, 1);
    let (mut moved, entries) = moved.build();
    moved.inputs[2].signature_script = keys.witness(0, &signature, m);
    moved.finalize();
    assert_refused_by(&moved, &entries, &[2]);
}

#[test]
fn an_account_that_names_its_own_id_is_open_to_anybody_in_the_relative_design() {
    let kits = relative_kits();
    let keys = Signer::open(&kits, 0xa0);
    let account = open_account_naming(&kits.rec, 0xa0, keys.id());
    let asset = deposit(&kits.rec, account.id, 0xa0, 10 * KAS);

    // Its controller signs it over to its own ID.
    let (mut tx, entries) =
        Layout::paired(vec![account_moved(&kits, &account, account.id, 0), (keys.input(), keys.output(&kits, 1))]).build();
    keys.sign(&mut tx, &entries, 1, 0);
    assert_accepted(&tx, &entries);
    let own = account_after(&account, account.id, &tx, 0);

    // Then anybody spends it and its asset, with nothing else in the
    // transaction: the account is an input of its own covenant.
    let (tx, entries) = Layout::paired(vec![
        account_moved(&kits, &own, keys.id(), 0),
        (Extra::asset(&kits.rec, account.id, asset), pay(10 * KAS - FEE)),
    ])
    .build();
    assert_accepted(&tx, &entries);
}

#[test]
fn an_account_that_comes_to_name_zero_is_frozen_in_the_relative_design() {
    let kits = relative_kits();
    let keys = Signer::open(&kits, 0xb0);
    let account = open_account_naming(&kits.rec, 0xb0, keys.id());
    let asset = deposit(&kits.rec, account.id, 0xb0, 10 * KAS);
    let zero = Hash::default();

    // Its controller signs it over to zero, and the script lets it.
    let (mut tx, entries) =
        Layout::paired(vec![account_moved(&kits, &account, zero, 0), (keys.input(), keys.output(&kits, 1))]).build();
    keys.sign(&mut tx, &entries, 1, 0);
    assert_accepted(&tx, &entries);
    let zeroed = account_after(&account, zero, &tx, 0);
    let keys = keys.after(&tx, 1);

    // No input counts as an input of covenant zero: not an ordinary coin
    // and not the controller it named before, which signs.
    let (coin, change) = payer();
    let (tx, entries) = Layout::paired(vec![
        account_moved(&kits, &zeroed, keys.id(), 0),
        (coin, change),
        (Extra::asset(&kits.rec, account.id, asset.clone()), pay(10 * KAS - FEE)),
    ])
    .build();
    assert_refused_by(&tx, &entries, &[0]);
    let (mut tx, entries) = Layout::paired(vec![
        account_moved(&kits, &zeroed, keys.id(), 0),
        (keys.input(), keys.output(&kits, 1)),
        (Extra::asset(&kits.rec, account.id, asset), pay(10 * KAS - FEE)),
    ])
    .build();
    keys.sign(&mut tx, &entries, 1, 0);
    assert_refused_by(&tx, &entries, &[0]);
}

// ---------------------------------------------------------------------------
// Sizes
// ---------------------------------------------------------------------------

#[test]
fn what_the_relative_copies_cost() {
    // Printed with `--nocapture`. The same payment both ways, built by
    // hand: the account, the key chain it names and one asset, paid to a
    // payee with change to the account's address.
    use kaspa_consensus_core::mass::transaction_estimated_serialized_size;
    let copies = copies();
    println!("account script: shipped {:?}, relative {:?}", framework().script_bytes(), copies.framework.script_bytes());
    println!(
        "one-time-signature controller script: shipped {}, relative {}",
        keys::ots_scripts().script_bytes().unwrap(),
        copies.ots.script_bytes().unwrap()
    );

    let shipped = keys::kits();
    let keys = Keys::open(&shipped, 0xc0);
    let account = open_account_naming(&shipped.rec, 0xc0, keys.id());
    let asset = deposit(&shipped.rec, account.id, 0xc0, 10 * KAS);
    let plan = keys.plan(
        &account,
        vec![],
        vec![asset],
        vec![keys::paid_out(4 * KAS), keys::to_the_account(&shipped, &account, 6 * KAS - FEE)],
    );
    let (tx, entries) = keys.signed_unrun(&shipped, &plan);
    assert_accepted(&tx, &entries);
    let (assembled, _) = keys.signed(&shipped, &plan);
    let before = transaction_estimated_serialized_size(&tx);
    println!(
        "shipped, built by hand: {before} bytes; assembled by the library: {}",
        transaction_estimated_serialized_size(&assembled)
    );

    let kits = relative_kits();
    let signer = Signer::open(&kits, 0xc0);
    let account = open_account_naming(&kits.rec, 0xc0, signer.id());
    let asset = deposit(&kits.rec, account.id, 0xc0, 10 * KAS);
    let (account_in, account_out) = account_kept(&kits, &account, 0);
    let layout = Layout {
        inputs: vec![account_in, signer.input(), Extra::asset(&kits.rec, account.id, asset)],
        outputs: vec![
            account_out,
            signer.output(&kits, 1),
            pay(4 * KAS),
            TransactionOutput::new(6 * KAS - FEE, kits.rec.asset_script(account.id).unwrap()),
        ],
    };
    let (mut tx, entries) = layout.build();
    signer.sign(&mut tx, &entries, 1, 0);
    assert_accepted(&tx, &entries);
    let after = transaction_estimated_serialized_size(&tx);
    println!("relative, built by hand: {after} bytes, {} more", after as i64 - before as i64);
}
