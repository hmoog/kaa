//! The signing journal: one message per key, durably, or no signature at all.
//!
//! One file is one chain of one-time keys behind one one-time-signature sigscheme. The account
//! names that sigscheme directly in every test here. Every master and seed here is a disposable
//! public test value, and every journal file lives in a temporary directory.

use std::{
    cell::RefCell,
    fs::{self, OpenOptions, TryLockError},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};

use argent_runtime::{Artifact, BuilderError, InputSigScript, TxContext};
use kaa_core_account::{Account, AccountOperation::ChangeController};
use kaa_devkit_argent::{Error as DevkitError, Kit, TxContextExt};
use kaa_devkit_wallet::{AccountExt, Coin, Error as WalletError, Live, P2sh, TransactionExt, Word};
use kaa_examples_sigscheme_ots_contract::{Error as ContractError, Ots, SigningRequest};
use kaa_examples_sigscheme_ots_testing::*;
use kaa_examples_sigscheme_ots_wallet::{Error, Journal, SigningKey, SlotStatus};
use kaa_testing::Measurement;
use kaspa_consensus_core::{
    Hash,
    hashing::sighash_type::SIG_HASH_ALL,
    sign::sign_input,
    tx::{ScriptPublicKey, Transaction, UtxoEntry},
};

struct Fixture {
    _directory: tempfile::TempDir,
    path: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("account.journal");
        Self { _directory: directory, path }
    }
}

type Funded = (Fixture, Kit<'static>, Live<Account>, Live<Ots>, Plan, Plan);

/// A journal, an account that names a controller opened with the journal's head, and two spends of
/// the account's one 10 KAS coin. The account and the controller are returned in that order.
fn funded(slots: u32) -> Funded {
    let fixture = Fixture::new();
    let journal = Journal::create(&fixture.path, slots).unwrap();
    funded_with(fixture, journal)
}

/// As [`funded`], with keys a test can derive again from [`MASTER`].
fn funded_from_master(slots: u32) -> Funded {
    let fixture = Fixture::new();
    let journal = Journal::create_with_master(&fixture.path, slots, MASTER).unwrap();
    funded_with(fixture, journal)
}

fn funded_with(fixture: Fixture, journal: Journal) -> Funded {
    let kit = kit();
    let (account, sigscheme) = open_account(&kit, 0x71, journal.head());
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    // A chain's last key has no next public key. Tests of it plan their own spends.
    let next_public_key = journal.next_public_key(journal.head(), None).unwrap_or(journal.head());
    let to_payee =
        spend(&account, &sigscheme, next_public_key, vec![coin], vec![pay(10 * KAS - FEE)]);
    let mut to_other = to_payee.clone();
    to_other.outputs[0].script_public_key = ScriptPublicKey::other();
    (fixture, kit, account, sigscheme, to_payee, to_other)
}

/// Assert that the script of input `at` refuses the transaction and that the script of every other
/// input passes: the rule that was broken is that one script's.
#[track_caller]
fn refused_only_by(tx: &Transaction, entries: &[UtxoEntry], at: usize) {
    for index in 0..entries.len() {
        if index == at {
            tx.assert_rejected(entries, index);
        } else if let Err(error) = tx.run(entries, index) {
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

fn record_offset(slots: u64, slot: u64) -> u64 {
    HEADER + 32 * slots + (slot - 1) * RECORD
}

/// The journal's keyed derivation, repeated here so a test can check the file against the layout
/// and derive a test key with no journal.
fn keyed(master: &Word, domain: &[u8], parts: &[&[u8]]) -> Word {
    let mut hasher = blake3::Hasher::new_keyed(master);
    hasher.update(domain);
    for part in parts {
        hasher.update(part);
    }
    *hasher.finalize().as_bytes()
}

/// The domain of a key's seed: the crate's full name, the version of the format and what is
/// derived.
fn domain(what: &str) -> Vec<u8> {
    format!("{}/v1/journal/{what}", env!("CARGO_PKG_NAME")).into_bytes()
}

fn slot_seed(master: &Word, slot: u32) -> Word {
    keyed(master, &domain("slot"), &[&slot.to_le_bytes()])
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
    let created = Journal::create(&fixture.path, 3).unwrap();
    let head = created.head();
    assert_eq!(created.slots(), 3);
    drop(created);

    let pristine = fs::read(&fixture.path).unwrap();
    assert_eq!(&pristine[..MAGIC.len()], MAGIC);
    assert_eq!(pristine[COUNT as usize..MASTER_AT as usize], 3u32.to_le_bytes());
    // The sizes docs/journal.md gives: the header and one record.
    assert_eq!((HEADER, RECORD), (112, 77));
    // Nothing but the header, the key table and one record per key.
    assert_eq!(pristine.len() as u64, record_offset(3, 4));
    assert_eq!(pristine[HEADER as usize..(HEADER + 32) as usize], head);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&fixture.path).unwrap().permissions().mode() & 0o777, 0o600);
    }

    let journal = Journal::open(&fixture.path).unwrap();
    assert_eq!((journal.head(), journal.slots()), (head, 3));
    assert_eq!(
        journal.status(None).unwrap(),
        SlotStatus { slot: 1, bound: false, terminal: false }
    );
    // Every public key of the chain has a free key, through to the last.
    let second = journal.next_public_key(head, None).unwrap();
    let last = journal.next_public_key(second, None).unwrap();
    assert_eq!(
        journal.status(Some(second)).unwrap(),
        SlotStatus { slot: 2, bound: false, terminal: false }
    );
    assert_eq!(
        journal.status(Some(last)).unwrap(),
        SlotStatus { slot: 3, bound: false, terminal: true }
    );
    assert_refused!(journal.status(Some([0x99; 32])), Error::NoKey);
    assert_refused!(journal.next_public_key([0x99; 32], None), Error::NoKey);
    drop(journal);

    // Creation never overwrites, and opening changes nothing.
    assert!(Journal::create(&fixture.path, 3).is_err());
    assert!(Journal::create_with_master(&fixture.path, 3, MASTER).is_err());
    assert_eq!(fs::read(&fixture.path).unwrap(), pristine);
    // A chain has between one key and the format's bound.
    assert!(Journal::create(&Fixture::new().path, 0).is_err());
    assert!(Journal::create(&Fixture::new().path, Journal::MAX_SLOTS + 1).is_err());
    assert!(Journal::open(&Fixture::new().path).is_err());
}

#[test]
fn one_signer_holds_the_file_at_a_time() {
    let (fixture, ..) = funded(2);
    let held = Journal::open(&fixture.path).unwrap();
    assert_refused!(Journal::try_open(&fixture.path), Error::Locked);
    // The lock is the operating system's, on the file. Any other handle meets it.
    let other = OpenOptions::new().read(true).write(true).open(&fixture.path).unwrap();
    assert!(matches!(other.try_lock(), Err(TryLockError::WouldBlock)));
    // It is held for as long as the journal value lives, and no longer.
    drop(held);
    other.try_lock().unwrap();
    assert_refused!(Journal::try_open(&fixture.path), Error::Locked);
    drop(other);
    Journal::try_open(&fixture.path).unwrap();

    // A newly created journal holds it too.
    let fresh = Fixture::new();
    let created = Journal::create(&fresh.path, 1).unwrap();
    assert_refused!(Journal::try_open(&fresh.path), Error::Locked);
    drop(created);
    Journal::try_open(&fresh.path).unwrap();
}

#[test]
fn each_key_comes_from_the_master_by_slot_under_the_crates_full_name() {
    let (fixture, kit, _, sigscheme, plan, _) = funded_from_master(3);
    let journal = Journal::open(&fixture.path).unwrap();

    // One seed per slot, under a domain that carries the crate's full name and the version of the
    // format.
    assert_eq!(domain("slot"), b"kaa-examples-sigscheme-ots-wallet/v1/journal/slot");
    let seeds: Vec<Word> = (1..=3).map(|slot| slot_seed(&MASTER, slot)).collect();
    assert!(seeds[0] != seeds[1] && seeds[1] != seeds[2] && seeds[0] != seeds[2]);
    // The domain of the earlier format gives other seeds.
    assert_ne!(keyed(&MASTER, b"KOA1/journal/slot", &[&3u32.to_le_bytes()]), seeds[2]);
    // The public key of each slot is the public key of its key. Slot 1 signs first.
    let public_keys: Vec<Word> =
        seeds.iter().map(|seed| SigningKey::from_seed(*seed).public_key()).collect();
    assert_eq!(journal.head(), public_keys[0]);
    assert_eq!(sigscheme.state.public_key, public_keys[0]);
    assert_eq!(journal.next_public_key(public_keys[0], None).unwrap(), public_keys[1]);
    assert_eq!(journal.next_public_key(public_keys[1], None).unwrap(), public_keys[2]);
    assert_eq!(journal.next(&sigscheme.state).unwrap(), Ots { public_key: public_keys[1] });
    assert_eq!(plan.next_state.public_key, public_keys[1]);

    // The journal's signature is the one that slot's key gives with no journal, and the script
    // takes it.
    let released = journal.authorize_plan(&kit, &plan).unwrap();
    assert_eq!(released.signature, slot_key(&MASTER, 1).sign(&plan.message(&kit).unwrap().sighash));
    released.transaction.execute(&plan.entries()).unwrap();

    // The same master gives the same chain again. Another master gives another.
    let twin = Fixture::new();
    assert_eq!(Journal::create_with_master(&twin.path, 3, MASTER).unwrap().head(), public_keys[0]);
    let other = Fixture::new();
    assert_ne!(
        Journal::create_with_master(&other.path, 3, [0xa8; 32]).unwrap().head(),
        public_keys[0]
    );
}

#[test]
fn journals_derive_independent_keys() {
    let left = Fixture::new();
    let right = Fixture::new();
    let a = Journal::create(&left.path, 3).unwrap();
    let b = Journal::create(&right.path, 3).unwrap();
    assert_ne!(a.head(), b.head());
    assert_eq!((a.slots(), b.slots()), (3, 3));
    drop((a, b));
    assert_ne!(peek(&left.path, MASTER_AT, 32), peek(&right.path, MASTER_AT, 32));
}

// ---------------------------------------------------------------------------
// One message per key.
// ---------------------------------------------------------------------------

#[test]
fn authorize_signs_a_spend_the_scripts_accept_and_a_retry_returns_the_same_signature() {
    let (fixture, kit, _, sigscheme, plan, _) = funded(3);
    let first = Journal::open(&fixture.path).unwrap().authorize_plan(&kit, &plan).unwrap();
    first.transaction.execute(&plan.entries()).unwrap();
    Measurement::take(&first.transaction, &plan.entries()).unwrap().check_relay_fee().unwrap();
    // The account, the controller and the coin.
    assert_eq!(first.transaction.inputs.len(), 3);

    // A new process, the same plan.
    let journal = Journal::open(&fixture.path).unwrap();
    let again = journal.authorize_plan(&kit, &plan).unwrap();
    assert_eq!(again.signature, first.signature);
    assert_eq!(again.transaction.id(), first.transaction.id());
    // The account's witness and the controller's, which holds the signature.
    for index in [AT_ACCOUNT, AT_CONTROLLER] {
        assert_eq!(
            again.transaction.inputs[index].signature_script,
            first.transaction.inputs[index].signature_script
        );
    }
    // One key went into it. The next is untouched.
    assert_eq!(
        journal.status(Some(sigscheme.state.public_key)).unwrap(),
        SlotStatus { slot: 1, bound: true, terminal: false }
    );
    assert_eq!(
        journal.status(Some(plan.next_state.public_key)).unwrap(),
        SlotStatus { slot: 2, bound: false, terminal: false }
    );
}

#[test]
fn a_bound_key_refuses_every_other_message() {
    let (fixture, kit, _, sigscheme, plan, other) = funded(3);
    let journal = Journal::open(&fixture.path).unwrap();
    let first = journal.authorize_plan(&kit, &plan).unwrap();

    assert_refused!(journal.authorize_plan(&kit, &other), Error::Bound);
    // Smaller differences are still differences.
    let mut cheaper = plan.clone();
    cheaper.outputs[0].value -= 1;
    assert_refused!(journal.authorize_plan(&kit, &cheaper), Error::Bound);
    let mut later = plan.clone();
    later.lock_time = 1;
    assert_refused!(journal.authorize_plan(&kit, &later), Error::Bound);
    // The signer that runs nothing first applies the same rule.
    for changed in [&other, &cheaper, &later] {
        assert_refused!(journal.sign_plan(&kit, changed), Error::Bound);
    }
    assert_eq!(journal.sign_plan(&kit, &plan).unwrap(), first.signature);

    // The refusal survives a restart, and the original remains reproducible.
    drop(journal);
    let journal = Journal::open(&fixture.path).unwrap();
    assert_refused!(journal.authorize_plan(&kit, &other), Error::Bound);
    assert_refused!(journal.sign_plan(&kit, &cheaper), Error::Bound);
    assert_eq!(journal.authorize_plan(&kit, &plan).unwrap().signature, first.signature);
    assert!(journal.status(Some(sigscheme.state.public_key)).unwrap().bound);
}

#[test]
fn a_free_key_signs_only_while_the_journal_runs_the_transaction() {
    // Shows: a spend appended with the journal's signing function signs when its transaction is
    // built. Built outside `Journal::authorize`, a free key is refused, so no signature of it is
    // made for a transaction the journal did not run. A transaction in which nothing signs through
    // the journal binds no key. While the journal builds one transaction it signs one message. Once
    // the key is bound, building the transaction of that message signs it again, anywhere, and no
    // other.
    let (fixture, kit, _, sigscheme, plan, other) = funded(3);
    let journal = Journal::open(&fixture.path).unwrap();
    let free = |journal: &Journal| !journal.status(Some(sigscheme.state.public_key)).unwrap().bound;

    let context = plan.context(&kit, |message| Ok(journal.sign_request(message)?)).unwrap();
    assert_refused!(kit.assemble_relayable(&context).map_err(Error::from), Error::Free);
    assert!(free(&journal));

    /// An ordinary payment of `coin`, with the witness `signature_script`.
    fn ordinary<'a>(coin: &Coin, signature_script: InputSigScript<'a>) -> TxContext<'a> {
        TxContext::new().input(coin.outpoint, coin.utxo.clone(), signature_script, 0).output(
            ScriptPublicKey::ordinary(),
            None,
            KAS - FEE,
        )
    }
    let coin = Coin::ordinary(0x7e, KAS);
    assert_refused!(
        journal.authorize(&kit, &ordinary(&coin, InputSigScript::ordinary())),
        Error::NothingSigned
    );
    assert!(free(&journal));

    // The same payment, whose witness asks the journal for two messages of the free key while the
    // transaction is built. The first is signed and the second is not. A spend asks for one, and
    // puts the signature into the transaction and nowhere else.
    let (first, second) = (plan.message(&kit).unwrap(), other.message(&kit).unwrap());
    let asked = RefCell::new(Vec::new());
    let mut secret = [0; 32];
    secret[31] = 1;
    let witness = InputSigScript::with_transaction(|tx, index| {
        for message in [&first, &second] {
            asked.borrow_mut().push(journal.sign_request(message));
        }
        sign_input(&tx.as_verifiable(), index, &secret, SIG_HASH_ALL)
    });
    let authorized = journal.authorize(&kit, &ordinary(&coin, witness)).unwrap();
    let asked = asked.take();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0].as_ref().ok(), Some(&authorized.signature));
    assert_refused!(&asked[1], Error::OneMessage);
    assert!(!free(&journal));

    // The key is bound to the first message. Its transaction signs wherever it is built.
    assert_eq!(journal.authorize(&kit, &context).unwrap().signature, authorized.signature);
    kit.assemble_relayable(&context).unwrap().execute(&context.entries()).unwrap();
    let rebuilt = other.context(&kit, |message| Ok(journal.sign_request(message)?)).unwrap();
    assert_refused!(kit.assemble_relayable(&rebuilt).map_err(Error::from), Error::Bound);
}

#[test]
fn a_spend_that_cannot_be_valid_leaves_the_key_free() {
    let (fixture, kit, account, sigscheme, plan, _) = funded(3);
    let journal = Journal::open(&fixture.path).unwrap();
    let state = sigscheme.state;
    let public_key = Some(state.public_key);

    // Outputs exceed inputs.
    let mut overspend = plan.clone();
    overspend.outputs[0].value = 11 * KAS;
    assert_refused!(
        journal.authorize_plan(&kit, &overspend),
        Error::Devkit(DevkitError::Wallet(WalletError::OutputsExceedInputs))
    );
    // A fee below the default relay floor.
    let mut stingy = plan.clone();
    stingy.outputs[0].value = 10 * KAS - 1;
    assert_refused!(
        journal.authorize_plan(&kit, &stingy),
        Error::Devkit(DevkitError::Wallet(WalletError::FeeBelowRelayFloor { .. }))
    );
    // An input that is not a coin at this account's address: an ordinary coin, and a coin at
    // another account's address.
    let mut foreign = plan.clone();
    foreign.coins.push(Coin::ordinary(0x7b, KAS));
    assert_refused!(
        journal.authorize_plan(&kit, &foreign),
        Error::Devkit(DevkitError::Wallet(WalletError::NotAtAddress(_)))
    );
    // A second account, whose controller holds the same public key.
    let (twin_account, twin) = open_account(&kit, 0x7c, state.public_key);
    let mut theirs = plan.clone();
    theirs.coins.push(kit.deposit(twin_account.id, 0x7e, 10 * KAS));
    assert_refused!(
        journal.authorize_plan(&kit, &theirs),
        Error::Devkit(DevkitError::Wallet(WalletError::NotAtAddress(_)))
    );
    // An account or a controller that is not what the plan says it is.
    let mut misdescribed = plan.clone();
    misdescribed.account.state.controller = Hash::from_bytes([0x55; 32]);
    assert_refused!(
        journal.authorize_plan(&kit, &misdescribed),
        Error::Devkit(DevkitError::Wallet(WalletError::WrongState(id))) if id == account.id
    );
    let mut misdescribed = plan.clone();
    misdescribed.sigscheme.id = account.id;
    assert_refused!(
        journal.authorize_plan(&kit, &misdescribed),
        Error::Devkit(DevkitError::Wallet(WalletError::WrongCovenant(id))) if id == account.id
    );
    // A controller said to hold a public key its output does not hold: the next of this chain, or
    // one the journal has never seen.
    for claimed in [plan.next_state.public_key, [0x55; 32]] {
        let mut misdescribed = plan.clone();
        misdescribed.sigscheme.state.public_key = claimed;
        assert_refused!(
            journal.authorize_plan(&kit, &misdescribed),
            Error::Devkit(DevkitError::Wallet(WalletError::WrongState(id))) if id == sigscheme.id
        );
    }
    // A controller on this journal's chain that the account does not name, and an account that
    // names another controller.
    let mut unnamed = plan.clone();
    unnamed.sigscheme = twin.clone();
    assert_refused!(
        journal.authorize_plan(&kit, &unnamed),
        Error::Devkit(DevkitError::NotNamed(id)) if id == twin.id
    );
    let mut misnamed = plan.clone();
    misnamed.account = twin_account.clone();
    assert_refused!(
        journal.authorize_plan(&kit, &misnamed),
        Error::Devkit(DevkitError::NotNamed(id)) if id == sigscheme.id
    );
    // A controller on a chain this journal does not hold.
    let chain = Chain::new(0x30, 2);
    let (not_ours, their_sigscheme) = open_account(&kit, 0x7f, chain.head());
    let foreign_chain = spend(
        &not_ours,
        &their_sigscheme,
        chain.after(0),
        vec![kit.deposit(not_ours.id, 0x8f, 10 * KAS)],
        plan.outputs.clone(),
    );
    foreign_chain.message(&kit).unwrap();
    assert_refused!(journal.authorize_plan(&kit, &foreign_chain), Error::NoKey);
    // A successor the chain does not allow: the public key it already holds, zero, a later public
    // key of its own, or a public key from elsewhere.
    let later = journal.next_public_key(plan.next_state.public_key, None).unwrap();
    let skipping = |next_public_key: Word| {
        let mut skipped = plan.clone();
        skipped.next_state.public_key = next_public_key;
        journal.authorize_plan(&kit, &skipped)
    };
    assert_refused!(
        skipping(state.public_key),
        Error::Devkit(refusal)
            if matches!(refusal.controller_ref::<ContractError>(), Some(ContractError::PublicKeyUnchanged))
    );
    assert_refused!(
        skipping([0; 32]),
        Error::Devkit(DevkitError::NextState(refusal))
            if matches!(refusal.controller_ref::<ContractError>(), Some(ContractError::ZeroPublicKey))
    );
    assert_refused!(skipping(later), Error::NotNextKey);
    assert_refused!(skipping([0x44; 32]), Error::NotNextKey);

    // None of that consumed the key.
    assert!(!journal.status(public_key).unwrap().bound);
    assert!(journal.pending(state.public_key).unwrap().is_none());
    assert_eq!(fs::metadata(&fixture.path).unwrap().len(), record_offset(3, 4));
    journal.authorize_plan(&kit, &plan).unwrap();
    assert_eq!(
        journal.status(public_key).unwrap(),
        SlotStatus { slot: 1, bound: true, terminal: false }
    );
}

/// The script with the hash type "none" in place of "all": a script whose key signs another hash
/// than this crate signs.
fn odd_script() -> &'static Artifact {
    const WORDS: &str = "OpSigHash(1)";
    static BUILT: OnceLock<(tempfile::TempDir, Artifact)> = OnceLock::new();
    &BUILT
        .get_or_init(|| {
            let directory = tempfile::tempdir().unwrap();
            let odd = CONTRACTS.compile_edited(directory.path(), |name, source| {
                if name != "sigscheme.ag" {
                    return source;
                }
                assert_eq!(source.matches(WORDS).count(), 1, "`{WORDS}` must occur exactly once");
                source.replace(WORDS, "OpSigHash(2)")
            });
            (directory, odd)
        })
        .1
}

#[test]
fn a_spend_the_script_would_refuse_is_never_released() {
    // The journal and the controller's script must agree on what the key signs. Here they do not.
    // Every check a journal can make from the outside passes. Only running the transaction shows
    // it, and the journal runs it before it binds the key.
    let kit = Kit::new(&[odd_script()]).unwrap();
    let fixture = Fixture::new();
    let journal = Journal::create(&fixture.path, 3).unwrap();
    let (account, sigscheme) = open_account(&kit, 0x71, journal.head());
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    let next_public_key = journal.next_public_key(journal.head(), None).unwrap();
    let plan = spend(&account, &sigscheme, next_public_key, vec![coin], vec![pay(10 * KAS - FEE)]);
    plan.message(&kit).unwrap();

    // The account passes, and then the controller does not.
    assert_refused!(
        journal.authorize_plan(&kit, &plan),
        Error::Devkit(DevkitError::Builder(BuilderError::InputScript { input_index: 1, .. }))
    );
    assert!(!journal.status(None).unwrap().bound);
    assert!(journal.pending(journal.head()).unwrap().is_none());
    assert_eq!(fs::metadata(&fixture.path).unwrap().len(), record_offset(3, 4));
}

#[test]
fn keys_sign_in_chain_order_and_the_journal_follows_the_controllers_public_key() {
    let fixture = Fixture::new();
    let kit = kit();
    let mut journal = Journal::create(&fixture.path, 3).unwrap();
    let second = journal.next_public_key(journal.head(), None).unwrap();
    let last = journal.next_public_key(second, None).unwrap();
    let public_keys = [journal.head(), second, last];
    let (mut account, mut sigscheme) = open_account(&kit, 0x71, journal.head());

    // The chain's second public key comes to exist on the controller through the first key's
    // signature alone. A spend that presents it before then describes some other output: here a
    // second controller that was opened with it. The journal does not sign ahead.
    let (early_account, early) = open_account(&kit, 0x7c, second);
    let ahead = spend(
        &early_account,
        &early,
        last,
        vec![kit.deposit(early_account.id, 0x7e, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    assert_refused!(journal.authorize_plan(&kit, &ahead), Error::OutOfOrder);
    assert_refused!(journal.sign_plan(&kit, &ahead), Error::OutOfOrder);
    assert!(!journal.status(Some(second)).unwrap().bound);

    for (step, slot) in [(0usize, 1u32), (1, 2)] {
        let public_key = sigscheme.state.public_key;
        assert_eq!(public_key, public_keys[step]);
        assert_eq!(
            journal.status(Some(public_key)).unwrap(),
            SlotStatus { slot, bound: false, terminal: false }
        );
        let coin = kit.deposit(account.id, 0x80 + step as u8, 10 * KAS);
        let next_public_key = journal.next_public_key(public_key, None).unwrap();
        let plan =
            spend(&account, &sigscheme, next_public_key, vec![coin], vec![pay(10 * KAS - FEE)]);
        let released = journal.authorize_plan(&kit, &plan).unwrap();
        released.transaction.execute(&plan.entries()).unwrap();
        (account, sigscheme) = plan.successors(&released.transaction).unwrap();
        // The controller is one key on, and so is the journal, in every later process.
        assert_eq!(sigscheme.state, Ots { public_key: public_keys[step + 1] });
        drop(journal);
        journal = Journal::open(&fixture.path).unwrap();
        assert!(journal.status(Some(public_key)).unwrap().bound);
        assert!(!journal.status(Some(sigscheme.state.public_key)).unwrap().bound);
    }
    assert_eq!(
        journal.status(Some(sigscheme.state.public_key)).unwrap(),
        SlotStatus { slot: 3, bound: false, terminal: true }
    );

    // One chain behind two controllers signs for one of them. The second key went to the first
    // controller, so the other one has none.
    assert_refused!(journal.authorize_plan(&kit, &ahead), Error::Bound);
    assert_refused!(journal.sign_plan(&kit, &ahead), Error::Bound);
}

// ---------------------------------------------------------------------------
// The last key, and what no key does.
// ---------------------------------------------------------------------------

#[test]
fn the_journal_lets_only_the_last_key_install_the_head_of_a_fresh_chain() {
    let (fixture, kit, .., plan, _) = funded_from_master(2);
    let journal = Journal::open(&fixture.path).unwrap();
    let fresh = Fixture::new();
    let fresh_journal = Journal::create(&fresh.path, 3).unwrap();
    let head = journal.head();

    // A key that is not the last one stays on its chain.
    assert_refused!(
        journal.next_public_key(head, Some(fresh_journal.head())),
        Error::NoReplacement
    );
    let mut early = plan.clone();
    early.next_state.public_key = fresh_journal.head();
    assert_refused!(journal.authorize_plan(&kit, &early), Error::NotNextKey);
    assert!(!journal.status(None).unwrap().bound);
    // That is the journal's rule alone. The script fixes no order of keys: a signer with no journal
    // installs whatever public key its key signs.
    let layout = Raw::honest(&kit, &early);
    layout.owner_signed(&kit, slot_key(&MASTER, 1)).assert_accepted(&layout.entries());

    let released = journal.authorize_plan(&kit, &plan).unwrap();
    let (account, sigscheme) = plan.successors(&released.transaction).unwrap();
    let public_key = sigscheme.state.public_key;
    assert_eq!(
        journal.status(Some(public_key)).unwrap(),
        SlotStatus { slot: 2, bound: false, terminal: true }
    );

    // The last key has no next public key. It installs one from outside, and never one of this
    // journal's own: that would ask a key to sign twice.
    assert_refused!(journal.next_public_key(public_key, None), Error::NeedsReplacement);
    assert_refused!(journal.next(&sigscheme.state), Error::NeedsReplacement);
    for own in [[0; 32], head, public_key] {
        assert_refused!(journal.next_public_key(public_key, Some(own)), Error::ReplacementNotNew);
    }
    let coin = kit.deposit(account.id, 0x73, 10 * KAS);
    let reinstall =
        spend(&account, &sigscheme, head, vec![coin.clone()], vec![pay(10 * KAS - FEE)]);
    assert_refused!(journal.authorize_plan(&kit, &reinstall), Error::ReplacementNotNew);
    assert_refused!(journal.sign_plan(&kit, &reinstall), Error::ReplacementNotNew);
    assert!(!journal.status(Some(public_key)).unwrap().bound);

    let next_public_key = journal.next_public_key(public_key, Some(fresh_journal.head())).unwrap();
    assert_eq!(next_public_key, fresh_journal.head());
    let rollover =
        spend(&account, &sigscheme, next_public_key, vec![coin], vec![pay(10 * KAS - FEE)]);
    let released = journal.authorize_plan(&kit, &rollover).unwrap();
    released.transaction.execute(&rollover.entries()).unwrap();
    let (rolled_account, rolled) = rollover.successors(&released.transaction).unwrap();
    // The controller is the same output with another public key. The account is as it was: it names
    // the controller by covenant ID, and no ID changed.
    assert_eq!((rolled.id, rolled.state), (sigscheme.id, Ots { public_key: fresh_journal.head() }));
    assert_eq!((rolled_account.id, rolled_account.state), (account.id, account.state));
    // A rollover is one message like any other: another head is refused.
    let mut elsewhere = rollover.clone();
    elsewhere.next_state.public_key = [0x44; 32];
    assert_refused!(journal.authorize_plan(&kit, &elsewhere), Error::Bound);

    // The old journal has nothing left to sign with. The fresh one continues.
    assert_refused!(journal.status(Some(rolled.state.public_key)), Error::NoKey);
    let coin = kit.deposit(rolled_account.id, 0x74, 10 * KAS);
    let next_public_key = fresh_journal.next_public_key(rolled.state.public_key, None).unwrap();
    let onward =
        spend(&rolled_account, &rolled, next_public_key, vec![coin], vec![pay(10 * KAS - FEE)]);
    let released = fresh_journal.authorize_plan(&kit, &onward).unwrap();
    released.transaction.execute(&onward.entries()).unwrap();
}

#[test]
fn a_key_of_the_chain_can_move_the_account() {
    // An account that names this controller directly belongs to its key chain altogether: the
    // signature covers the account's successor, and nothing else has a say. So a plan has a word
    // for where the account goes, `change_controller`, and `authorize` signs a move like any other
    // spend.
    //
    // Behind a recovery policy (kaa-examples-policy-recovery-contract) that is not so: its spend
    // path returns the account as it was, and no key of the chain moves the account. That crate
    // tests it.
    let (fixture, kit, account, sigscheme, stays, _) = funded(3);
    let journal = Journal::open(&fixture.path).unwrap();
    let public_key = sigscheme.state.public_key;
    // Where the account goes: a controller opened with the head of another journal.
    let other = Fixture::new();
    let target = open_ots(&kit, 0x7c, Journal::create(&other.path, 2).unwrap().head());

    // A plan that names a controller for the account to go to is not taken for the plan that leaves
    // the account where it is: it is another message.
    let moving = stays.clone().change_controller(target.id);
    assert_ne!(moving, stays);
    let message = moving.message(&kit).unwrap();
    assert_ne!(message, stays.message(&kit).unwrap());
    // It is the same payment with one change: the account's successor names the other controller.
    let honest = Raw::honest(&kit, &stays);
    let mut layout = honest.clone();
    layout.operation = ChangeController(target.id);
    layout.outputs[AT_ACCOUNT].script_public_key =
        Account::try_new(target.id).unwrap().script_public_key();
    assert_eq!(
        message,
        SigningRequest { sighash: layout.sighash(), ..stays.message(&kit).unwrap() }
    );

    // The journal signs it, and every script takes it. The account goes.
    let released = journal.authorize_plan(&kit, &moving).unwrap();
    released.transaction.execute(&moving.entries()).unwrap();
    layout.build(&kit, &released.signature).assert_accepted(&layout.entries());
    let (moved, left_behind) = moving.successors(&released.transaction).unwrap();
    assert_eq!((moved.id, moved.state), (account.id, Account::try_new(target.id).unwrap()));
    // With the account's successor put back as it was, the controller refuses: the key signed the
    // other transaction.
    refused_only_by(&honest.build(&kit, &released.signature), &honest.entries(), AT_CONTROLLER);

    // The key is bound to the move as to any other message. The signer that runs nothing first
    // gives the same signature again, the stored transaction is the move, and the payment that
    // leaves the account where it is would have needed the key.
    assert_eq!(
        journal.status(Some(public_key)).unwrap(),
        SlotStatus { slot: 1, bound: true, terminal: false }
    );
    assert_eq!(journal.sign_plan(&kit, &moving).unwrap(), released.signature);
    assert_eq!(journal.pending(public_key).unwrap().unwrap(), released.transaction);
    assert_refused!(journal.authorize_plan(&kit, &stays), Error::Bound);

    // The chain has keys left and no account any more. The journal does not use one up for the
    // account it gave away.
    let next = left_behind.state.public_key;
    let coin = kit.deposit(moved.id, 0x73, 10 * KAS);
    let late = spend(
        &moved,
        &left_behind,
        journal.next_public_key(next, None).unwrap(),
        vec![coin],
        vec![pay(10 * KAS - FEE)],
    );
    assert_refused!(
        journal.authorize_plan(&kit, &late),
        Error::Devkit(DevkitError::NotNamed(id)) if id == left_behind.id
    );
    assert_eq!(
        journal.status(Some(next)).unwrap(),
        SlotStatus { slot: 2, bound: false, terminal: false }
    );
}

#[test]
fn a_spend_pays_its_own_fee_and_nobody_raises_it_afterwards() {
    let (fixture, kit, _, sigscheme, plan, _) = funded(3);
    let journal = Journal::open(&fixture.path).unwrap();
    let public_key = sigscheme.state.public_key;
    // The account gives up exactly what it pays, and no fee. That is a transaction no node relays,
    // and the signature would cover all of it, so nobody could add a fee afterwards. The key stays
    // free.
    let mut feeless = plan.clone();
    feeless.outputs[0].value = 10 * KAS;
    assert_refused!(
        journal.authorize_plan(&kit, &feeless),
        Error::Devkit(DevkitError::Wallet(WalletError::FeeBelowRelayFloor { .. }))
    );
    assert!(!journal.status(None).unwrap().bound);

    // With a fee of its own the spend is released, for one key.
    let first = journal.authorize_plan(&kit, &plan).unwrap();
    first.transaction.execute(&plan.entries()).unwrap();
    assert!(journal.status(None).unwrap().bound);
    let size = fs::metadata(&fixture.path).unwrap().len();

    // Somebody else who adds a coin of their own to raise the fee makes another transaction. The
    // signature covers every input, so the controller refuses it.
    let mut layout = Raw::honest(&kit, &plan);
    layout.build(&kit, &first.signature).assert_accepted(&layout.entries());
    layout.extras.push(Input::ordinary(Coin::ordinary(0xa1, FEE)));
    refused_only_by(&layout.build(&kit, &first.signature), &layout.entries(), AT_CONTROLLER);
    // The owner does not raise it by signing again either: the same payment with a higher fee is
    // another message.
    let mut dearer = plan.clone();
    dearer.outputs[0].value -= FEE;
    assert_refused!(journal.authorize_plan(&kit, &dearer), Error::Bound);

    // The journal holds what it held: one bound key, the next one free, and the transaction as
    // stored.
    assert_eq!(fs::metadata(&fixture.path).unwrap().len(), size);
    assert_eq!(journal.authorize_plan(&kit, &plan).unwrap().signature, first.signature);
    assert_eq!(
        journal.status(Some(public_key)).unwrap(),
        SlotStatus { slot: 1, bound: true, terminal: false }
    );
    assert!(!journal.status(Some(plan.next_state.public_key)).unwrap().bound);
    assert_eq!(journal.pending(public_key).unwrap().unwrap(), first.transaction);
}

// ---------------------------------------------------------------------------
// Crashes.
// ---------------------------------------------------------------------------

#[test]
fn an_interrupted_payment_is_sent_again_from_the_stored_transaction() {
    let (fixture, kit, _, sigscheme, plan, other) = funded(3);
    let public_key = sigscheme.state.public_key;
    let released = Journal::open(&fixture.path).unwrap().authorize_plan(&kit, &plan).unwrap();
    // The process dies here: the transaction was never broadcast and the caller's copy of it is
    // gone.

    let journal = Journal::open(&fixture.path).unwrap();
    // The journal holds the transaction as it was released: complete, with its signature.
    let stored =
        journal.pending(public_key).unwrap().expect("a bound key has a stored transaction");
    assert_eq!(stored, released.transaction);
    stored.execute(&plan.entries()).unwrap();
    // Built again from the same plan, it is the same transaction with the same signature.
    let rebuilt = journal.authorize_plan(&kit, &plan).unwrap();
    assert_eq!(rebuilt.transaction.id(), released.transaction.id());
    assert_eq!(rebuilt.signature, released.signature);
    assert_refused!(journal.authorize_plan(&kit, &other), Error::Bound);
    // Keys further down the chain are untouched.
    assert!(!journal.status(Some(plan.next_state.public_key)).unwrap().bound);
    assert!(journal.pending(plan.next_state.public_key).unwrap().is_none());
}

#[test]
fn a_crash_after_the_reservation_resumes_with_the_same_spend_and_no_other() {
    // The file as a process leaves it that died with the reservation synced and the signature not
    // yet out: the stored transaction and its tag at the end, and a record that binds the head's
    // key to the message. Written here byte by byte from the layout, with no call to the journal.
    // The stored transaction is the unsigned one, as `Journal::sign` stores it.
    let (fixture, kit, _, sigscheme, plan, other) = funded_from_master(2);
    let message = plan.message(&kit).unwrap().sighash;
    let unsigned = plan.unsigned(&kit).unwrap();
    let stored_plan = serde_json::to_vec(&unsigned).unwrap();
    let slot = 1u32;
    let plan_offset = record_offset(2, 3);
    assert_eq!(fs::metadata(&fixture.path).unwrap().len(), plan_offset);
    let mut record = vec![1];
    record.extend_from_slice(&message);
    record.extend_from_slice(&plan_offset.to_le_bytes());
    record.extend_from_slice(&(stored_plan.len() as u32).to_le_bytes());
    let tag = keyed(&MASTER, &domain("record"), &[&slot.to_le_bytes(), &record]);
    record.extend_from_slice(&tag);
    assert_eq!(record.len() as u64, RECORD);
    let mut appended = stored_plan.clone();
    appended.extend_from_slice(&keyed(
        &MASTER,
        &domain("plan"),
        &[&slot.to_le_bytes(), &stored_plan],
    ));
    poke(&fixture.path, plan_offset, &appended);
    poke(&fixture.path, record_offset(2, 1), &record);

    // The next process finds the key bound and the stored transaction beside it.
    let journal = Journal::open(&fixture.path).unwrap();
    assert_eq!(journal.status(None).unwrap(), SlotStatus { slot: 1, bound: true, terminal: false });
    assert_eq!(journal.pending(sigscheme.state.public_key).unwrap().unwrap(), unsigned);
    // Nothing else will ever be signed with it.
    assert_refused!(journal.authorize_plan(&kit, &other), Error::Bound);
    assert_refused!(journal.sign_plan(&kit, &other), Error::Bound);
    // The spend it was reserved for is, and with the signature the dead process would have
    // released.
    let resumed = journal.authorize_plan(&kit, &plan).unwrap();
    assert_eq!(resumed.signature, slot_key(&MASTER, 1).sign(&message));
    resumed.transaction.execute(&plan.entries()).unwrap();
    // Resuming wrote nothing new.
    assert_eq!(fs::metadata(&fixture.path).unwrap().len(), plan_offset + appended.len() as u64);
    assert_eq!(peek(&fixture.path, record_offset(2, 1), RECORD), record);
}

#[test]
fn a_crash_between_the_stored_transaction_and_the_reservation_leaves_the_key_free() {
    let (fixture, kit, _, sigscheme, plan, other) = funded(3);
    let public_key = sigscheme.state.public_key;
    // The stored transaction is appended and synced before the record is written. Stop there: the
    // file has grown but no record points at the new bytes.
    let mut file = OpenOptions::new().append(true).open(&fixture.path).unwrap();
    file.write_all(&serde_json::to_vec(&other.unsigned(&kit).unwrap()).unwrap()).unwrap();
    file.write_all(&[0xab; 20]).unwrap();
    file.sync_all().unwrap();
    drop(file);

    let journal = Journal::open(&fixture.path).unwrap();
    assert!(!journal.status(None).unwrap().bound);
    assert!(journal.pending(public_key).unwrap().is_none());
    // No signature was released, so the owner may still choose either spend.
    let chosen = journal.authorize_plan(&kit, &plan).unwrap();
    chosen.transaction.execute(&plan.entries()).unwrap();
    assert_eq!(journal.pending(public_key).unwrap().unwrap(), chosen.transaction);
    assert_refused!(journal.authorize_plan(&kit, &other), Error::Bound);
}

#[test]
fn two_processes_racing_for_one_key_release_one_message() {
    let (fixture, kit, .., plan, other) = funded(2);
    let race = |spend: &Plan| {
        Journal::open(&fixture.path)
            .unwrap()
            .authorize_plan(&kaa_examples_sigscheme_ots_testing::kit(), spend)
            .ok()
            .map(|a| a.signature)
    };
    let (left, right) = std::thread::scope(|scope| {
        let left = scope.spawn(|| race(&plan));
        let right = scope.spawn(|| race(&other));
        (left.join().unwrap(), right.join().unwrap())
    });
    assert!(left.is_some() != right.is_some(), "exactly one message may be released");
    let (winner, loser) = if left.is_some() { (&plan, &other) } else { (&other, &plan) };
    let journal = Journal::open(&fixture.path).unwrap();
    assert_eq!(Some(journal.authorize_plan(&kit, winner).unwrap().signature), left.or(right));
    assert_refused!(journal.authorize_plan(&kit, loser), Error::Bound);
}

// ---------------------------------------------------------------------------
// Damage.
// ---------------------------------------------------------------------------

#[test]
fn a_damaged_reservation_never_releases_a_signature() {
    for (slots, damaged_slot) in [(3u64, 1u64), (3, 2)] {
        // Damage a free record, as a torn first write could.
        let (fixture, kit, _, sigscheme, plan, _) = funded(slots as u32);
        flip(&fixture.path, SeekFrom::Start(record_offset(slots, damaged_slot) + 40));
        let journal = Journal::open(&fixture.path).unwrap();
        if damaged_slot == 1 {
            assert_refused!(journal.authorize_plan(&kit, &plan), Error::DamagedSlot);
            assert_refused!(journal.status(None), Error::DamagedSlot);
            assert_refused!(journal.pending(sigscheme.state.public_key), Error::DamagedSlot);
            assert_refused!(journal.sign_plan(&kit, &plan), Error::DamagedSlot);
        } else {
            // An undamaged head still signs. The chain stops at the damage.
            let released = journal.authorize_plan(&kit, &plan).unwrap();
            let (account, sigscheme) = plan.successors(&released.transaction).unwrap();
            assert_refused!(journal.status(Some(sigscheme.state.public_key)), Error::DamagedSlot);
            let next_public_key =
                journal.next_public_key(sigscheme.state.public_key, None).unwrap();
            let next = spend(
                &account,
                &sigscheme,
                next_public_key,
                vec![kit.deposit(account.id, 0x73, 10 * KAS)],
                plan.outputs.clone(),
            );
            assert_refused!(journal.authorize_plan(&kit, &next), Error::DamagedSlot);
            assert_refused!(journal.sign_plan(&kit, &next), Error::DamagedSlot);
        }
    }

    // Damage a bound record in each of its fields: the state byte, the message, the reference to
    // the stored transaction, the tag.
    let fields = [
        0,
        1,
        20,
        MESSAGE,
        MESSAGE + 1,
        MESSAGE + 8,
        MESSAGE + 9,
        MESSAGE + 12,
        MESSAGE + 13,
        RECORD - 1,
    ];
    for position in fields {
        let (fixture, kit, .., plan, other) = funded(2);
        let released = Journal::open(&fixture.path).unwrap().authorize_plan(&kit, &plan).unwrap();
        flip(&fixture.path, SeekFrom::Start(record_offset(2, 1) + position));
        let journal = Journal::open(&fixture.path).unwrap();
        // Neither the original nor any other spend. A flipped state byte must not turn a used key
        // back into a free one.
        for spend in [&plan, &other] {
            let authorized = journal.authorize_plan(&kit, spend);
            assert!(
                matches!(authorized, Err(Error::DamagedSlot)),
                "byte {position}: {authorized:?}"
            );
            let signed = journal.sign_plan(&kit, spend);
            assert!(matches!(signed, Err(Error::DamagedSlot)), "byte {position}: {signed:?}");
        }
        assert_refused!(journal.status(None), Error::DamagedSlot);
        // The key after it stays out of reach too: nothing shows that the damaged one ever signed.
        let (account, sigscheme) = plan.successors(&released.transaction).unwrap();
        let onward = spend(&account, &sigscheme, [0x44; 32], vec![], vec![]);
        assert_refused!(journal.sign_plan(&kit, &onward), Error::DamagedSlot);
    }

    // The state byte is under the tag. A bound record relabelled as free, or as anything else,
    // releases nothing.
    for state in [0u8, 2, 0xff] {
        let (fixture, kit, .., plan, other) = funded(2);
        Journal::open(&fixture.path).unwrap().authorize_plan(&kit, &plan).unwrap();
        poke(&fixture.path, record_offset(2, 1), &[state]);
        let journal = Journal::open(&fixture.path).unwrap();
        assert_refused!(journal.status(None), Error::DamagedSlot);
        assert_refused!(journal.authorize_plan(&kit, &plan), Error::DamagedSlot);
        assert_refused!(journal.authorize_plan(&kit, &other), Error::DamagedSlot);
        assert_refused!(journal.sign_plan(&kit, &plan), Error::DamagedSlot);
    }

    // A record whose write was cut short: the first bytes of the new record over the old one, or a
    // new record that lost its tail.
    for written in [1u64, 20, 1 + MESSAGE, RECORD - 32, RECORD - 1] {
        let (fixture, kit, .., plan, other) = funded(2);
        let free = peek(&fixture.path, record_offset(2, 1), RECORD);
        Journal::open(&fixture.path).unwrap().authorize_plan(&kit, &plan).unwrap();
        let bound = peek(&fixture.path, record_offset(2, 1), RECORD);
        let mut torn = free.clone();
        torn[..written as usize].copy_from_slice(&bound[..written as usize]);
        poke(&fixture.path, record_offset(2, 1), &torn);
        let journal = Journal::open(&fixture.path).unwrap();
        for spend in [&plan, &other] {
            let authorized = journal.authorize_plan(&kit, spend);
            assert!(
                matches!(authorized, Err(Error::DamagedSlot)),
                "{written} bytes written: {authorized:?}"
            );
        }
    }
}

#[test]
fn a_record_from_another_journal_or_another_slot_does_not_verify() {
    // Two journals with the same number of keys, the head key of each bound to a spend.
    let (ours, kit, .., plan, other) = funded(2);
    let (theirs, .., their_plan, _) = funded(2);
    let pristine = fs::read(&ours.path).unwrap();
    Journal::open(&ours.path).unwrap().authorize_plan(&kit, &plan).unwrap();
    Journal::open(&theirs.path).unwrap().authorize_plan(&kit, &their_plan).unwrap();
    let our_record = peek(&ours.path, record_offset(2, 1), RECORD);
    let their_record = peek(&theirs.path, record_offset(2, 1), RECORD);
    let their_free = peek(&theirs.path, record_offset(2, 2), RECORD);

    // Their bound record in our file, over a bound slot or a free one. The tag is keyed with the
    // master of the file it was written in.
    for start in [fs::read(&ours.path).unwrap(), pristine.clone()] {
        fs::write(&ours.path, &start).unwrap();
        poke(&ours.path, record_offset(2, 1), &their_record);
        let journal = Journal::open(&ours.path).unwrap();
        assert_refused!(journal.status(None), Error::DamagedSlot);
        for spend in [&plan, &other] {
            assert_refused!(journal.authorize_plan(&kit, spend), Error::DamagedSlot);
        }
        // Nor does it bring their chain with it.
        assert_refused!(journal.authorize_plan(&kit, &their_plan), Error::NoKey);
    }
    // Their free record does not free our bound key.
    fs::write(&ours.path, &pristine).unwrap();
    Journal::open(&ours.path).unwrap().authorize_plan(&kit, &plan).unwrap();
    poke(&ours.path, record_offset(2, 1), &their_free);
    assert_refused!(
        Journal::open(&ours.path).unwrap().authorize_plan(&kit, &other),
        Error::DamagedSlot
    );

    // Our own bound record moved to another slot. The tag covers the slot.
    poke(&ours.path, record_offset(2, 1), &our_record);
    poke(&ours.path, record_offset(2, 2), &our_record);
    let journal = Journal::open(&ours.path).unwrap();
    assert!(journal.status(None).unwrap().bound);
    assert_refused!(journal.status(Some(plan.next_state.public_key)), Error::DamagedSlot);
    // And our own free record of the other slot does not free this one.
    let free_last = pristine[record_offset(2, 2) as usize..record_offset(2, 3) as usize].to_vec();
    drop(journal);
    poke(&ours.path, record_offset(2, 1), &free_last);
    assert_refused!(
        Journal::open(&ours.path).unwrap().authorize_plan(&kit, &other),
        Error::DamagedSlot
    );
}

#[test]
fn a_damaged_header_or_key_table_refuses_to_open() {
    let (fixture, ..) = funded(2);
    let pristine = fs::read(&fixture.path).unwrap();
    // The magic, the slot count, the master, the table tag, the table.
    for position in [
        0u64,
        COUNT - 1,
        COUNT,
        MASTER_AT,
        TABLE_TAG - 1,
        TABLE_TAG,
        HEADER - 1,
        HEADER,
        HEADER + 63,
    ] {
        fs::write(&fixture.path, &pristine).unwrap();
        flip(&fixture.path, SeekFrom::Start(position));
        assert!(Journal::open(&fixture.path).is_err(), "byte {position}");
        assert!(Journal::try_open(&fixture.path).is_err(), "byte {position}");
    }
    // Truncation anywhere inside the fixed part.
    for length in [
        0,
        COUNT as usize - 1,
        MASTER_AT as usize - 1,
        HEADER as usize,
        (HEADER + 64) as usize,
        pristine.len() - 1,
    ] {
        fs::write(&fixture.path, &pristine[..length]).unwrap();
        assert!(Journal::open(&fixture.path).is_err(), "length {length}");
    }
    // A slot count of zero or beyond the format's bound.
    for count in [0u32, Journal::MAX_SLOTS + 1, u32::MAX] {
        fs::write(&fixture.path, &pristine).unwrap();
        poke(&fixture.path, COUNT, &count.to_le_bytes());
        assert_refused!(Journal::open(&fixture.path), Error::DamagedHeader);
    }
    // A journal of the earlier format bound its keys to other messages and derived them under other
    // domains. It is not read as this one.
    assert_eq!(&pristine[..MAGIC.len()], MAGIC);
    assert_eq!(pristine.len() as u64, record_offset(2, 3));
    for magic in [
        &b"KOAWLT01"[..],
        b"kaa-examples-sigscheme-ots/v3/wallet",
        b"kaa-sigscheme-ots-wallet/v1/journal",
        b"kaa-examples-sigscheme-ots-wallet/v2/journal",
        b"kaa-examples-sigscheme-otz-wallet/v1/journal",
    ] {
        fs::write(&fixture.path, &pristine).unwrap();
        poke(&fixture.path, 0, magic);
        assert_refused!(Journal::open(&fixture.path), Error::Unrecognized);
    }

    fs::write(&fixture.path, &pristine).unwrap();
    Journal::open(&fixture.path).unwrap();
}

#[test]
fn a_damaged_stored_transaction_blocks_nothing_but_its_own_retrieval() {
    let (fixture, kit, _, sigscheme, plan, other) = funded(2);
    let released = Journal::open(&fixture.path).unwrap().authorize_plan(&kit, &plan).unwrap();
    flip(&fixture.path, SeekFrom::End(-40));

    let journal = Journal::open(&fixture.path).unwrap();
    assert_refused!(journal.pending(sigscheme.state.public_key), Error::DamagedTransaction);
    // The reservation is intact: the original spend can be supplied again, and nothing else is
    // accepted.
    assert_eq!(journal.authorize_plan(&kit, &plan).unwrap().signature, released.signature);
    assert_refused!(journal.authorize_plan(&kit, &other), Error::Bound);
    // A stored transaction that was cut off.
    drop(journal);
    let length = fs::metadata(&fixture.path).unwrap().len();
    OpenOptions::new().write(true).open(&fixture.path).unwrap().set_len(length - 1).unwrap();
    let journal = Journal::open(&fixture.path).unwrap();
    assert_refused!(journal.pending(sigscheme.state.public_key), Error::IncompleteTransaction);
    assert_eq!(journal.authorize_plan(&kit, &plan).unwrap().signature, released.signature);
}

// ---------------------------------------------------------------------------
// Secrets, and what the journal cannot know or repair.
// ---------------------------------------------------------------------------

#[test]
fn no_secret_appears_in_errors_debug_output_or_stored_transactions() {
    let (fixture, kit, _, sigscheme, plan, other) = funded_from_master(2);
    let public_key = sigscheme.state.public_key;
    let secrets: Vec<Word> =
        [MASTER].into_iter().chain((1..=2).map(|slot| slot_seed(&MASTER, slot))).collect();
    let mut seen: Vec<String> = Vec::new();
    fn error<T, E: std::fmt::Debug + std::fmt::Display>(result: Result<T, E>) -> String {
        format!(
            "{:?} / {}",
            result.as_ref().err().expect("an error"),
            result.as_ref().err().unwrap()
        )
    }

    let journal = Journal::open(&fixture.path).unwrap();
    seen.push(format!("{journal:?}"));
    seen.push(format!("{journal:#?}"));
    let released = journal.authorize_plan(&kit, &plan).unwrap();
    seen.push(format!("{released:?}"));
    seen.push(format!("{:?}", journal.status(None).unwrap()));
    seen.push(serde_json::to_string(&journal.pending(public_key).unwrap().unwrap()).unwrap());
    seen.push(error(journal.authorize_plan(&kit, &other)));
    seen.push(error(journal.sign_plan(&kit, &other)));
    seen.push(error(journal.status(Some([0x99; 32]))));
    seen.push(error(journal.next_public_key(public_key, Some([0x44; 32]))));
    seen.push(error(journal.next_public_key(plan.next_state.public_key, None)));
    seen.push(error(journal.next_public_key(plan.next_state.public_key, Some(public_key))));
    let mut overspend = plan.clone();
    overspend.outputs[0].value = 11 * KAS;
    seen.push(error(journal.authorize_plan(&kit, &overspend)));
    seen.push(error(Journal::try_open(&fixture.path)));
    drop(journal);
    seen.push(error(Journal::create_with_master(&fixture.path, 2, MASTER)));
    // A damaged record, a damaged stored transaction, a damaged table.
    let pristine = fs::read(&fixture.path).unwrap();
    flip(&fixture.path, SeekFrom::End(-40));
    seen.push(error(Journal::open(&fixture.path).unwrap().pending(public_key)));
    flip(&fixture.path, SeekFrom::Start(record_offset(2, 1) + 5));
    let journal = Journal::open(&fixture.path).unwrap();
    seen.push(error(journal.authorize_plan(&kit, &plan)));
    seen.push(error(journal.status(None)));
    drop(journal);
    for position in [0, COUNT, MASTER_AT, TABLE_TAG, HEADER] {
        fs::write(&fixture.path, &pristine).unwrap();
        flip(&fixture.path, SeekFrom::Start(position));
        seen.push(error(Journal::open(&fixture.path)));
    }

    assert!(seen.len() >= 20);
    for text in &seen {
        for secret in &secrets {
            let hex = hex::encode(secret);
            assert!(!text.to_lowercase().contains(&hex), "a secret in hex: {text}");
            assert!(!text.contains(&format!("{secret:?}")), "a secret as a byte list: {text}");
            assert!(
                !text.contains(&format!("{:?}", &secret[..8]).trim_end_matches(']').to_string()),
                "part of a secret: {text}"
            );
        }
    }
}

#[test]
fn a_restored_snapshot_can_sign_twice_and_the_journal_cannot_know() {
    // This test records limits, not guarantees. A copy of the file taken before a signature has no
    // memory of it. Restoring that copy, or running two copies, lets one key sign two messages.
    // Nothing in a local file can prevent this: never restore an older copy, never run a second
    // writable one.
    let (fixture, kit, .., plan, other) = funded_from_master(2);
    let snapshot = fs::read(&fixture.path).unwrap();
    let first = Journal::open(&fixture.path).unwrap().authorize_plan(&kit, &plan).unwrap();
    fs::write(&fixture.path, &snapshot).unwrap();
    let second = Journal::open(&fixture.path).unwrap().authorize_plan(&kit, &other).unwrap();
    assert_ne!(first.signature, second.signature);

    // The same with a second writable copy beside the first.
    let clone = Fixture::new();
    fs::write(&clone.path, &snapshot).unwrap();
    let third = Journal::open(&clone.path).unwrap().authorize_plan(&kit, &plan).unwrap();
    assert_eq!(third.signature, first.signature);
    assert_ne!(third.signature, second.signature);

    // And the master is in the file as it is, with no encryption. Whoever reads the file derives
    // every key.
    assert_eq!(snapshot[MASTER_AT as usize..TABLE_TAG as usize], MASTER);
}

#[test]
fn a_stopped_chain_stays_stopped() {
    // This test records a limit, not a guarantee. The record of the key that signs next is damaged,
    // as a crash while it is written can leave it. The journal never signs with that key.
    let fixture = Fixture::new();
    let kit = kit();
    let journal = Journal::create_with_master(&fixture.path, 3, MASTER).unwrap();
    let (account, sigscheme) = open_account(&kit, 0x71, journal.head());
    let next_public_key = journal.next_public_key(journal.head(), None).unwrap();
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    let plan =
        spend(&account, &sigscheme, next_public_key, vec![coin.clone()], vec![pay(10 * KAS - FEE)]);
    drop(journal);
    flip(&fixture.path, SeekFrom::Start(record_offset(3, 1) + 40));
    let journal = Journal::open(&fixture.path).unwrap();
    assert_refused!(journal.authorize_plan(&kit, &plan), Error::DamagedSlot);
    assert_refused!(journal.sign_plan(&kit, &plan), Error::DamagedSlot);

    // The controller waits for that key and for no other. Signed with no journal, by that key, the
    // spend passes. Signed by the key after it, the controller refuses it.
    let layout = Raw::honest(&kit, &plan);
    (layout.owner_signed(&kit, slot_key(&MASTER, 1))).assert_accepted(&layout.entries());
    refused_only_by(
        &layout.owner_signed(&kit, slot_key(&MASTER, 2)),
        &layout.entries(),
        AT_CONTROLLER,
    );

    // An account that names the controller directly has no second way. Nothing but that controller
    // spends the account, and only a signature of the key the chain stopped at changes the name the
    // account holds. So the account stays with its stopped chain, for good.
    //
    // Here is the transaction that would repair it, built in full. A controller opened with the
    // head of a fresh journal stands at input 1, beside the account, and signs for the account to
    // name it from now on. The fresh journal does not sign that, and its key stays free. Signed
    // with no journal, the new controller passes and so does the coin. The account refuses: it asks
    // for the controller it names, and that one is not among the inputs.
    //
    // An account that names a recovery policy (kaa-examples-policy-recovery-contract) with this
    // sigscheme for its spend path has a second way. That crate tests it.
    const FRESH: Word = [0xa8; 32];
    let other = Fixture::new();
    let fresh = Journal::create_with_master(&other.path, 3, FRESH).unwrap();
    let replacement = open_ots(&kit, 0x7c, fresh.head());
    let next_public_key = fresh.next_public_key(fresh.head(), None).unwrap();
    let repair =
        (spend(&account, &replacement, next_public_key, vec![coin], vec![pay(10 * KAS - FEE)]))
            .change_controller(replacement.id);
    assert_refused!(
        fresh.authorize_plan(&kit, &repair),
        Error::Devkit(DevkitError::NotNamed(id)) if id == replacement.id
    );
    assert!(!fresh.status(None).unwrap().bound);
    let layout = Raw::honest(&kit, &repair);
    refused_only_by(&layout.owner_signed(&kit, slot_key(&FRESH, 1)), &layout.entries(), AT_ACCOUNT);
}

/// A public test master. A journal made from it protects nothing.
const MASTER: Word = [0xa7; 32];

// The file, as src/journal.rs lays it out.
/// What the file starts with: the crate's name and the version of the format.
const MAGIC: &[u8] = b"kaa-examples-sigscheme-ots-wallet/v1/journal";
/// Where the slot count, the master and the key table's tag start.
const COUNT: u64 = MAGIC.len() as u64;
const MASTER_AT: u64 = COUNT + 4;
const TABLE_TAG: u64 = MASTER_AT + 32;
/// Magic, slot count, master, key table tag.
const HEADER: u64 = TABLE_TAG + 32;
/// The message a record holds: a signing hash.
const MESSAGE: u64 = 32;
/// Free or bound, the message, where the stored transaction starts and its length, the tag.
const RECORD: u64 = 1 + MESSAGE + 8 + 4 + 32;
