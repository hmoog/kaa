//! The signing journal: one message per key, durably, or no signature at all.
//!
//! One file is one chain of one-time keys behind one one-time-signature
//! controller. The account names that controller directly in every test
//! here. Every master and seed here is a disposable public test value, and
//! every wallet file lives in a temporary directory.

mod common;

use std::{
    fs::{self, OpenOptions, TryLockError},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};

use common::*;
use kaa_account::vm::{Measurement, execute};
use kaa_controller_ots::{
    Account, AccountState, OtsController, OtsKit, OtsState, Scripts, SigningKey, Spend, SpendMessage, Word, link,
    message::MESSAGE_BYTES,
    wallet::{MAX_SLOTS, SlotStatus, Wallet},
};
use kaspa_consensus_core::tx::{Transaction, UtxoEntry};

/// A public test master. A journal made from it protects nothing.
const MASTER: Word = [0xa7; 32];

struct Fixture {
    _directory: tempfile::TempDir,
    path: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("account.wallet");
        Self { _directory: directory, path }
    }
}

type Funded = (Fixture, OtsKit<'static>, Account, OtsController, Spend, Spend);

/// A wallet, an account that names a controller opened with the wallet's
/// head, and two spends of the account's one 10 KAS asset. The account and
/// the controller are returned in that order.
fn funded(slots: u32) -> Funded {
    let fixture = Fixture::new();
    let wallet = Wallet::create(&fixture.path, slots).unwrap();
    funded_with(fixture, wallet)
}

/// As [`funded`], with keys a test can derive again from [`MASTER`].
fn funded_from_master(slots: u32) -> Funded {
    let fixture = Fixture::new();
    let wallet = Wallet::create_with_master(&fixture.path, slots, MASTER).unwrap();
    funded_with(fixture, wallet)
}

fn funded_with(fixture: Fixture, wallet: Wallet) -> Funded {
    let kit = kit();
    let (account, signer) = open_account(&kit, 0x71, wallet.head());
    let asset = deposit(&kit, account.id, 0x72, 10 * KAS);
    // A chain's last key has no next guard. Tests of it plan their own spends.
    let previous = wallet.previous(wallet.head(), None).unwrap_or(wallet.head());
    let to_payee = spend(&account, &signer, previous, vec![asset], vec![pay(10 * KAS - FEE)]);
    let mut to_other = to_payee.clone();
    to_other.outputs[0].script = other_script();
    (fixture, kit, account, signer, to_payee, to_other)
}

/// Assert that a call was refused, and for a reason that mentions `reason`.
#[track_caller]
fn refused<T, E: std::fmt::Display>(result: Result<T, E>, reason: &str) {
    match result {
        Ok(_) => panic!("accepted, where a refusal that mentions `{reason}` was expected"),
        Err(error) => assert!(error.to_string().contains(reason), "refused for another reason: {error}"),
    }
}

/// As [`refused`], for a reason that is the whole message.
#[track_caller]
fn refused_as<T, E: std::fmt::Display>(result: Result<T, E>, reason: &str) {
    match result {
        Ok(_) => panic!("accepted, where the refusal `{reason}` was expected"),
        Err(error) => assert_eq!(error.to_string(), reason, "refused for another reason"),
    }
}

/// Assert that the script of input `at` refuses the transaction and that
/// the script of every other input passes: the rule that was broken is
/// that one script's.
#[track_caller]
fn refused_only_by(tx: &Transaction, entries: &[UtxoEntry], at: usize) {
    for index in 0..entries.len() {
        if index == at {
            assert_rejected(tx, entries, index);
        } else if let Err(error) = run(tx, entries, index) {
            panic!("input {index} failed as well: {error}");
        }
    }
}

fn flip(path: &Path, position: SeekFrom) {
    let mut file = OpenOptions::new().read(true).write(true).open(path).unwrap();
    file.seek(position).unwrap();
    let mut byte = [0];
    file.read_exact(&mut byte).unwrap();
    file.seek(SeekFrom::Current(-1)).unwrap();
    file.write_all(&[byte[0] ^ 1]).unwrap();
    file.sync_all().unwrap();
}

fn poke(path: &Path, offset: u64, bytes: &[u8]) {
    let mut file = OpenOptions::new().write(true).open(path).unwrap();
    file.seek(SeekFrom::Start(offset)).unwrap();
    file.write_all(bytes).unwrap();
    file.sync_all().unwrap();
}

fn peek(path: &Path, offset: u64, length: u64) -> Vec<u8> {
    fs::read(path).unwrap()[offset as usize..(offset + length) as usize].to_vec()
}

/// Why the journal refuses, as its errors say it.
const BOUND: &str = "slot already bound to a different";
const DAMAGED: &str = "damaged reservation";
const NOT_NEW: &str = "a replacement must be nonzero and new to this wallet";
const NO_KEY: &str = "this wallet holds no key for the current guard";
const NOT_NEXT: &str = "successor is not this chain's next guard";
const TOO_EARLY: &str = "an earlier key of this chain has not signed yet";
const LOCKED: &str = "locked by another signer";

// The file, as src/wallet.rs lays it out.
/// Magic, slot count, master, guard table tag.
const HEADER: u64 = 8 + 4 + 32 + 32;
const MESSAGE: u64 = MESSAGE_BYTES as u64;
/// Free or bound, the message, plan offset, plan length, tag.
const RECORD: u64 = 1 + MESSAGE + 8 + 4 + 32;

fn record_offset(slots: u64, slot: u64) -> u64 {
    HEADER + 32 * slots + (slot - 1) * RECORD
}

/// The journal's keyed derivation, repeated here so a test can check the
/// file against the layout and derive a test key with no journal.
fn keyed(master: &Word, domain: &[u8], parts: &[&[u8]]) -> Word {
    let mut hasher = blake3::Hasher::new_keyed(master);
    hasher.update(domain);
    for part in parts {
        hasher.update(part);
    }
    *hasher.finalize().as_bytes()
}

fn slot_seed(master: &Word, slot: u32) -> Word {
    keyed(master, b"KOA1/wallet/slot", &[&slot.to_le_bytes()])
}

fn slot_key(master: &Word, slot: u32) -> SigningKey {
    SigningKey::from_seed(slot_seed(master, slot))
}

// ---------------------------------------------------------------------------
// The file and its chain.
// ---------------------------------------------------------------------------

#[test]
fn a_journal_is_created_once_and_reopens_as_it_was() {
    let fixture = Fixture::new();
    let created = Wallet::create(&fixture.path, 3).unwrap();
    let head = created.head();
    assert_eq!(created.slots(), 3);
    drop(created);

    let pristine = fs::read(&fixture.path).unwrap();
    assert_eq!(&pristine[..8], b"KOAWLT01");
    assert_eq!(pristine[8..12], 3u32.to_le_bytes());
    // Nothing but the header, the guard table and one record per key.
    assert_eq!(pristine.len() as u64, record_offset(3, 4));
    assert_eq!(pristine[(HEADER + 64) as usize..(HEADER + 96) as usize], head);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&fixture.path).unwrap().permissions().mode() & 0o777, 0o600);
    }

    let mut wallet = Wallet::open(&fixture.path).unwrap();
    assert_eq!((wallet.head(), wallet.slots()), (head, 3));
    assert_eq!(wallet.status(None).unwrap(), SlotStatus { slot: 3, bound: false, terminal: false });
    // Every guard of the chain has a free key, down to the last.
    let second = wallet.previous(head, None).unwrap();
    let last = wallet.previous(second, None).unwrap();
    assert_eq!(wallet.status(Some(second)).unwrap(), SlotStatus { slot: 2, bound: false, terminal: false });
    assert_eq!(wallet.status(Some(last)).unwrap(), SlotStatus { slot: 1, bound: false, terminal: true });
    refused(wallet.status(Some([0x99; 32])), NO_KEY);
    refused(wallet.previous([0x99; 32], None), NO_KEY);
    drop(wallet);

    // Creation never overwrites, and opening changes nothing.
    assert!(Wallet::create(&fixture.path, 3).is_err());
    assert!(Wallet::create_with_master(&fixture.path, 3, MASTER).is_err());
    assert_eq!(fs::read(&fixture.path).unwrap(), pristine);
    // A chain has between one key and the format's bound.
    assert!(Wallet::create(&Fixture::new().path, 0).is_err());
    assert!(Wallet::create(&Fixture::new().path, MAX_SLOTS + 1).is_err());
    assert!(Wallet::open(&Fixture::new().path).is_err());
}

#[test]
fn one_signer_holds_the_file_at_a_time() {
    let (fixture, ..) = funded(2);
    let held = Wallet::open(&fixture.path).unwrap();
    refused(Wallet::try_open(&fixture.path), LOCKED);
    // The lock is the operating system's, on the file. Any other handle
    // meets it.
    let other = OpenOptions::new().read(true).write(true).open(&fixture.path).unwrap();
    assert!(matches!(other.try_lock(), Err(TryLockError::WouldBlock)));
    // It is held for as long as the wallet value lives, and no longer.
    drop(held);
    other.try_lock().unwrap();
    refused(Wallet::try_open(&fixture.path), LOCKED);
    drop(other);
    Wallet::try_open(&fixture.path).unwrap();

    // A newly created wallet holds it too.
    let fresh = Fixture::new();
    let created = Wallet::create(&fresh.path, 1).unwrap();
    refused(Wallet::try_open(&fresh.path), LOCKED);
    drop(created);
    Wallet::try_open(&fresh.path).unwrap();
}

#[test]
fn the_chain_is_upstreams_and_each_key_comes_from_the_master_by_slot() {
    let (fixture, kit, _, signer, plan, _) = funded_from_master(3);
    let mut wallet = Wallet::open(&fixture.path).unwrap();

    // One seed per slot, under this protocol's own domain.
    let seeds: Vec<Word> = (1..=3).map(|slot| slot_seed(&MASTER, slot)).collect();
    assert!(seeds[0] != seeds[1] && seeds[1] != seeds[2] && seeds[0] != seeds[2]);
    for domain in [&b"KOC1/wallet/slot"[..], b"KOC2/wallet/slot", b"KSA3/wallet/slot"] {
        assert_ne!(keyed(&MASTER, domain, &[&3u32.to_le_bytes()]), seeds[2]);
    }
    // kaspa-ots-chain's chain, built as tests/common's `Chain` builds it:
    // the last key commits to a zero predecessor, every other key to the
    // guard that follows it. Slot 3 signs first.
    let mut guards = Vec::new();
    let mut guard = [0; 32];
    for seed in &seeds {
        guard = link(guard, SigningKey::from_seed(*seed).public_key());
        guards.push(guard);
    }
    assert_eq!(wallet.head(), guards[2]);
    assert_eq!(signer.state.guard, guards[2]);
    assert_eq!(wallet.previous(guards[2], None).unwrap(), guards[1]);
    assert_eq!(wallet.previous(guards[1], None).unwrap(), guards[0]);
    assert_eq!(plan.previous, guards[1]);

    // The journal's signature is the one that slot's key gives with no
    // journal, and the script takes it.
    let released = wallet.authorize(&kit, &plan).unwrap();
    assert_eq!(released.signature, slot_key(&MASTER, 3).sign_v2(&plan.message(&kit).unwrap().bytes().unwrap()));
    execute(&released.transaction, &plan.entries()).unwrap();

    // The same master gives the same chain again. Another master gives
    // another.
    let twin = Fixture::new();
    assert_eq!(Wallet::create_with_master(&twin.path, 3, MASTER).unwrap().head(), guards[2]);
    let other = Fixture::new();
    assert_ne!(Wallet::create_with_master(&other.path, 3, [0xa8; 32]).unwrap().head(), guards[2]);
}

#[test]
fn journals_derive_independent_keys() {
    let left = Fixture::new();
    let right = Fixture::new();
    let a = Wallet::create(&left.path, 3).unwrap();
    let b = Wallet::create(&right.path, 3).unwrap();
    assert_ne!(a.head(), b.head());
    assert_eq!((a.slots(), b.slots()), (3, 3));
    drop((a, b));
    assert_ne!(peek(&left.path, 12, 32), peek(&right.path, 12, 32));
}

// ---------------------------------------------------------------------------
// One message per key.
// ---------------------------------------------------------------------------

#[test]
fn authorize_signs_a_spend_the_scripts_accept_and_a_retry_returns_the_same_signature() {
    let (fixture, kit, _, signer, plan, _) = funded(3);
    let first = Wallet::open(&fixture.path).unwrap().authorize(&kit, &plan).unwrap();
    execute(&first.transaction, &plan.entries()).unwrap();
    Measurement::take(&first.transaction, &plan.entries()).unwrap().check_relay_fee().unwrap();
    // The account, the controller and the asset.
    assert_eq!(first.transaction.inputs.len(), 3);

    // A new process, the same plan.
    let mut wallet = Wallet::open(&fixture.path).unwrap();
    let again = wallet.authorize(&kit, &plan).unwrap();
    assert_eq!(again.signature, first.signature);
    assert_eq!(again.transaction.id(), first.transaction.id());
    // The account's witness and the controller's, which holds the
    // signature.
    for index in [AT_ACCOUNT, AT_OTS_CONTROLLER] {
        assert_eq!(again.transaction.inputs[index].signature_script, first.transaction.inputs[index].signature_script);
    }
    // One key went into it. The next is untouched.
    assert_eq!(wallet.status(Some(signer.state.guard)).unwrap(), SlotStatus { slot: 3, bound: true, terminal: false });
    assert_eq!(wallet.status(Some(plan.previous)).unwrap(), SlotStatus { slot: 2, bound: false, terminal: false });
}

#[test]
fn a_bound_key_refuses_every_other_message() {
    let (fixture, kit, _, signer, plan, other) = funded(3);
    let mut wallet = Wallet::open(&fixture.path).unwrap();
    let first = wallet.authorize(&kit, &plan).unwrap();

    refused(wallet.authorize(&kit, &other), BOUND);
    // Smaller differences are still differences.
    let mut cheaper = plan.clone();
    cheaper.outputs[0].value -= 1;
    refused(wallet.authorize(&kit, &cheaper), BOUND);
    let mut later = plan.clone();
    later.lock_time = 1;
    refused(wallet.authorize(&kit, &later), BOUND);
    // The low-level signer applies the same rule, whichever field differs:
    // the effects, the account or the controller.
    let message = plan.message(&kit).unwrap();
    let mut effects = message;
    effects.effects[0] ^= 1;
    let mut account = message;
    account.account_id[0] ^= 1;
    let mut elsewhere = message;
    elsewhere.controller_id[0] ^= 1;
    for changed in [effects, account, elsewhere] {
        refused(wallet.sign(&changed, b""), BOUND);
    }
    assert_eq!(wallet.sign(&message, b"").unwrap(), first.signature);

    // The refusal survives a restart, and the original remains reproducible.
    drop(wallet);
    let mut wallet = Wallet::open(&fixture.path).unwrap();
    refused(wallet.authorize(&kit, &other), BOUND);
    refused(wallet.sign(&effects, b""), BOUND);
    assert_eq!(wallet.authorize(&kit, &plan).unwrap().signature, first.signature);
    assert!(wallet.status(Some(signer.state.guard)).unwrap().bound);
}

#[test]
fn a_spend_that_cannot_be_valid_leaves_the_key_free() {
    let (fixture, kit, account, signer, plan, _) = funded(3);
    let mut wallet = Wallet::open(&fixture.path).unwrap();
    let state = signer.state;
    let guard = Some(state.guard);

    // Outputs exceed inputs.
    let mut overspend = plan.clone();
    overspend.outputs[0].value = 11 * KAS;
    refused(wallet.authorize(&kit, &overspend), "outputs exceed inputs");
    // A fee below the default relay floor.
    let mut stingy = plan.clone();
    stingy.outputs[0].value = 10 * KAS - 1;
    refused(wallet.authorize(&kit, &stingy), "relay floor");
    // An input that is not an asset of this account: an ordinary coin, and
    // an asset of another account.
    let mut foreign = plan.clone();
    foreign.assets.push(ordinary_coin(0x7b, KAS));
    refused(wallet.authorize(&kit, &foreign), "not an unbound asset of this account");
    // A second account, whose controller holds the same guard.
    let (twin_account, twin) = open_account(&kit, 0x7c, state.guard);
    let mut theirs = plan.clone();
    theirs.assets.push(deposit(&kit, twin_account.id, 0x7e, 10 * KAS));
    refused(wallet.authorize(&kit, &theirs), "not an unbound asset of this account");
    // More inputs than the script's loops reach.
    let mut crowded = plan.clone();
    crowded.assets = (0..bounds().inputs as u8).map(|tag| deposit(&kit, account.id, 0x90 + tag, KAS)).collect();
    refused(wallet.authorize(&kit, &crowded), "exceed the script bound");
    // An account or a controller that is not what the plan says it is.
    let mut misdescribed = plan.clone();
    misdescribed.account.state.controller = [0x55; 32];
    refused(wallet.authorize(&kit, &misdescribed), "account UTXO does not hold");
    let mut misdescribed = plan.clone();
    misdescribed.signer.id = account.id;
    refused(wallet.authorize(&kit, &misdescribed), "one-time-signature controller UTXO does not carry");
    // A controller said to hold a guard its output does not hold: the next
    // of this chain, or one the wallet has never seen.
    for claimed in [plan.previous, [0x55; 32]] {
        let mut misdescribed = plan.clone();
        misdescribed.signer.state.guard = claimed;
        refused(wallet.authorize(&kit, &misdescribed), "one-time-signature controller UTXO does not hold");
    }
    // A controller on this wallet's chain that the account does not name,
    // and an account that names another controller.
    let mut unnamed = plan.clone();
    unnamed.signer = twin.clone();
    refused_as(wallet.authorize(&kit, &unnamed), "the account does not name this controller");
    let mut misnamed = plan.clone();
    misnamed.account = twin_account.clone();
    refused_as(wallet.authorize(&kit, &misnamed), "the account does not name this controller");
    // A controller on a chain this wallet does not hold.
    let chain = Chain::new(0x30, 2);
    let (not_ours, their_signer) = open_account(&kit, 0x7f, chain.head());
    let foreign_chain =
        spend(&not_ours, &their_signer, chain.after(0), vec![deposit(&kit, not_ours.id, 0x8f, 10 * KAS)], plan.outputs.clone());
    foreign_chain.message(&kit).unwrap();
    refused(wallet.authorize(&kit, &foreign_chain), NO_KEY);
    // A successor the chain does not allow: the guard it already holds,
    // zero, a later guard of its own, or a guard from elsewhere.
    let later = wallet.previous(plan.previous, None).unwrap();
    for (previous, reason) in
        [(state.guard, "cannot stay in place"), ([0; 32], "nonzero guard"), (later, NOT_NEXT), ([0x44; 32], NOT_NEXT)]
    {
        let mut skipped = plan.clone();
        skipped.previous = previous;
        refused(wallet.authorize(&kit, &skipped), reason);
    }

    // None of that consumed the key.
    assert!(!wallet.status(guard).unwrap().bound);
    assert!(wallet.pending(state.guard).unwrap().is_none());
    assert_eq!(fs::metadata(&fixture.path).unwrap().len(), record_offset(3, 4));
    wallet.authorize(&kit, &plan).unwrap();
    assert_eq!(wallet.status(guard).unwrap(), SlotStatus { slot: 3, bound: true, terminal: false });
}

/// The script with one byte of its message tag changed: a script that
/// expects another message than this crate signs.
fn odd_script() -> &'static Scripts {
    const TAG: &str = "byte[](\"KOA1/spend\")";
    static BUILT: OnceLock<(tempfile::TempDir, Scripts)> = OnceLock::new();
    &BUILT
        .get_or_init(|| {
            let directory = tempfile::tempdir().unwrap();
            let odd = Scripts::compile_edited(directory.path(), |name, source| {
                if name != "ots_controller.ag" {
                    return Ok(source);
                }
                assert_eq!(source.matches(TAG).count(), 1, "`{TAG}` must occur exactly once");
                Ok(source.replace(TAG, "byte[](\"KOA1/spenx\")"))
            })
            .unwrap();
            (directory, odd)
        })
        .1
}

#[test]
fn a_spend_the_script_would_refuse_is_never_released() {
    // The wallet and the controller's script must agree on the message.
    // Here they do not. Every check a wallet can make from the outside
    // passes. Only running the transaction shows it, and the wallet runs
    // it before it binds the key.
    let kit = odd_script().kit(framework(), &[]).unwrap();
    let fixture = Fixture::new();
    let mut wallet = Wallet::create(&fixture.path, 3).unwrap();
    let (account, signer) = open_account(&kit, 0x71, wallet.head());
    let asset = deposit(&kit, account.id, 0x72, 10 * KAS);
    let previous = wallet.previous(wallet.head(), None).unwrap();
    let plan = spend(&account, &signer, previous, vec![asset], vec![pay(10 * KAS - FEE)]);
    plan.message(&kit).unwrap().bytes().unwrap();

    // The account passes, and then the controller does not.
    refused(wallet.authorize(&kit, &plan), "input 1 script failed");
    assert!(!wallet.status(None).unwrap().bound);
    assert!(wallet.pending(wallet.head()).unwrap().is_none());
    assert_eq!(fs::metadata(&fixture.path).unwrap().len(), record_offset(3, 4));
}

#[test]
fn keys_sign_in_chain_order_and_the_journal_follows_the_controllers_guard() {
    let fixture = Fixture::new();
    let kit = kit();
    let mut wallet = Wallet::create(&fixture.path, 3).unwrap();
    let second = wallet.previous(wallet.head(), None).unwrap();
    let last = wallet.previous(second, None).unwrap();
    let guards = [wallet.head(), second, last];
    let (mut account, mut signer) = open_account(&kit, 0x71, wallet.head());

    // The chain's second guard comes to exist on the controller through
    // the first key's signature alone. A spend that presents it before
    // then describes some other output: here a second controller that was
    // opened with it. The journal does not sign ahead.
    let (early_account, early) = open_account(&kit, 0x7c, second);
    let ahead = spend(&early_account, &early, last, vec![deposit(&kit, early_account.id, 0x7e, 10 * KAS)], vec![pay(10 * KAS - FEE)]);
    let ahead_message = ahead.message(&kit).unwrap();
    refused(wallet.authorize(&kit, &ahead), TOO_EARLY);
    refused(wallet.sign(&ahead_message, b""), TOO_EARLY);
    assert!(!wallet.status(Some(second)).unwrap().bound);

    for (step, slot) in [(0usize, 3u32), (1, 2)] {
        let guard = signer.state.guard;
        assert_eq!(guard, guards[step]);
        assert_eq!(wallet.status(Some(guard)).unwrap(), SlotStatus { slot, bound: false, terminal: false });
        let asset = deposit(&kit, account.id, 0x80 + step as u8, 10 * KAS);
        let previous = wallet.previous(guard, None).unwrap();
        let plan = spend(&account, &signer, previous, vec![asset], vec![pay(10 * KAS - FEE)]);
        let released = wallet.authorize(&kit, &plan).unwrap();
        execute(&released.transaction, &plan.entries()).unwrap();
        (account, signer) = plan.successors(&released.transaction).unwrap();
        // The controller is one key on, and so is the journal, in every
        // later process.
        assert_eq!(signer.state, OtsState { guard: guards[step + 1] });
        drop(wallet);
        wallet = Wallet::open(&fixture.path).unwrap();
        assert!(wallet.status(Some(guard)).unwrap().bound);
        assert!(!wallet.status(Some(signer.state.guard)).unwrap().bound);
    }
    assert_eq!(wallet.status(Some(signer.state.guard)).unwrap(), SlotStatus { slot: 1, bound: false, terminal: true });

    // One chain behind two controllers signs for one of them. The second
    // key went to the first controller, so the other one has none.
    refused(wallet.authorize(&kit, &ahead), BOUND);
    refused(wallet.sign(&ahead_message, b""), BOUND);
}

// ---------------------------------------------------------------------------
// The last key, and what no key does.
// ---------------------------------------------------------------------------

#[test]
fn the_last_key_installs_the_head_of_a_fresh_chain_and_no_other_key_can() {
    let (fixture, kit, .., plan, _) = funded_from_master(2);
    let mut wallet = Wallet::open(&fixture.path).unwrap();
    let fresh = Fixture::new();
    let mut fresh_wallet = Wallet::create(&fresh.path, 3).unwrap();
    let head = wallet.head();

    // A key that is not the last one stays on its chain.
    refused(wallet.previous(head, Some(fresh_wallet.head())), "only the last key of a chain can install a replacement");
    let mut early = plan.clone();
    early.previous = fresh_wallet.head();
    refused(wallet.authorize(&kit, &early), NOT_NEXT);
    assert!(!wallet.status(None).unwrap().bound);
    // The script says the same to a signer with no journal: the key's
    // guard commits to the guard that follows it.
    let layout = Raw::honest(&kit, &early);
    let unjournaled = layout.owner_signed(&kit, slot_key(&MASTER, 2));
    refused_only_by(&unjournaled, &layout.entries(), AT_OTS_CONTROLLER);

    let released = wallet.authorize(&kit, &plan).unwrap();
    let (account, signer) = plan.successors(&released.transaction).unwrap();
    let guard = signer.state.guard;
    assert_eq!(wallet.status(Some(guard)).unwrap(), SlotStatus { slot: 1, bound: false, terminal: true });

    // The last key has no next guard. It installs one from outside, and
    // never one of this wallet's own: that would ask a key to sign twice.
    refused(wallet.previous(guard, None), "the last key of a chain must install a replacement");
    for own in [[0; 32], head, guard] {
        refused(wallet.previous(guard, Some(own)), NOT_NEW);
    }
    let asset = deposit(&kit, account.id, 0x73, 10 * KAS);
    let reinstall = spend(&account, &signer, head, vec![asset.clone()], vec![pay(10 * KAS - FEE)]);
    refused(wallet.authorize(&kit, &reinstall), NOT_NEW);
    refused(wallet.sign(&reinstall.message(&kit).unwrap(), b""), NOT_NEW);
    assert!(!wallet.status(Some(guard)).unwrap().bound);

    let previous = wallet.previous(guard, Some(fresh_wallet.head())).unwrap();
    assert_eq!(previous, fresh_wallet.head());
    let rollover = spend(&account, &signer, previous, vec![asset], vec![pay(10 * KAS - FEE)]);
    let released = wallet.authorize(&kit, &rollover).unwrap();
    execute(&released.transaction, &rollover.entries()).unwrap();
    let (rolled_account, rolled) = rollover.successors(&released.transaction).unwrap();
    // The controller is the same output with another guard. The account
    // is as it was: it names the controller by covenant ID, and no ID
    // changed.
    assert_eq!((rolled.id, rolled.state), (signer.id, OtsState { guard: fresh_wallet.head() }));
    assert_eq!((rolled_account.id, rolled_account.state), (account.id, account.state));
    // A rollover is one message like any other: another head is refused.
    let mut elsewhere = rollover.clone();
    elsewhere.previous = [0x44; 32];
    refused(wallet.authorize(&kit, &elsewhere), BOUND);

    // The old wallet has nothing left to sign with. The fresh one continues.
    refused(wallet.status(Some(rolled.state.guard)), NO_KEY);
    let asset = deposit(&kit, rolled_account.id, 0x74, 10 * KAS);
    let previous = fresh_wallet.previous(rolled.state.guard, None).unwrap();
    let onward = spend(&rolled_account, &rolled, previous, vec![asset], vec![pay(10 * KAS - FEE)]);
    let released = fresh_wallet.authorize(&kit, &onward).unwrap();
    execute(&released.transaction, &onward.entries()).unwrap();
}

#[test]
fn a_key_of_the_chain_can_move_the_account() {
    // An account that names this controller directly belongs to its key
    // chain altogether: the signature covers the account's successor, and
    // nothing else has a say. So a plan has a word for where the account
    // goes, `next_controller`, and `authorize` signs a move like any other
    // spend.
    //
    // Behind a recoverable controller (kaa-controller-recoverable) that
    // is not so: its spend path returns the account as it was, and no key
    // of the chain moves the account. That package tests it.
    let (fixture, kit, account, signer, stays, _) = funded(3);
    let mut wallet = Wallet::open(&fixture.path).unwrap();
    let guard = signer.state.guard;
    // Where the account goes: a controller opened with the head of another
    // journal.
    let other = Fixture::new();
    let target = open_ots_controller(&kit, 0x7c, Wallet::create(&other.path, 2).unwrap().head());

    // A plan that names a controller for the account to go to is read as
    // it was written. It is not taken for the plan that leaves the account
    // where it is: it is another message.
    let moving = Spend { next_controller: Some(target.id), ..stays.clone() };
    let read: Spend = serde_json::from_value(serde_json::to_value(&moving).unwrap()).unwrap();
    assert_eq!(read, moving);
    assert_ne!(read, stays);
    let message = moving.message(&kit).unwrap();
    assert_ne!(message, stays.message(&kit).unwrap());
    // It is the same payment with one change: the account's successor
    // names the other controller.
    let honest = Raw::honest(&kit, &stays);
    let mut layout = honest.clone();
    layout.next_controller = target.id.as_bytes();
    layout.outputs[AT_ACCOUNT].script_public_key = kit.account_script(&AccountState::naming(target.id)).unwrap();
    assert_eq!(message, SpendMessage { effects: layout.commitment(), ..stays.message(&kit).unwrap() });
    assert_eq!(layout.message(), message.bytes().unwrap());

    // The journal signs it, and every script takes it. The account goes.
    let released = wallet.authorize(&kit, &moving).unwrap();
    execute(&released.transaction, &moving.entries()).unwrap();
    assert_accepted(&layout.build(&kit, &released.signature), &layout.entries());
    let (moved, left_behind) = moving.successors(&released.transaction).unwrap();
    assert_eq!((moved.id, moved.state), (account.id, AccountState::naming(target.id)));
    // With the account's successor put back as it was, the controller
    // refuses: the key signed the other transaction.
    refused_only_by(&honest.build(&kit, &released.signature), &honest.entries(), AT_OTS_CONTROLLER);

    // The key is bound to the move as to any other message. The low-level
    // signer gives the same signature again, the stored plan is the move,
    // and the payment that leaves the account where it is would have
    // needed the key.
    assert_eq!(wallet.status(Some(guard)).unwrap(), SlotStatus { slot: 3, bound: true, terminal: false });
    assert_eq!(wallet.sign(&message, b"").unwrap(), released.signature);
    let stored: Spend = serde_json::from_slice(&wallet.pending(guard).unwrap().unwrap()).unwrap();
    assert_eq!(stored, moving);
    refused(wallet.authorize(&kit, &stays), BOUND);

    // The chain has keys left and no account any more. The journal does
    // not use one up for the account it gave away.
    let next = left_behind.state.guard;
    let asset = deposit(&kit, moved.id, 0x73, 10 * KAS);
    let late = spend(&moved, &left_behind, wallet.previous(next, None).unwrap(), vec![asset], vec![pay(10 * KAS - FEE)]);
    refused_as(wallet.authorize(&kit, &late), "the account does not name this controller");
    assert_eq!(wallet.status(Some(next)).unwrap(), SlotStatus { slot: 2, bound: false, terminal: false });
}

#[test]
fn a_spend_pays_its_own_fee_and_nobody_raises_it_afterwards() {
    let (fixture, kit, _, signer, plan, _) = funded(3);
    let mut wallet = Wallet::open(&fixture.path).unwrap();
    let guard = signer.state.guard;
    // The account gives up exactly what it pays, and no fee. That is a
    // transaction no node relays, and the signature would cover all of
    // it, so nobody could add a fee afterwards. The key stays free.
    let mut feeless = plan.clone();
    feeless.outputs[0].value = 10 * KAS;
    refused(wallet.authorize(&kit, &feeless), "relay floor");
    assert!(!wallet.status(None).unwrap().bound);
    // A plan flagged for somebody else to pay its fee is refused when it
    // is read. It is not taken for a complete spend.
    let mut flagged = serde_json::to_value(&feeless).unwrap();
    flagged.as_object_mut().unwrap().insert("sponsored".into(), true.into());
    refused(serde_json::from_value::<Spend>(flagged), "unknown field `sponsored`");

    // With a fee of its own the spend is released, for one key.
    let first = wallet.authorize(&kit, &plan).unwrap();
    execute(&first.transaction, &plan.entries()).unwrap();
    assert!(wallet.status(None).unwrap().bound);
    let size = fs::metadata(&fixture.path).unwrap().len();

    // Somebody else who adds a coin of their own to raise the fee makes
    // another transaction. The signature covers every input, so the
    // controller refuses it.
    let mut layout = Raw::honest(&kit, &plan);
    assert_accepted(&layout.build(&kit, &first.signature), &layout.entries());
    layout.extras.push(Extra::ordinary(ordinary_coin(0xa1, FEE)));
    refused_only_by(&layout.build(&kit, &first.signature), &layout.entries(), AT_OTS_CONTROLLER);
    // The owner does not raise it by signing again either: the same
    // payment with a higher fee is another message.
    let mut dearer = plan.clone();
    dearer.outputs[0].value -= FEE;
    refused(wallet.authorize(&kit, &dearer), BOUND);

    // The journal holds what it held: one bound key, the next one free,
    // and the spend as stored.
    assert_eq!(fs::metadata(&fixture.path).unwrap().len(), size);
    assert_eq!(wallet.authorize(&kit, &plan).unwrap().signature, first.signature);
    assert_eq!(wallet.status(Some(guard)).unwrap(), SlotStatus { slot: 3, bound: true, terminal: false });
    assert!(!wallet.status(Some(plan.previous)).unwrap().bound);
    let stored: Spend = serde_json::from_slice(&wallet.pending(guard).unwrap().unwrap()).unwrap();
    assert_eq!(stored, plan);
}

// ---------------------------------------------------------------------------
// Crashes.
// ---------------------------------------------------------------------------

#[test]
fn an_interrupted_payment_is_rebuilt_from_the_stored_plan() {
    let (fixture, kit, _, signer, plan, other) = funded(3);
    let guard = signer.state.guard;
    let released = Wallet::open(&fixture.path).unwrap().authorize(&kit, &plan).unwrap();
    // The process dies here: the transaction was never broadcast and the
    // caller's copy of the plan is gone.

    let mut wallet = Wallet::open(&fixture.path).unwrap();
    let stored = wallet.pending(guard).unwrap().expect("a bound key has a stored plan");
    let recovered: Spend = serde_json::from_slice(&stored).unwrap();
    assert_eq!(recovered, plan);
    let rebuilt = wallet.authorize(&kit, &recovered).unwrap();
    assert_eq!(rebuilt.transaction.id(), released.transaction.id());
    assert_eq!(rebuilt.signature, released.signature);
    refused(wallet.authorize(&kit, &other), BOUND);
    // Keys further down the chain are untouched.
    assert!(!wallet.status(Some(plan.previous)).unwrap().bound);
    assert!(wallet.pending(plan.previous).unwrap().is_none());
}

#[test]
fn a_crash_after_the_reservation_resumes_with_the_same_spend_and_no_other() {
    // The file as a process leaves it that died with the reservation
    // synced and the signature not yet out: the plan and its tag at the
    // end, and a record that binds the head's key to the message. Written
    // here byte by byte from the layout, with no call to the journal.
    let (fixture, kit, _, signer, plan, other) = funded_from_master(2);
    let message = plan.message(&kit).unwrap().bytes().unwrap();
    let stored_plan = serde_json::to_vec(&plan).unwrap();
    let slot = 2u32;
    let plan_offset = record_offset(2, 3);
    assert_eq!(fs::metadata(&fixture.path).unwrap().len(), plan_offset);
    let mut record = vec![1];
    record.extend_from_slice(&message);
    record.extend_from_slice(&plan_offset.to_le_bytes());
    record.extend_from_slice(&(stored_plan.len() as u32).to_le_bytes());
    let tag = keyed(&MASTER, b"KOA1/wallet/record", &[&slot.to_le_bytes(), &record]);
    record.extend_from_slice(&tag);
    assert_eq!(record.len() as u64, RECORD);
    let mut appended = stored_plan.clone();
    appended.extend_from_slice(&keyed(&MASTER, b"KOA1/wallet/plan", &[&slot.to_le_bytes(), &stored_plan]));
    poke(&fixture.path, plan_offset, &appended);
    poke(&fixture.path, record_offset(2, 2), &record);

    // The next process finds the key bound and the plan beside it.
    let mut wallet = Wallet::open(&fixture.path).unwrap();
    assert_eq!(wallet.status(None).unwrap(), SlotStatus { slot: 2, bound: true, terminal: false });
    let recovered: Spend = serde_json::from_slice(&wallet.pending(signer.state.guard).unwrap().unwrap()).unwrap();
    assert_eq!(recovered, plan);
    // Nothing else will ever be signed with it.
    refused(wallet.authorize(&kit, &other), BOUND);
    refused(wallet.sign(&other.message(&kit).unwrap(), b""), BOUND);
    // The spend it was reserved for is, and with the signature the dead
    // process would have released.
    let resumed = wallet.authorize(&kit, &recovered).unwrap();
    assert_eq!(resumed.signature, slot_key(&MASTER, 2).sign_v2(&message));
    execute(&resumed.transaction, &plan.entries()).unwrap();
    // Resuming wrote nothing new.
    assert_eq!(fs::metadata(&fixture.path).unwrap().len(), plan_offset + appended.len() as u64);
    assert_eq!(peek(&fixture.path, record_offset(2, 2), RECORD), record);
}

#[test]
fn a_crash_between_the_plan_and_the_reservation_leaves_the_key_free() {
    let (fixture, kit, _, signer, plan, other) = funded(3);
    let guard = signer.state.guard;
    // The plan is appended and synced before the record is written. Stop
    // there: the file has grown but no record points at the new bytes.
    let mut file = OpenOptions::new().append(true).open(&fixture.path).unwrap();
    file.write_all(&serde_json::to_vec(&other).unwrap()).unwrap();
    file.write_all(&[0xab; 20]).unwrap();
    file.sync_all().unwrap();
    drop(file);

    let mut wallet = Wallet::open(&fixture.path).unwrap();
    assert!(!wallet.status(None).unwrap().bound);
    assert!(wallet.pending(guard).unwrap().is_none());
    // No signature was released, so the owner may still choose either spend.
    let chosen = wallet.authorize(&kit, &plan).unwrap();
    execute(&chosen.transaction, &plan.entries()).unwrap();
    let stored: Spend = serde_json::from_slice(&wallet.pending(guard).unwrap().unwrap()).unwrap();
    assert_eq!(stored, plan);
    refused(wallet.authorize(&kit, &other), BOUND);
}

#[test]
fn two_processes_racing_for_one_key_release_one_message() {
    let (fixture, kit, .., plan, other) = funded(2);
    let race = |spend: &Spend| Wallet::open(&fixture.path).unwrap().authorize(&common::kit(), spend).ok().map(|a| a.signature);
    let (left, right) = std::thread::scope(|scope| {
        let left = scope.spawn(|| race(&plan));
        let right = scope.spawn(|| race(&other));
        (left.join().unwrap(), right.join().unwrap())
    });
    assert!(left.is_some() != right.is_some(), "exactly one message may be released");
    let (winner, loser) = if left.is_some() { (&plan, &other) } else { (&other, &plan) };
    let mut wallet = Wallet::open(&fixture.path).unwrap();
    assert_eq!(Some(wallet.authorize(&kit, winner).unwrap().signature), left.or(right));
    refused(wallet.authorize(&kit, loser), BOUND);
}

// ---------------------------------------------------------------------------
// Damage.
// ---------------------------------------------------------------------------

#[test]
fn a_damaged_reservation_never_releases_a_signature() {
    for (slots, damaged_slot) in [(3u64, 3u64), (3, 2)] {
        // Damage a free record, as a torn first write could.
        let (fixture, kit, _, signer, plan, _) = funded(slots as u32);
        flip(&fixture.path, SeekFrom::Start(record_offset(slots, damaged_slot) + 40));
        let mut wallet = Wallet::open(&fixture.path).unwrap();
        if damaged_slot == slots {
            refused(wallet.authorize(&kit, &plan), DAMAGED);
            refused(wallet.status(None), DAMAGED);
            refused(wallet.pending(signer.state.guard), DAMAGED);
            refused(wallet.sign(&plan.message(&kit).unwrap(), b""), DAMAGED);
        } else {
            // An undamaged head still signs. The chain stops at the damage.
            let released = wallet.authorize(&kit, &plan).unwrap();
            let (account, signer) = plan.successors(&released.transaction).unwrap();
            refused(wallet.status(Some(signer.state.guard)), DAMAGED);
            let previous = wallet.previous(signer.state.guard, None).unwrap();
            let next = spend(&account, &signer, previous, vec![deposit(&kit, account.id, 0x73, 10 * KAS)], plan.outputs.clone());
            refused(wallet.authorize(&kit, &next), DAMAGED);
            refused(wallet.sign(&next.message(&kit).unwrap(), b""), DAMAGED);
        }
    }

    // Damage a bound record in each of its fields: the state byte, the
    // message, the plan reference, the tag.
    let fields = [0, 1, 100, MESSAGE, MESSAGE + 1, MESSAGE + 8, MESSAGE + 9, MESSAGE + 12, MESSAGE + 13, RECORD - 1];
    for position in fields {
        let (fixture, kit, .., plan, other) = funded(2);
        Wallet::open(&fixture.path).unwrap().authorize(&kit, &plan).unwrap();
        flip(&fixture.path, SeekFrom::Start(record_offset(2, 2) + position));
        let mut wallet = Wallet::open(&fixture.path).unwrap();
        // Neither the original nor any other spend. A flipped state byte
        // must not turn a used key back into a free one.
        for spend in [&plan, &other] {
            let error = wallet.authorize(&kit, spend).err().unwrap().to_string();
            assert!(error.contains(DAMAGED), "byte {position}: {error}");
            let error = wallet.sign(&spend.message(&kit).unwrap(), b"").err().unwrap().to_string();
            assert!(error.contains(DAMAGED), "byte {position}: {error}");
        }
        refused(wallet.status(None), DAMAGED);
        // The key after it stays out of reach too: nothing shows that the
        // damaged one ever signed.
        let onward = SpendMessage { guard: plan.previous, previous: [0x44; 32], ..plan.message(&kit).unwrap() };
        refused(wallet.sign(&onward, b""), DAMAGED);
    }

    // The state byte is under the tag. A bound record relabelled as free,
    // or as anything else, releases nothing.
    for state in [0u8, 2, 0xff] {
        let (fixture, kit, .., plan, other) = funded(2);
        Wallet::open(&fixture.path).unwrap().authorize(&kit, &plan).unwrap();
        poke(&fixture.path, record_offset(2, 2), &[state]);
        let mut wallet = Wallet::open(&fixture.path).unwrap();
        refused(wallet.status(None), DAMAGED);
        refused(wallet.authorize(&kit, &plan), DAMAGED);
        refused(wallet.authorize(&kit, &other), DAMAGED);
        refused(wallet.sign(&plan.message(&kit).unwrap(), b""), DAMAGED);
    }

    // A record whose write was cut short: the first bytes of the new
    // record over the old one, or a new record that lost its tail.
    for written in [1u64, 100, 1 + MESSAGE, RECORD - 32, RECORD - 1] {
        let (fixture, kit, .., plan, other) = funded(2);
        let free = peek(&fixture.path, record_offset(2, 2), RECORD);
        Wallet::open(&fixture.path).unwrap().authorize(&kit, &plan).unwrap();
        let bound = peek(&fixture.path, record_offset(2, 2), RECORD);
        let mut torn = free.clone();
        torn[..written as usize].copy_from_slice(&bound[..written as usize]);
        poke(&fixture.path, record_offset(2, 2), &torn);
        let mut wallet = Wallet::open(&fixture.path).unwrap();
        for spend in [&plan, &other] {
            let error = wallet.authorize(&kit, spend).err().unwrap().to_string();
            assert!(error.contains(DAMAGED), "{written} bytes written: {error}");
        }
    }
}

#[test]
fn a_record_from_another_journal_or_another_slot_does_not_verify() {
    // Two journals with the same number of keys, the head key of each
    // bound to a spend.
    let (ours, kit, .., plan, other) = funded(2);
    let (theirs, .., their_plan, _) = funded(2);
    let pristine = fs::read(&ours.path).unwrap();
    Wallet::open(&ours.path).unwrap().authorize(&kit, &plan).unwrap();
    Wallet::open(&theirs.path).unwrap().authorize(&kit, &their_plan).unwrap();
    let our_record = peek(&ours.path, record_offset(2, 2), RECORD);
    let their_record = peek(&theirs.path, record_offset(2, 2), RECORD);
    let their_free = peek(&theirs.path, record_offset(2, 1), RECORD);

    // Their bound record in our file, over a bound slot or a free one.
    // The tag is keyed with the master of the file it was written in.
    for start in [fs::read(&ours.path).unwrap(), pristine.clone()] {
        fs::write(&ours.path, &start).unwrap();
        poke(&ours.path, record_offset(2, 2), &their_record);
        let mut wallet = Wallet::open(&ours.path).unwrap();
        refused(wallet.status(None), DAMAGED);
        for spend in [&plan, &other] {
            refused(wallet.authorize(&kit, spend), DAMAGED);
        }
        // Nor does it bring their chain with it.
        refused(wallet.authorize(&kit, &their_plan), NO_KEY);
    }
    // Their free record does not free our bound key.
    fs::write(&ours.path, &pristine).unwrap();
    Wallet::open(&ours.path).unwrap().authorize(&kit, &plan).unwrap();
    poke(&ours.path, record_offset(2, 2), &their_free);
    refused(Wallet::open(&ours.path).unwrap().authorize(&kit, &other), DAMAGED);

    // Our own bound record moved to another slot. The tag covers the slot.
    poke(&ours.path, record_offset(2, 2), &our_record);
    poke(&ours.path, record_offset(2, 1), &our_record);
    let mut wallet = Wallet::open(&ours.path).unwrap();
    assert!(wallet.status(None).unwrap().bound);
    refused(wallet.status(Some(plan.previous)), DAMAGED);
    // And our own free record of the other slot does not free this one.
    let free_last = pristine[record_offset(2, 1) as usize..record_offset(2, 2) as usize].to_vec();
    drop(wallet);
    poke(&ours.path, record_offset(2, 2), &free_last);
    refused(Wallet::open(&ours.path).unwrap().authorize(&kit, &other), DAMAGED);
}

#[test]
fn a_damaged_header_or_guard_table_refuses_to_open() {
    let (fixture, ..) = funded(2);
    let pristine = fs::read(&fixture.path).unwrap();
    // The magic, the slot count, the master, the table tag, the table.
    for position in [0u64, 7, 8, 12, 43, 44, 75, HEADER, HEADER + 63] {
        fs::write(&fixture.path, &pristine).unwrap();
        flip(&fixture.path, SeekFrom::Start(position));
        assert!(Wallet::open(&fixture.path).is_err(), "byte {position}");
        assert!(Wallet::try_open(&fixture.path).is_err(), "byte {position}");
    }
    // Truncation anywhere inside the fixed part.
    for length in [0, 7, 11, HEADER as usize, (HEADER + 64) as usize, pristine.len() - 1] {
        fs::write(&fixture.path, &pristine[..length]).unwrap();
        assert!(Wallet::open(&fixture.path).is_err(), "length {length}");
    }
    // A slot count of zero or beyond the format's bound.
    for count in [0u32, MAX_SLOTS + 1, u32::MAX] {
        fs::write(&fixture.path, &pristine).unwrap();
        poke(&fixture.path, 8, &count.to_le_bytes());
        refused(Wallet::open(&fixture.path), "damaged wallet header");
    }
    // A journal of kaspa-ots-chain, or of the earlier prototype, bound its
    // keys to other messages. It is not read as this one.
    assert_eq!(&pristine[..8], b"KOAWLT01");
    assert_eq!(pristine.len() as u64, record_offset(2, 3));
    for magic in [b"KOCWLT01", b"KOCWLT02", b"KSAWLT03", b"KOAWLT02"] {
        fs::write(&fixture.path, &pristine).unwrap();
        poke(&fixture.path, 0, magic);
        refused(Wallet::open(&fixture.path), "unrecognized wallet file");
    }

    fs::write(&fixture.path, &pristine).unwrap();
    Wallet::open(&fixture.path).unwrap();
}

#[test]
fn a_damaged_stored_plan_blocks_nothing_but_its_own_retrieval() {
    let (fixture, kit, _, signer, plan, other) = funded(2);
    let released = Wallet::open(&fixture.path).unwrap().authorize(&kit, &plan).unwrap();
    flip(&fixture.path, SeekFrom::End(-40));

    let mut wallet = Wallet::open(&fixture.path).unwrap();
    refused(wallet.pending(signer.state.guard), "stored plan is damaged");
    // The reservation is intact: the original spend can be supplied again,
    // and nothing else is accepted.
    assert_eq!(wallet.authorize(&kit, &plan).unwrap().signature, released.signature);
    refused(wallet.authorize(&kit, &other), BOUND);
    // A stored plan that was cut off.
    drop(wallet);
    let length = fs::metadata(&fixture.path).unwrap().len();
    OpenOptions::new().write(true).open(&fixture.path).unwrap().set_len(length - 1).unwrap();
    let mut wallet = Wallet::open(&fixture.path).unwrap();
    refused(wallet.pending(signer.state.guard), "stored plan is incomplete");
    assert_eq!(wallet.authorize(&kit, &plan).unwrap().signature, released.signature);
}

// ---------------------------------------------------------------------------
// Secrets, and what the journal cannot know or repair.
// ---------------------------------------------------------------------------

#[test]
fn no_secret_appears_in_errors_debug_output_or_stored_plans() {
    let (fixture, kit, _, signer, plan, other) = funded_from_master(2);
    let guard = signer.state.guard;
    let secrets: Vec<Word> = [MASTER].into_iter().chain((1..=2).map(|slot| slot_seed(&MASTER, slot))).collect();
    let mut seen: Vec<String> = Vec::new();
    fn error<T>(result: kaa_controller_ots::Result<T>) -> String {
        format!("{:?} / {}", result.as_ref().err().expect("an error"), result.as_ref().err().unwrap())
    }

    let mut wallet = Wallet::open(&fixture.path).unwrap();
    seen.push(format!("{wallet:?}"));
    seen.push(format!("{wallet:#?}"));
    let released = wallet.authorize(&kit, &plan).unwrap();
    seen.push(format!("{released:?}"));
    seen.push(format!("{:?}", wallet.status(None).unwrap()));
    seen.push(String::from_utf8(wallet.pending(guard).unwrap().unwrap()).unwrap());
    seen.push(error(wallet.authorize(&kit, &other)));
    seen.push(error(wallet.sign(&other.message(&kit).unwrap(), b"")));
    seen.push(error(wallet.status(Some([0x99; 32]))));
    seen.push(error(wallet.previous(guard, Some([0x44; 32]))));
    seen.push(error(wallet.previous(plan.previous, None)));
    seen.push(error(wallet.previous(plan.previous, Some(guard))));
    let mut overspend = plan.clone();
    overspend.outputs[0].value = 11 * KAS;
    seen.push(error(wallet.authorize(&kit, &overspend)));
    seen.push(error(Wallet::try_open(&fixture.path)));
    drop(wallet);
    seen.push(error(Wallet::create_with_master(&fixture.path, 2, MASTER)));
    // A damaged record, a damaged plan, a damaged table.
    let pristine = fs::read(&fixture.path).unwrap();
    flip(&fixture.path, SeekFrom::End(-40));
    seen.push(error(Wallet::open(&fixture.path).unwrap().pending(guard)));
    flip(&fixture.path, SeekFrom::Start(record_offset(2, 2) + 5));
    let mut wallet = Wallet::open(&fixture.path).unwrap();
    seen.push(error(wallet.authorize(&kit, &plan)));
    seen.push(error(wallet.status(None)));
    drop(wallet);
    for position in [0, 8, 12, 44, HEADER] {
        fs::write(&fixture.path, &pristine).unwrap();
        flip(&fixture.path, SeekFrom::Start(position));
        seen.push(error(Wallet::open(&fixture.path)));
    }

    assert!(seen.len() >= 20);
    for text in &seen {
        for secret in &secrets {
            let hex = hex::encode(secret);
            assert!(!text.to_lowercase().contains(&hex), "a secret in hex: {text}");
            assert!(!text.contains(&format!("{secret:?}")), "a secret as a byte list: {text}");
            assert!(!text.contains(&format!("{:?}", &secret[..8]).trim_end_matches(']').to_string()), "part of a secret: {text}");
        }
    }
}

#[test]
fn a_restored_snapshot_can_sign_twice_and_the_journal_cannot_know() {
    // This test records limits, not guarantees. A copy of the file taken
    // before a signature has no memory of it. Restoring that copy, or
    // running two copies, lets one key sign two messages. Nothing in a
    // local file can prevent this: never restore an older copy, never run
    // a second writable one.
    let (fixture, kit, .., plan, other) = funded_from_master(2);
    let snapshot = fs::read(&fixture.path).unwrap();
    let first = Wallet::open(&fixture.path).unwrap().authorize(&kit, &plan).unwrap();
    fs::write(&fixture.path, &snapshot).unwrap();
    let second = Wallet::open(&fixture.path).unwrap().authorize(&kit, &other).unwrap();
    assert_ne!(first.signature, second.signature);

    // The same with a second writable copy beside the first.
    let clone = Fixture::new();
    fs::write(&clone.path, &snapshot).unwrap();
    let third = Wallet::open(&clone.path).unwrap().authorize(&kit, &plan).unwrap();
    assert_eq!(third.signature, first.signature);
    assert_ne!(third.signature, second.signature);

    // And the master is in the file as it is, with no encryption. Whoever
    // reads the file derives every key.
    assert_eq!(snapshot[12..44], MASTER);
}

#[test]
fn a_stuck_chain_stays_stuck() {
    // This test records a limit, not a guarantee. The record of the key
    // that signs next is damaged, as a crash while it is written can leave
    // it. The journal never signs with that key.
    let fixture = Fixture::new();
    let kit = kit();
    let wallet = Wallet::create_with_master(&fixture.path, 3, MASTER).unwrap();
    let (account, signer) = open_account(&kit, 0x71, wallet.head());
    let previous = wallet.previous(wallet.head(), None).unwrap();
    let asset = deposit(&kit, account.id, 0x72, 10 * KAS);
    let plan = spend(&account, &signer, previous, vec![asset.clone()], vec![pay(10 * KAS - FEE)]);
    drop(wallet);
    flip(&fixture.path, SeekFrom::Start(record_offset(3, 3) + 40));
    let mut wallet = Wallet::open(&fixture.path).unwrap();
    refused(wallet.authorize(&kit, &plan), DAMAGED);
    refused(wallet.sign(&plan.message(&kit).unwrap(), b""), DAMAGED);

    // The controller's guard waits for that key and for no other. Signed
    // with no journal, by the key the guard commits to, the spend passes.
    // Signed by the key after it, the controller refuses it.
    let layout = Raw::honest(&kit, &plan);
    assert_accepted(&layout.owner_signed(&kit, slot_key(&MASTER, 3)), &layout.entries());
    refused_only_by(&layout.owner_signed(&kit, slot_key(&MASTER, 2)), &layout.entries(), AT_OTS_CONTROLLER);

    // An account that names the controller directly has no second way.
    // Nothing but that controller spends the account, and only a signature
    // of the stuck key changes the name the account holds. So the account
    // is stuck with its chain, for good.
    //
    // Here is the transaction that would repair it, built in full. A
    // controller opened with the head of a fresh journal stands at input 1
    // and signs for the account to name it from now on. The fresh journal
    // does not sign that, and its key stays free. Signed with no journal,
    // the new controller passes and so does the asset. The account
    // refuses: it asks for the controller it names at input 1.
    //
    // An account that names a recoverable controller
    // (kaa-controller-recoverable) with this controller for its spend
    // path has a second way. That package tests it.
    const FRESH: Word = [0xa8; 32];
    let other = Fixture::new();
    let mut fresh = Wallet::create_with_master(&other.path, 3, FRESH).unwrap();
    let replacement = open_ots_controller(&kit, 0x7c, fresh.head());
    let previous = fresh.previous(fresh.head(), None).unwrap();
    let repair = Spend {
        next_controller: Some(replacement.id),
        ..spend(&account, &replacement, previous, vec![asset], vec![pay(10 * KAS - FEE)])
    };
    refused_as(fresh.authorize(&kit, &repair), "the account does not name this controller");
    assert!(!fresh.status(None).unwrap().bound);
    let layout = Raw::honest(&kit, &repair);
    refused_only_by(&layout.owner_signed(&kit, slot_key(&FRESH, 3)), &layout.entries(), AT_ACCOUNT);
}
