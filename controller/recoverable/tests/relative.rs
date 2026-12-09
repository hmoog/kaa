//! The rejected design: an account that asks for its controller anywhere.
//!
//! Before the shipped design, the account was spent only as input 0, put
//! its successor at output 0 and asked for its controller at input 1. The
//! first design that dropped those places let the account stand at any
//! input, put its successor at the output of its own index, and asked for
//! its controller anywhere among the inputs (`cov_id(controller).co_spent()`).
//! This file compiles a copy of the account in that design and runs
//! transactions against it, beside a copy of the recoverable controller
//! whose spend path still requires that output 0 holds the script input 0
//! held, as it did then. The one-time-signature controller, the
//! placeholder and the asset are the shipped scripts.
//!
//! The finding that rejected the design: the rule about input 0 keeps the
//! account naming the recoverable controller only while the account
//! stands at input 0. Whoever holds the key chain named for spending puts
//! something else at input 0 and moves the account to a controller of
//! their choosing. The recovery controller has no say over the account
//! from then on. Taking the index of the account from the witness of the
//! spend path does not close it: the key that spends chooses the witness.
//! The shipped account asks for its controller at the input right after
//! it, and the shipped spend path holds the input right before it, so the
//! same moves are refused. The test below that runs them against the
//! shipped scripts shows which input refuses each. Both changes are
//! needed: the shipped account beside the old spend path is moved by the
//! same key, behind a coin at input 0.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant
//! rules on. It is not acceptance by a node. Every key is a public test
//! value.

mod common;
mod keys;

use std::sync::OnceLock;

use argent_runtime::{ArtifactValue, state};
use common::*;
use kaa_account::{Account, AccountState, Framework, Word, check_paired, framework::entry_witness};
use kaa_controller_ots::{
    OtsController, OtsKit, OtsState, Signature, SpendMessage,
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

/// The account in the rejected design: it asks for its controller anywhere
/// among the inputs, and lets its controller make it name zero. `id !=
/// zero`, the successor at the output of the account's own index and the
/// value rule are the shipped ones.
const ACCOUNT_EDITS: [(&str, &str); 2] = [
    ("require(OpInputCovenantId(this.activeInputIndex + 1) == controller);", "require(cov_id(controller).co_spent());"),
    ("        require(next_controller != zero);\n", ""),
];

/// The rule of the shipped spend path that holds the input before the
/// controller.
const SHIPPED_PIN: &str = "if (this.activeInputIndex > 0) {
            require(tx.outputs[this.activeInputIndex - 1].scriptPubKey == tx.inputs[this.activeInputIndex - 1].scriptPubKey);
        }";

/// The recoverable controller as it was before: its spend path holds
/// input 0.
const PINNED_AT_ZERO: [(&str, &str); 1] = [(SHIPPED_PIN, "require(tx.outputs[0].scriptPubKey == tx.inputs[0].scriptPubKey);")];

/// The recoverable controller with the index of its account in the
/// witness of its spend path, and the rule held there. Only for the test
/// that asks whether this closes the finding.
const INDEXED: [(&str, &str); 2] = [
    ("entry spend() emits next: Recoverable {", "entry spend(int account_input) emits next: Recoverable {"),
    (SHIPPED_PIN, "require(tx.outputs[account_input].scriptPubKey == tx.inputs[account_input].scriptPubKey);"),
];

fn edited(source: String, edits: &[(&str, &str)]) -> String {
    edits.iter().fold(source, |source, (from, to)| {
        assert_eq!(source.matches(from).count(), 1, "`{from}` must occur exactly once");
        source.replace(from, to)
    })
}

struct Copies {
    framework: Framework,
    pinned_at_zero: Scripts,
    indexed: Scripts,
}

fn copies() -> &'static Copies {
    static BUILT: OnceLock<Copies> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let framework = Framework::compile_edited(&directory.path().join("framework"), |name, source| {
            Ok(if name == "account.ag" { edited(source, &ACCOUNT_EDITS) } else { source })
        })
        .unwrap();
        let recoverable = |folder: &str, edits: &'static [(&str, &str)]| {
            Scripts::compile_edited(&directory.path().join(folder), |name, source| {
                Ok(if name == "recoverable.ag" { edited(source, edits) } else { source })
            })
            .unwrap()
        };
        let pinned_at_zero = recoverable("pinned", &PINNED_AT_ZERO);
        let indexed = recoverable("indexed", &INDEXED);
        // The copies hold the rules of the rejected design, as the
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
        for gone in ["OpInputCovenantId(this.activeInputIndex + 1)", "next_controller != zero"] {
            assert!(!account.contains(gone), "{gone} in {account}");
        }
        let pinned = sil("pinned/build/recoverable/sil/Recoverable.sil");
        assert!(pinned.contains("require(tx.outputs[0].scriptPubKey == tx.inputs[0].scriptPubKey);"), "{pinned}");
        assert!(!pinned.contains("this.activeInputIndex - 1"), "{pinned}");
        Copies { framework, pinned_at_zero, indexed }
    })
}

/// One kit of each library over the copy of the account, with the
/// recoverable controller of `recoverable` and the shipped
/// one-time-signature controller.
struct Kits {
    rec: RecoverableKit<'static>,
    ots: OtsKit<'static>,
    /// Whether the recoverable controller is the copy with an index in
    /// the witness of its spend path.
    indexed: bool,
}

fn rejected_kits() -> Kits {
    kits_with(&copies().pinned_at_zero, false)
}

fn kits_with(recoverable: &'static Scripts, indexed: bool) -> Kits {
    let copies = copies();
    let ots = keys::ots_scripts();
    Kits {
        rec: recoverable.kit(&copies.framework, &[ots.app(), open_type()]).unwrap(),
        ots: ots.kit(&copies.framework, &recoverable.apps()).unwrap(),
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
        let unlock = entry_witness(&copies().indexed.recoverable, "Recoverable", controller.state.artifact(), "spend", &args).unwrap();
        Extra { coin: controller.coin.clone(), unlock }
    }
}

// ---------------------------------------------------------------------------
// A key chain behind a one-time-signature controller
// ---------------------------------------------------------------------------

/// A chain of one-time keys and the controller that holds its next guard.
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

    /// The controller's witness: the index of the account's input,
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
        entry_witness(&keys::ots_scripts().ots, "OtsController", state! { guard: self.controller.state.guard }, "authorize", &args)
            .unwrap()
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
// The finding: the spend path of a recoverable controller
// ---------------------------------------------------------------------------

/// An account behind a recoverable controller that names one key chain
/// for spending and another for recovery, all in the rejected design. The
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
fn in_the_rejected_design_the_key_chain_that_spends_moves_an_account_away_from_its_recovery_controller() {
    let scene = behind(rejected_kits(), 0x10);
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
    // The recoverable controller refuses.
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
    assert_eq!(tx.outputs[0].script_public_key, scene.controller.coin.utxo.script_public_key);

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
fn an_index_of_the_account_in_the_witness_of_the_spend_path_does_not_close_it() {
    // A copy of the recoverable controller whose spend path takes the
    // index of its account from the witness and requires that output to
    // hold the script that input held. The witness is written by whoever
    // builds the transaction, here the holder of the key chain that
    // spends. They point it at an input that comes back as it was.
    let scene = behind(kits_with(&copies().indexed, true), 0x50);
    let kits = &scene.kits;
    let theirs = Signer::open(kits, 0x60);

    // Pointed at the account, the copy refuses the move.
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

#[test]
fn with_the_shipped_account_the_rule_about_input_0_does_not_hold_an_account_behind_a_coin() {
    // The shipped account, which asks for its controller right after it,
    // beside the recoverable controller as it was before, whose spend path
    // holds input 0. The account stands at input 1 behind a coin of
    // whoever pays the fee, with the recoverable controller right after
    // it. The key chain that spends signs a move to a controller of its
    // choosing. Every input passes. So the shipped account needs the
    // shipped spend path, which holds the input right before the
    // controller.
    let ots = keys::ots_scripts();
    let pinned = &copies().pinned_at_zero;
    let kits = Kits {
        rec: pinned.kit(framework(), &[ots.app(), open_type()]).unwrap(),
        ots: ots.kit(framework(), &pinned.apps()).unwrap(),
        indexed: false,
    };
    let scene = behind(kits, 0x68);
    let kits = &scene.kits;
    let theirs = Signer::open(kits, 0x6c);
    let (coin, change) = payer();
    let (tx, entries) = scene.signed(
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
    assert_accepted(&tx, &entries);
    assert_eq!(account_after(&scene.account, theirs.id(), &tx, 1).state.controller, theirs.id().as_bytes());
}

#[test]
fn the_shipped_scripts_refuse_each_of_these_moves() {
    // Every move of the two tests above, against the shipped scripts. The
    // key chain named for spending signs exactly each transaction, for the
    // account where it stands. In each, the account and the recoverable
    // controller do not stand together as the account requires, or they
    // do and the recoverable controller holds the account. The libraries
    // refuse each layout before anything is signed: kaa-account's check
    // of the pairing, or the check of the spend step, which says that it
    // holds the input before it.
    let kits = keys::kits();
    let spending = Keys::open(&kits, 0x30);
    let rescue = Keys::open(&kits, 0x38);
    let theirs = Keys::open(&kits, 0x40);
    let controller = keys::recoverable(&kits, 0x30, spending.id(), rescue.id());
    let account = open_account_naming(&kits.rec, 0x30, controller.id);
    let asset = deposit(&kits.rec, account.id, 0x30, 10 * KAS);
    let kit = &kits.rec;
    let moved = |at: usize| {
        (
            Extra::account(kit, &account, theirs.id().as_bytes()),
            back(&account.coin, kit.account_script(&AccountState::naming(theirs.id())).unwrap(), account.id, at),
        )
    };
    let kept = |at: usize| (Extra::spending(kit, &controller), recoverable_output(kit, &controller, &controller.state, at));
    let paid = || (Extra::asset(kit, account.id, asset.clone()), pay(10 * KAS - FEE));
    let step = controller.spend_step(kit).unwrap();
    let run = |pairs: Vec<(Extra, TransactionOutput)>, signer: usize, at: usize, refusing: &[usize]| {
        let (mut tx, entries) = Layout::paired(pairs).build();
        spending.sign_exactly(&kits, &mut tx, &entries, signer, at);
        assert_refused_by(&tx, &entries, refusing);
        (tx, entries)
    };
    let held = |tx: &Transaction, entries: &[UtxoEntry], index: usize| {
        let refusal = step.check_laid_in(tx, entries, index).unwrap_err().to_string();
        assert!(refusal.contains(&format!("the step at input {index} holds the input before it")), "{refusal}");
    };

    // The recoverable controller at input 0 and the account at input 1:
    // the account refuses, because input 2 is not its controller.
    let (tx, entries) = run(vec![kept(0), moved(1), spending.by_hand(&kits, 2), paid()], 2, 1, &[1]);
    let refusal = check_paired(&tx, &entries, &[&account]).unwrap_err().to_string();
    assert_eq!(refusal, "the input right after the account at input 1 is not the controller it names");
    // A coin at input 0, the account at input 1 and the recoverable
    // controller right after it: the controller holds input 1, and
    // refuses.
    let (coin, change) = payer();
    let (tx, entries) = run(vec![(coin, change), moved(1), kept(2), spending.by_hand(&kits, 3), paid()], 3, 1, &[2]);
    assert_eq!(check_paired(&tx, &entries, &[&account]).unwrap(), [1]);
    held(&tx, &entries, 2);
    // The account at input 0, the controller right after it and a coin
    // behind them: the controller holds input 0, and refuses.
    let (coin, change) = payer();
    let (tx, entries) = run(vec![moved(0), kept(1), (coin, change), spending.by_hand(&kits, 3), paid()], 3, 0, &[1]);
    assert_eq!(check_paired(&tx, &entries, &[&account]).unwrap(), [0]);
    held(&tx, &entries, 1);
}

// ---------------------------------------------------------------------------
// What the rejected design also changed
// ---------------------------------------------------------------------------

#[test]
fn in_the_rejected_design_one_signature_moves_two_accounts_that_name_the_same_controller() {
    let kits = rejected_kits();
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
fn an_account_that_names_its_own_id_is_open_to_anybody_in_the_rejected_design() {
    let kits = rejected_kits();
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
fn an_account_that_comes_to_name_zero_is_frozen_in_the_rejected_design() {
    let kits = rejected_kits();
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
