//! Why the spend path holds the input right before the recovery policy.
//!
//! Two rules keep the account beside its recovery policy: the account asks
//! for the controller it names at the input right after it, and the spend
//! path of the recovery policy requires that the input right before it
//! comes back with the script it had (the pin). This file compiles copies
//! with other rules in their place and runs the attack each one lets
//! through:
//!
//! - an account that asks for its controller anywhere among the inputs
//!   (`cov_id(controller).co_spent()`), without the rule against naming zero;
//! - a recovery policy whose spend path pins input 0 instead: output 0 holds the script input 0
//!   held;
//! - a recovery policy whose spend path pins the input whose index its witness gives.
//!
//! The copies, like the shipped scripts, ask nothing about where a
//! successor stands, and the tests put each one at the output of its
//! input's index. The one-time-signature sigscheme and the address are the
//! shipped scripts.
//!
//! What the copies let through: a pin at input 0 keeps the account naming
//! the recovery policy only while the account stands at input 0. Whoever
//! holds the key chain named for spending puts something else at input 0
//! and moves the account to a controller of their choosing, and the
//! recovery controller has no say over the account from then on. A pin at
//! an index the witness gives does not help: the key that spends writes
//! the witness. The shipped scripts refuse every one of these moves, and
//! both shipped rules are needed: the shipped account beside a pin at
//! input 0 is moved by the same key, behind a coin at input 0. The last
//! three tests show what an account that asks anywhere lets through by
//! itself.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant
//! rules on. It is not acceptance by a node. Every key is a public test
//! value.

mod common;
mod keys;

use std::sync::OnceLock;

use argent_runtime::{ArtifactValue, state};
use common::*;
use kaa_account::{Account, AccountRule};
use kaa_devkit_argent::{AccountCoin, Coin, Controller, Word, spend::signing_hash};
use kaa_devkit_tests::{WithoutRule, entry_witness};
use kaa_policy_recovery::{Recoverable, Recovery, Scripts};
use kaa_sigscheme_ots::{Kit, Ots, OtsState, Signature, SpendMessage, message::helper_signature};
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};
use kaspa_txscript::{
    opcodes::codes::{Op1, OpCovInputCount, OpData32, OpVerify},
    pay_to_script_hash_signature_script,
};
use keys::{Chain, Keys};

// ---------------------------------------------------------------------------
// The copies
// ---------------------------------------------------------------------------

/// The rule of the shipped spend path that holds the input before the
/// controller.
const SHIPPED_PIN: &str = "if (this.activeInputIndex > 0) {
            require(tx.outputs[OpAuthOutputIdx(this.activeInputIndex - 1, 0)].scriptPubKey == tx.inputs[this.activeInputIndex - 1].scriptPubKey);
        }";

/// The recovery policy with a pin at input 0: its spend path holds input
/// 0 instead of the input right before it.
const PINNED_AT_ZERO: [(&str, &str); 1] =
    [(SHIPPED_PIN, "require(tx.outputs[0].scriptPubKey == tx.inputs[0].scriptPubKey);")];

/// The recovery policy with the index of its account in the witness of
/// its spend path, and the pin held there.
const INDEXED: [(&str, &str); 2] = [
    ("entry spend() emits next: Policy {", "entry spend(int account_input) emits next: Policy {"),
    (
        SHIPPED_PIN,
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
    pinned_at_zero: Scripts,
    indexed: Scripts,
}

fn copies() -> &'static Copies {
    static BUILT: OnceLock<Copies> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let recoverable = |folder: &str, edits: &'static [(&str, &str)]| {
            Scripts::compile_edited(&directory.path().join(folder), |name, source| {
                Ok(if name == "policy.ag" { edited(source, edits) } else { source })
            })
            .unwrap()
        };
        let pinned_at_zero = recoverable("pinned", &PINNED_AT_ZERO);
        let indexed = recoverable("indexed", &INDEXED);
        // The copies hold the rules above, as the compiler writes them.
        let sil = |path: &str| std::fs::read_to_string(directory.path().join(path)).unwrap();
        let pinned = sil("pinned/build/policy/sil/Policy.sil");
        assert!(
            pinned.contains("require(tx.outputs[0].scriptPubKey == tx.inputs[0].scriptPubKey);"),
            "{pinned}"
        );
        assert!(!pinned.contains("this.activeInputIndex - 1"), "{pinned}");
        Copies { pinned_at_zero, indexed }
    })
}

/// One kit of each library over the copy of the account, with the
/// recovery policy of `recoverable` and the shipped one-time-signature
/// sigscheme.
struct Kits {
    rec: Kit<'static>,
    ots: Kit<'static>,
    /// Whether the recovery policy is the copy with an index in the
    /// witness of its spend path.
    indexed: bool,
}

/// The account that asks anywhere and the recovery policy with a pin at
/// input 0.
fn variant_kits() -> Kits {
    kits_with(&copies().pinned_at_zero, false)
}

/// `kit` over the account that asks for its controller anywhere among the
/// inputs, and may come to name zero.
fn asking_anywhere(kit: Kit<'static>) -> Kit<'static> {
    kit.replacing(AccountRule::ControllerFollowsAccount, &[OpCovInputCount, OpVerify])
        .replacing(AccountRule::NextIsNonzero, &[Op1])
}

fn kits_with(recoverable: &'static Scripts, indexed: bool) -> Kits {
    let ots = keys::ots_scripts();
    Kits {
        rec: asking_anywhere(
            recoverable.kit(&[ots.apps(), vec![open_fixture()]].concat()).unwrap(),
        ),
        ots: asking_anywhere(ots.kit(&recoverable.apps()).unwrap()),
        indexed,
    }
}

impl Kits {
    /// The recovery policy on its spend path. The copy with an index is
    /// told that the account stands at `account`.
    fn spending(&self, controller: &Recoverable, account: usize) -> Extra {
        if !self.indexed {
            return Extra::spending(&self.rec, controller);
        }
        let args = [ArtifactValue::Int(account as i64)];
        let unlock = entry_witness(
            &copies().indexed.recoverable,
            "Policy",
            controller.state.artifact(),
            "spend",
            &args,
        )
        .unwrap();
        Extra { coin: controller.coin.clone(), unlock }
    }
}

// ---------------------------------------------------------------------------
// A key chain behind a one-time-signature sigscheme
// ---------------------------------------------------------------------------

/// A chain of one-time keys and the controller that holds its next guard.
struct Signer {
    chain: Chain,
    controller: Ots,
    used: usize,
}

impl Signer {
    fn open(kits: &Kits, tag: u8) -> Self {
        let chain = Chain::new(tag, 3);
        let state = OtsState { guard: chain.head() };
        let tx = Ots::genesis(
            &kits.ots,
            &funding(tag, 1, RESERVE + FEE),
            ordinary_unlock(),
            &state,
            RESERVE,
            &[],
        )
        .unwrap();
        Self { controller: Ots::verify_genesis(&tx, &kits.ots, &state).unwrap(), chain, used: 0 }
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
        let script = Ots::script(&kits.ots, &OtsState { guard: self.previous() }).unwrap();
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
        self.chain.key(self.used).sign(&message.bytes().unwrap())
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
        entry_witness(
            &keys::ots_scripts().ots,
            "SigScheme",
            state! { guard: self.controller.state.guard },
            "authorize",
            &args,
        )
        .unwrap()
    }

    /// Sign exactly `tx` with the next key, for the account at input
    /// `account`, and write the witness of this controller at input
    /// `index`. Returns the signature and the `m` it covers.
    fn sign(
        &self,
        tx: &mut Transaction,
        entries: &[UtxoEntry],
        index: usize,
        account: usize,
    ) -> (Signature, Word) {
        let m = signing_hash(tx, entries, index).unwrap();
        let signature = self.signature(entries[account].covenant_id.unwrap(), m);
        tx.inputs[index].signature_script = self.witness(account, &signature, m);
        tx.finalize();
        (signature, m)
    }

    /// This chain one key on, after `tx` confirmed with its successor at
    /// output `index`.
    fn after(self, tx: &Transaction, index: usize) -> Self {
        let controller =
            self.controller.successor(&OtsState { guard: self.previous() }, tx, index).unwrap();
        Self { controller, used: self.used + 1, ..self }
    }
}

/// The account coming back holding `state`, admitted by input `index`.
fn account_back(account: &AccountCoin, state: &Account, index: usize) -> TransactionOutput {
    back(&account.coin, state.script_public_key(), account.id, index)
}

/// The account as it is.
fn account_kept(account: &AccountCoin, index: usize) -> (Extra, TransactionOutput) {
    (
        Extra::account(account, account.account.controller),
        account_back(account, &account.account, index),
    )
}

/// The account coming back naming `next`, its code as it is. Zero too:
/// the copy of the account here lets it come to name zero.
fn account_moved(account: &AccountCoin, next: Hash, index: usize) -> (Extra, TransactionOutput) {
    let witness = [&[OpData32][..], &next.as_bytes()].concat();
    let unlock =
        pay_to_script_hash_signature_script(account.account.redeem_script().to_vec(), witness)
            .unwrap();
    (
        Extra { unlock, coin: account.coin.clone() },
        account_back(account, &successor(account, next), index),
    )
}

/// The account naming `next`, its code as it is: zero too, which
/// `AccountCoin::next_account` refuses.
fn successor(account: &AccountCoin, next: Hash) -> Account {
    Account { controller: next, ..account.account }
}

/// The account after `tx` confirmed with its successor at output `index`.
fn account_after(account: &AccountCoin, next: Hash, tx: &Transaction, index: usize) -> AccountCoin {
    AccountCoin {
        id: account.id,
        coin: kaa_devkit_argent::Coin::from_output(tx, index as u32).unwrap(),
        account: successor(account, next),
    }
}

// ---------------------------------------------------------------------------
// The pin of the spend path
// ---------------------------------------------------------------------------

/// An account behind a recovery policy that names one key chain for
/// spending and another for recovery, all of the copies in `kits`. The
/// account holds one coin of 10 KAS.
struct Behind {
    kits: Kits,
    spending: Signer,
    rescue: Signer,
    controller: Recoverable,
    account: AccountCoin,
    coin: kaa_devkit_argent::Coin,
}

fn behind(kits: Kits, tag: u8) -> Behind {
    let spending = Signer::open(&kits, tag);
    let rescue = Signer::open(&kits, tag + 0x08);
    let controller =
        open_recoverable(&kits.rec, tag, spending.id(), Recovery::Controller(rescue.id()));
    let account = open_account_naming(&kits.rec, tag, controller.id);
    let coin = deposit(&kits.rec, account.id, tag, 10 * KAS);
    Behind { kits, spending, rescue, controller, account, coin }
}

impl Behind {
    fn controller_kept(&self, index: usize, account: usize) -> (Extra, TransactionOutput) {
        let kit = &self.kits.rec;
        (
            self.kits.spending(&self.controller, account),
            recoverable_output(kit, &self.controller, &self.controller.state, index),
        )
    }

    fn coin_paid(&self) -> (Extra, TransactionOutput) {
        (Extra::address(&self.kits.rec, self.account.id, self.coin.clone()), pay(10 * KAS - FEE))
    }

    /// The transaction of `pairs`, signed by the key chain named for
    /// spending at input `signer` for the account at input `account`.
    fn signed(
        &self,
        pairs: Vec<(Extra, TransactionOutput)>,
        signer: usize,
        account: usize,
    ) -> (Transaction, Vec<UtxoEntry>) {
        let (mut tx, entries) = Layout::paired(pairs).build();
        self.spending.sign(&mut tx, &entries, signer, account);
        (tx, entries)
    }
}

#[test]
fn with_a_pin_at_input_0_the_key_chain_that_spends_moves_an_account_away_from_its_recovery_controller()
 {
    // The account that asks anywhere, behind the recovery policy with a
    // pin at input 0.
    let scene = behind(variant_kits(), 0x10);
    let kits = &scene.kits;
    let theirs = Signer::open(kits, 0x20);

    // The honest payment as the library lays it out: the account at input
    // 0, the recovery policy at 1, the key chain at 2.
    let (tx, entries) = scene.signed(
        vec![
            account_kept(&scene.account, 0),
            scene.controller_kept(1, 0),
            (scene.spending.input(), scene.spending.output(kits, 2)),
            scene.coin_paid(),
        ],
        2,
        0,
    );
    assert_accepted(&tx, &entries);

    // The same payment with a coin of whoever pays the fee at input 0.
    // The account stands at input 1 and passes.
    let (ordinary, change) = payer();
    let (tx, entries) = scene.signed(
        vec![
            (ordinary, change),
            account_kept(&scene.account, 1),
            scene.controller_kept(2, 1),
            (scene.spending.input(), scene.spending.output(kits, 3)),
            scene.coin_paid(),
        ],
        3,
        1,
    );
    assert_accepted(&tx, &entries);

    // With the account at input 0, the key chain that spends signs a
    // payment in which the account comes back naming another controller.
    // The recovery policy refuses.
    let (tx, entries) = scene.signed(
        vec![
            account_moved(&scene.account, theirs.id(), 0),
            scene.controller_kept(1, 0),
            (scene.spending.input(), scene.spending.output(kits, 2)),
            scene.coin_paid(),
        ],
        2,
        0,
    );
    assert_refused_by(&tx, &entries, &[1]);

    // The attack. The same key signs the same move with the recovery
    // policy at input 0 and the account at input 1. The rule of the
    // spend path compares the recovery policy's own successor with
    // itself. Every input passes, and the account names `theirs`.
    let moved = vec![
        scene.controller_kept(0, 1),
        account_moved(&scene.account, theirs.id(), 1),
        (scene.spending.input(), scene.spending.output(kits, 2)),
        scene.coin_paid(),
    ];
    let (tx, entries) = scene.signed(moved, 2, 1);
    assert_accepted(&tx, &entries);
    let account = account_after(&scene.account, theirs.id(), &tx, 1);
    let named = kits.rec.account(theirs.id()).unwrap().script_public_key();
    assert_eq!(
        Coin::continued(&tx, 1, scene.account.id, "account").unwrap().utxo.script_public_key,
        named
    );
    assert_eq!(tx.outputs[0].script_public_key, scene.controller.coin.utxo.script_public_key);

    // Anything else at input 0 that comes back with its script does as
    // well: here an ordinary coin and its change.
    let (ordinary, change) = payer();
    let (other, entries) = scene.signed(
        vec![
            (ordinary, change),
            account_moved(&scene.account, theirs.id(), 1),
            scene.controller_kept(2, 1),
            (scene.spending.input(), scene.spending.output(kits, 3)),
            scene.coin_paid(),
        ],
        3,
        1,
    );
    assert_accepted(&other, &entries);

    // From then on `theirs` alone spends the account and what is paid to
    // it later. No recovery policy is in that transaction.
    let later = deposit(&kits.rec, account.id, 0x11, 3 * KAS);
    let (mut tx, entries) = Layout::paired(vec![
        account_kept(&account, 0),
        (theirs.input(), theirs.output(kits, 1)),
        (Extra::address(&kits.rec, account.id, later), pay(3 * KAS - FEE)),
    ])
    .build();
    theirs.sign(&mut tx, &entries, 1, 0);
    assert_accepted(&tx, &entries);

    // The key chain named for recovery has no say over it afterwards. It
    // signs a repair that would move the account back: the recovery
    // policy on its recovery path passes beside it, and the account,
    // which names another controller now, refuses.
    let back_home = Signer::open(kits, 0x21);
    let next =
        kaa_policy_recovery::RecoverableState { spend: back_home.id(), ..scene.controller.state };
    let (mut tx, entries) = Layout::paired(vec![
        account_moved(&account, scene.controller.id, 0),
        (
            Extra::recovering(&kits.rec, &scene.controller, &next),
            recoverable_output(&kits.rec, &scene.controller, &next, 1),
        ),
        (scene.rescue.input(), scene.rescue.output(kits, 2)),
    ])
    .build();
    scene.rescue.sign(&mut tx, &entries, 2, 0);
    assert_refused_by(&tx, &entries, &[0]);
}

#[test]
fn an_index_of_the_account_in_the_witness_of_the_spend_path_does_not_close_it() {
    // A copy of the recovery policy whose spend path takes the index of
    // its account from the witness and requires that output to hold the
    // script that input held. The witness is written by whoever builds the
    // transaction, here the holder of the key chain that spends. They point
    // it at an input that comes back as it was.
    let scene = behind(kits_with(&copies().indexed, true), 0x50);
    let kits = &scene.kits;
    let theirs = Signer::open(kits, 0x60);

    // Pointed at the account, the copy refuses the move.
    let (tx, entries) = scene.signed(
        vec![
            scene.controller_kept(0, 1),
            account_moved(&scene.account, theirs.id(), 1),
            (scene.spending.input(), scene.spending.output(kits, 2)),
            scene.coin_paid(),
        ],
        2,
        1,
    );
    assert_refused_by(&tx, &entries, &[0]);

    // Pointed at the recovery policy itself, or at the coin that pays
    // the fee, it passes, and the account names `theirs`.
    let (tx, entries) = scene.signed(
        vec![
            scene.controller_kept(0, 0),
            account_moved(&scene.account, theirs.id(), 1),
            (scene.spending.input(), scene.spending.output(kits, 2)),
            scene.coin_paid(),
        ],
        2,
        1,
    );
    assert_accepted(&tx, &entries);
    let (ordinary, change) = payer();
    let (tx, entries) = scene.signed(
        vec![
            account_moved(&scene.account, theirs.id(), 0),
            scene.controller_kept(1, 2),
            (ordinary, change),
            (scene.spending.input(), scene.spending.output(kits, 3)),
            scene.coin_paid(),
        ],
        3,
        0,
    );
    assert_accepted(&tx, &entries);
}

#[test]
fn with_the_shipped_account_the_rule_about_input_0_does_not_hold_an_account_behind_a_coin() {
    // The shipped account, which asks for its controller right after it,
    // beside the copy of the recovery policy whose spend path holds input
    // 0. The account stands at input 1 behind a coin of whoever
    // pays the fee, with the recovery policy right after it. The key
    // chain that spends signs a move to a controller of its choosing. Every
    // input passes. So the shipped account needs the shipped spend path,
    // which holds the input right before the controller.
    let ots = keys::ots_scripts();
    let pinned = &copies().pinned_at_zero;
    let kits = Kits {
        rec: pinned.kit(&[ots.apps(), vec![open_fixture()]].concat()).unwrap(),
        ots: ots.kit(&pinned.apps()).unwrap(),
        indexed: false,
    };
    let scene = behind(kits, 0x68);
    let kits = &scene.kits;
    let theirs = Signer::open(kits, 0x6c);
    let (ordinary, change) = payer();
    let (tx, entries) = scene.signed(
        vec![
            (ordinary, change),
            account_moved(&scene.account, theirs.id(), 1),
            scene.controller_kept(2, 1),
            (scene.spending.input(), scene.spending.output(kits, 3)),
            scene.coin_paid(),
        ],
        3,
        1,
    );
    assert_accepted(&tx, &entries);
    assert_eq!(account_after(&scene.account, theirs.id(), &tx, 1).account.controller, theirs.id());
}

#[test]
fn the_shipped_scripts_refuse_each_of_these_moves() {
    // Every move of the two tests above, against the shipped scripts. The
    // key chain named for spending signs exactly each transaction, for the
    // account where it stands. In each, the account and the recovery
    // policy do not stand together as the account requires, or they
    // do and the recovery policy holds the account. The libraries refuse
    // each layout before anything is signed: kaa-account's check of the
    // pairing, or the check of the spend policy, which says that it holds
    // the input before it.
    let kits = keys::kits();
    let spending = Keys::open(&kits, 0x30);
    let rescue = Keys::open(&kits, 0x38);
    let theirs = Keys::open(&kits, 0x40);
    let controller =
        keys::recoverable(&kits, 0x30, spending.id(), Recovery::Controller(rescue.id()));
    let account = open_account_naming(&kits.rec, 0x30, controller.id);
    let coin = deposit(&kits.rec, account.id, 0x30, 10 * KAS);
    let kit = &kits.rec;
    let moved = |at: usize| {
        (
            Extra::account(&account, theirs.id()),
            back(
                &account.coin,
                kit.account(theirs.id()).unwrap().script_public_key(),
                account.id,
                at,
            ),
        )
    };
    let kept = |at: usize| {
        (
            Extra::spending(kit, &controller),
            recoverable_output(kit, &controller, &controller.state, at),
        )
    };
    let paid = || (Extra::address(kit, account.id, coin.clone()), pay(10 * KAS - FEE));
    let policy = controller.spend_policy(kit).unwrap();
    let run =
        |pairs: Vec<(Extra, TransactionOutput)>, signer: usize, at: usize, refusing: &[usize]| {
            let (mut tx, entries) = Layout::paired(pairs).build();
            spending.sign_exactly(&kits, &mut tx, &entries, signer, at);
            assert_refused_by(&tx, &entries, refusing);
            (tx, entries)
        };
    let held = |tx: &Transaction, entries: &[UtxoEntry], index: usize| {
        let refusal = policy.check_laid_in(tx, entries, index).unwrap_err().to_string();
        assert!(
            refusal.contains(&format!("the policy at input {index} holds the input before it")),
            "{refusal}"
        );
    };

    // The recovery policy at input 0 and the account at input 1: the
    // account refuses, because input 2 is not its controller.
    let (tx, entries) =
        run(vec![kept(0), moved(1), spending.by_hand(&kits, 2), paid()], 2, 1, &[1]);
    let refusal = AccountCoin::check_paired(&tx, &entries, &[&account]).unwrap_err().to_string();
    assert_eq!(
        refusal,
        "the input right after the account at input 1 is not the controller it names"
    );
    // A coin at input 0, the account at input 1 and the recovery
    // policy right after it: the controller holds input 1, and
    // refuses.
    let (ordinary, change) = payer();
    let (tx, entries) = run(
        vec![(ordinary, change), moved(1), kept(2), spending.by_hand(&kits, 3), paid()],
        3,
        1,
        &[2],
    );
    assert_eq!(AccountCoin::check_paired(&tx, &entries, &[&account]).unwrap(), [1]);
    held(&tx, &entries, 2);
    // The account at input 0, the controller right after it and a coin
    // behind them: the controller holds input 0, and refuses.
    let (ordinary, change) = payer();
    let (tx, entries) = run(
        vec![moved(0), kept(1), (ordinary, change), spending.by_hand(&kits, 3), paid()],
        3,
        0,
        &[1],
    );
    assert_eq!(AccountCoin::check_paired(&tx, &entries, &[&account]).unwrap(), [0]);
    held(&tx, &entries, 1);
}

// ---------------------------------------------------------------------------
// What an account that asks anywhere lets through
// ---------------------------------------------------------------------------

#[test]
fn where_the_account_asks_anywhere_one_signature_moves_two_accounts_that_name_the_same_controller()
{
    let kits = variant_kits();
    let keys = Signer::open(&kits, 0x90);
    let first = open_account_naming(&kits.rec, 0x90, keys.id());
    let second = open_account_naming(&kits.rec, 0x91, keys.id());
    let first_coin = deposit(&kits.rec, first.id, 0x90, 10 * KAS);
    let second_coin = deposit(&kits.rec, second.id, 0x91, 10 * KAS);
    let layout = Layout::paired(vec![
        account_kept(&first, 0),
        account_kept(&second, 1),
        (keys.input(), keys.output(&kits, 2)),
        (Extra::address(&kits.rec, first.id, first_coin), pay(10 * KAS - FEE)),
        (Extra::address(&kits.rec, second.id, second_coin), pay(10 * KAS - FEE)),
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
    paid_elsewhere.outputs[4].script_public_key =
        kits.rec.address(second.id).unwrap().script_public_key();
    paid_elsewhere.finalize();
    assert_refused_by(&paid_elsewhere, &entries, &[2]);
    let mut moved = layout.clone();
    (moved.inputs[1], moved.outputs[1]) = account_moved(&second, first.id, 1);
    let (mut moved, entries) = moved.build();
    moved.inputs[2].signature_script = keys.witness(0, &signature, m);
    moved.finalize();
    assert_refused_by(&moved, &entries, &[2]);
}

#[test]
fn where_the_account_asks_anywhere_an_account_that_names_its_own_id_is_open_to_anybody() {
    let kits = variant_kits();
    let keys = Signer::open(&kits, 0xa0);
    let account = open_account_naming(&kits.rec, 0xa0, keys.id());
    let coin = deposit(&kits.rec, account.id, 0xa0, 10 * KAS);

    // Its controller signs it over to its own ID.
    let (mut tx, entries) = Layout::paired(vec![
        account_moved(&account, account.id, 0),
        (keys.input(), keys.output(&kits, 1)),
    ])
    .build();
    keys.sign(&mut tx, &entries, 1, 0);
    assert_accepted(&tx, &entries);
    let own = account_after(&account, account.id, &tx, 0);

    // Then anybody spends it and its coin, with nothing else in the
    // transaction: the account is an input of its own covenant.
    let (tx, entries) = Layout::paired(vec![
        account_moved(&own, keys.id(), 0),
        (Extra::address(&kits.rec, account.id, coin), pay(10 * KAS - FEE)),
    ])
    .build();
    assert_accepted(&tx, &entries);
}

#[test]
fn where_the_account_asks_anywhere_an_account_that_comes_to_name_zero_is_frozen() {
    let kits = variant_kits();
    let keys = Signer::open(&kits, 0xb0);
    let account = open_account_naming(&kits.rec, 0xb0, keys.id());
    let coin = deposit(&kits.rec, account.id, 0xb0, 10 * KAS);
    let zero = Hash::default();

    // Its controller signs it over to zero, and the script lets it.
    let (mut tx, entries) = Layout::paired(vec![
        account_moved(&account, zero, 0),
        (keys.input(), keys.output(&kits, 1)),
    ])
    .build();
    keys.sign(&mut tx, &entries, 1, 0);
    assert_accepted(&tx, &entries);
    let zeroed = account_after(&account, zero, &tx, 0);
    let keys = keys.after(&tx, 1);

    // No input counts as an input of covenant zero: not an ordinary coin
    // and not the controller it named before, which signs.
    let (ordinary, change) = payer();
    let (tx, entries) = Layout::paired(vec![
        account_moved(&zeroed, keys.id(), 0),
        (ordinary, change),
        (Extra::address(&kits.rec, account.id, coin.clone()), pay(10 * KAS - FEE)),
    ])
    .build();
    assert_refused_by(&tx, &entries, &[0]);
    let (mut tx, entries) = Layout::paired(vec![
        account_moved(&zeroed, keys.id(), 0),
        (keys.input(), keys.output(&kits, 1)),
        (Extra::address(&kits.rec, account.id, coin), pay(10 * KAS - FEE)),
    ])
    .build();
    keys.sign(&mut tx, &entries, 1, 0);
    assert_refused_by(&tx, &entries, &[0]);
}
