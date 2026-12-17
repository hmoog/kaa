//! A walkthrough of an account behind a chain of recovery policies.
//!
//! Every spend slot holds a one-time-signature sigscheme of kaa-examples-sigscheme-ots, a
//! dev-dependency, each with a journal of its own. Neither library knows the other: this example
//! composes them. Each recovery policy hands itself out as a policy, on its spend path or on its
//! recovery path, and the signing library lays the policies between the account and the sigscheme
//! that signs.
//!
//! The account starts out naming a sigscheme directly. That sigscheme signs it over to a recovery
//! policy, which names a second recovery policy for recovery. Then journals are lost: the
//! sigscheme of the second level still pays, and the sigscheme the second level names for recovery
//! repairs both levels.
//!
//! Everything runs offline in Rusty Kaspa's script engine. No transaction is submitted anywhere.
//! The journals are created in a temporary directory from public demo masters: these keys protect
//! nothing.
//!
//! Run it with `cargo run -p kaa-examples-policy-recovery --example chain`.

use std::path::Path;

use argent_runtime::{InputSigScript, TxContext};
use kaa_core_account::{Account, Address, Request};
use kaa_devkit_argent::{AccountCoinExt, Controller, Kit, TxContextExt};
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh, Policy, Result, TransactionExt, Word};
use kaa_examples_policy_recovery::{Recoverable, RecoverableState, Recovery};
use kaa_examples_sigscheme_ots::{self as ots, Ots, OtsState, Spend, Wallet};
use kaa_testing::{Measurement, TransactionTestExt};
use kaspa_addresses::Prefix;
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    hashing::sighash_type::SIG_HASH_ALL,
    sign::sign_input,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{
        CovenantBinding, MutableTransaction, PopulatedTransaction, ScriptPublicKey, Transaction,
        TransactionInput, TransactionOutpoint, TransactionOutput, UtxoEntry,
    },
};

const KAS: u64 = 100_000_000;
/// What the account and each controller hold. Storage mass penalizes small outputs, and a
/// transaction recreates every one it spends.
const RESERVE: u64 = 20 * KAS;
const FEE: u64 = 5_000_000;

/// The x-only public key of the secp256k1 generator. Anyone can sign for it. It stands for every
/// ordinary wallet in this walkthrough.
const ORDINARY_KEY: Word = [
    0x79, 0xbe, 0x66, 0x7e, 0xf9, 0xdc, 0xbb, 0xac, 0x55, 0xa0, 0x62, 0x95, 0xce, 0x87, 0x0b, 0x07,
    0x02, 0x9b, 0xfc, 0xdb, 0x2d, 0xce, 0x28, 0xd9, 0x59, 0xf2, 0x81, 0x5b, 0x16, 0xf8, 0x17, 0x98,
];

/// The script of that key: anyone can spend it.
fn ordinary_script() -> ScriptPublicKey {
    let mut script = vec![0x20];
    script.extend(ORDINARY_KEY);
    script.push(0xac);
    ScriptPublicKey::from_vec(0, script)
}

fn funding(tag: u8, value: u64) -> Coin {
    Coin {
        outpoint: TransactionOutpoint::new(Hash::from_bytes([tag; 32]), 0),
        utxo: UtxoEntry::new(value, ordinary_script(), 1, false, None),
    }
}

/// The secret of the generator key: the number one.
fn generator_secret() -> [u8; 32] {
    let mut secret = [0; 32];
    secret[31] = 1;
    secret
}

fn generator_signs(tx: &MutableTransaction<Transaction>, index: usize) -> Vec<u8> {
    sign_input(&tx.as_verifiable(), index, &generator_secret(), SIG_HASH_ALL)
}

fn ordinary_unlock() -> InputSigScript<'static> {
    InputSigScript::with_transaction(generator_signs)
}

fn kas(sompi: u64) -> String {
    let text = format!("{}.{:08}", sompi / KAS, sompi % KAS);
    format!("{} KAS", text.trim_end_matches('0').trim_end_matches('.'))
}

fn short(word: &[u8]) -> String {
    let hex: String = word[..6].iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{hex}..")
}

fn step(number: usize, title: &str) {
    println!("\n{number}. {title}");
}

/// One kit of each library over the same apps. Each library takes its own. A script is the same
/// bytes through either.
struct Kits<'a> {
    rec: Kit<'a>,
    ots: Kit<'a>,
}

/// A journal of one-time keys and the controller that holds its head.
struct Keys {
    journal: Wallet,
    signer: Ots,
}

impl Keys {
    /// Create a journal of six keys from a public demo master and open the controller for it.
    fn open(kits: &Kits<'_>, work: &Path, tag: u8) -> Result<Self> {
        let journal =
            Wallet::create_with_master(&work.join(format!("{tag:02x}.journal")), 6, [tag; 32])?;
        let state = OtsState { guard: journal.head() };
        let tx = Ots::genesis(
            &kits.ots,
            &funding(tag, RESERVE + FEE),
            ordinary_unlock(),
            &state,
            RESERVE,
            &[],
        )?;
        Ok(Self { signer: Ots::verify_genesis(&tx, &kits.ots, &state)?, journal })
    }

    fn id(&self) -> Hash {
        self.signer.id
    }

    /// A spend of `account` for the next key of this journal to sign, with `path` between the
    /// account and this controller. It takes the one `coin`.
    fn spend(&self, account: &AccountCoin, path: Vec<Policy>, coin: &Coin) -> Result<Spend> {
        let next = OtsState { guard: self.journal.previous(self.signer.state.guard, None)? };
        Ok(account.spend(self.signer.clone(), next).path(path).coins(vec![coin.clone()]))
    }

    /// Have the journal build the transaction of `spend`, run it in the script engine and sign it.
    /// `paid` goes to an ordinary script and the rest of the coin comes back at the account's
    /// address, less the fee. Returns the transaction and the entries it spends.
    fn authorize(
        &self,
        kits: &Kits<'_>,
        spend: &Spend,
        paid: u64,
    ) -> Result<(Transaction, Vec<UtxoEntry>)> {
        // The spend lays in the account, the path, this controller and the coin, and the successors
        // of the first three. It signs through the journal when the transaction is built.
        let mut context = spend.append(TxContext::new(), &kits.ots, self.journal.signer())?;
        if paid > 0 {
            context = context.output(ordinary_script(), None, paid);
        }
        let taken: u64 = spend.coins.iter().map(|coin| coin.utxo.amount).sum();
        let context = context.output(
            kits.ots.framework.address(spend.account.id)?.script_public_key(),
            None,
            taken - paid - FEE,
        );
        Ok((self.journal.authorize(&kits.ots, &context)?.transaction, context.entries()))
    }

    /// [`Keys::authorize`], and move this controller one key on.
    fn sign(
        &mut self,
        kits: &Kits<'_>,
        spend: &Spend,
        paid: u64,
    ) -> Result<(Transaction, Vec<UtxoEntry>)> {
        let signed = self.authorize(kits, spend, paid)?;
        self.signer = spend.successors(&signed.0)?.1;
        Ok(signed)
    }

    /// Whether the next key of this journal is still unused.
    fn next_key_is_free(&self) -> Result<bool> {
        Ok(!self.journal.status(Some(self.signer.state.guard))?.bound)
    }
}

/// `level` after `tx` spent it and left it holding `next`: its successor is bound to its input.
fn after(level: &Recoverable, next: &RecoverableState, tx: &Transaction) -> Result<Recoverable> {
    level.successor(next, tx, tx.input_index(&level.coin.outpoint)?)
}

/// Fund a recovery policy that names `spend` and `recovery`, both already open, and return it
/// verified.
fn open_recoverable(
    kits: &Kits<'_>,
    tag: u8,
    spend: Hash,
    recovery: Recovery,
) -> Result<Recoverable> {
    let state = RecoverableState { spend, recovery };
    let tx = Recoverable::genesis(
        &kits.rec,
        &funding(tag, RESERVE + FEE),
        ordinary_unlock(),
        &state,
        RESERVE,
        &[],
    )?;
    Recoverable::verify_genesis(&tx, &kits.rec, &state)
}

/// An ordinary payment of `value` to the account's address.
fn deposit(kits: &Kits<'_>, account: Hash, tag: u8, value: u64) -> Result<Coin> {
    let coin = funding(tag, value + FEE);
    let context = TxContext::new()
        .input(coin.outpoint, coin.utxo.clone(), ordinary_unlock(), 0)
        .output(kits.rec.framework.address(account)?.script_public_key(), None, value);
    let mut tx = kits.rec.build(&context)?;
    tx.commit_storage_mass(std::slice::from_ref(&coin.utxo))?;
    tx.execute(std::slice::from_ref(&coin.utxo))?;
    Coin::from_output(&tx, 0)
}

/// The coin that came back at the account's address: the last output.
fn change(tx: &Transaction) -> Result<Coin> {
    Coin::from_output(tx, tx.outputs.len() as u32 - 1)
}

fn show(tx: &Transaction, entries: &[UtxoEntry]) -> Result<u64> {
    let measured = Measurement::take(tx, entries)?;
    println!(
        "   {} inputs, {} outputs, {} bytes, fee {}, relay floor {} sompi",
        measured.inputs,
        measured.outputs,
        measured.estimated_tx_bytes,
        kas(measured.fee_sompi),
        measured.relay_fee_floor_sompi
    );
    println!(
        "   every input passed in the script engine under its committed budget: {:?} units",
        measured.script_units
    );
    Ok(measured.estimated_tx_bytes)
}

fn main() -> Result<()> {
    println!(
        "kaa-examples-policy-recovery walkthrough. Offline, public demo keys, nothing is submitted."
    );
    let work = tempfile::tempdir()?;
    let work = work.path();

    step(1, "Compile the recovery policy and a sigscheme that signs");
    let scripts = Recoverable::CONTRACTS.compile(&work.join("build"))?;
    let signing = ots::Ots::CONTRACTS.compile(&work.join("build"))?;
    let kits =
        Kits { rec: scripts.kit(&[&signing.artifact])?, ots: signing.kit(&[&scripts.artifact])? };
    println!("   Account: {} bytes (kaa-core-account)", size_of::<Account>());
    println!("   Address: {} bytes (kaa-core-account)", size_of::<Address>());
    println!("   Recovery policy: {} bytes (kaa-examples-policy-recovery)", scripts.script_len()?);
    println!(
        "   One-time-signature sigscheme: {} bytes (kaa-examples-sigscheme-ots)",
        signing.script_len()?
    );
    println!("   None of the three libraries depends on another. This example is where they meet.");

    step(2, "An account that names a sigscheme directly");
    let mut first = Keys::open(&kits, work, 0x11)?;
    let initial = kits.rec.framework.account(first.id())?;
    let opening = AccountCoin::genesis(
        &kits.rec,
        &funding(0x61, RESERVE + FEE),
        ordinary_unlock(),
        &initial,
        RESERVE,
        &[],
    )?;
    let account = AccountCoin::verify_genesis(&opening, &kits.rec.framework.account(first.id())?)?;
    let address = kits.rec.framework.address(account.id)?.p2sh(Prefix::Testnet);
    println!("   sigscheme S1, one-time signatures, ID {}", short(&first.id().as_bytes()));
    println!("   account ID {}", short(&account.id.as_bytes()));
    println!("   receive address {address}");
    let coin = deposit(&kits, account.id, 0x71, 100 * KAS)?;
    let spend = first.spend(&account, vec![], &coin)?;
    let (paid, entries) = first.sign(&kits, &spend, 10 * KAS)?;
    let direct_bytes = show(&paid, &entries)?;
    println!(
        "   A payment of 10 KAS: the account, the controller that signs, and the coin at its address."
    );
    println!(
        "   Nothing stands between the account and S1. If the journal of S1 is lost, so is the account."
    );
    let (account, coin) = (spend.successors(&paid)?.0, change(&paid)?);

    step(3, "Open two levels of recovery");
    let (mut second, mut third) = (Keys::open(&kits, work, 0x22)?, Keys::open(&kits, work, 0x33)?);
    let level2 = open_recoverable(&kits, 0x52, second.id(), Recovery::Controller(third.id()))?;
    let level1 = open_recoverable(&kits, 0x51, first.id(), Recovery::Controller(level2.id))?;
    println!(
        "   level 1, policy ID {}: S1 ({}) to spend, level 2 to recover",
        short(&level1.id.as_bytes()),
        short(&first.id().as_bytes())
    );
    println!(
        "   level 2, policy ID {}: S2 ({}) to spend, S3 ({}) to recover",
        short(&level2.id.as_bytes()),
        short(&second.id().as_bytes()),
        short(&third.id().as_bytes())
    );
    println!(
        "   A level holds no key. It asks one of the two controllers it names: about a spend, or about a change."
    );
    println!(
        "   S1 spends. S2 spends when S1 is lost. S3 is the one sigscheme that changes a level or moves the account."
    );

    step(4, "S1 signs the account over to level 1");
    let spend = first.spend(&account, vec![], &coin)?.next_controller(Some(level1.id));
    let (moved, entries) = first.sign(&kits, &spend, 0)?;
    show(&moved, &entries)?;
    let (account, coin) = (spend.successors(&moved)?.0, change(&moved)?);
    level1.check_named_by(&kits.rec, &account)?;
    println!("   The account names level 1 now. Its ID stayed, and so did its address: {}", {
        kits.rec.framework.address(account.id)?.p2sh(Prefix::Testnet) == address
    });

    step(5, "Pay through level 1");
    let spend = first.spend(&account, vec![level1.spend_policy(&kits.rec)?], &coin)?;
    let (paid, entries) = first.sign(&kits, &spend, 10 * KAS)?;
    let behind_bytes = show(&paid, &entries)?;
    println!(
        "   The same payment with one more input and output: level 1 on its spend path, which checks no signature."
    );
    println!("   That level adds {} bytes to the payment.", behind_bytes - direct_bytes);
    let (account, coin) = (spend.successors(&paid)?.0, change(&paid)?);
    let level1 = after(&level1, &level1.state, &paid)?;
    let leaving = first
        .spend(&account, vec![level1.spend_policy(&kits.rec)?], &coin)?
        .next_controller(Some(first.id()));
    let refused = first.authorize(&kits, &leaving, 0).is_err();
    println!(
        "   S1 cannot take the account back out: the account would ask level 1 about a change, and its spend path answers none: {refused}"
    );
    println!("   No key was used for it: {}", first.next_key_is_free()?);

    step(6, "The journal of S1 is lost. S2 still pays");
    let way = |level1: &Recoverable, level2: &Recoverable| -> Result<Vec<Policy>> {
        Ok(vec![level1.recovery_policy(&kits.rec, &level1.state)?, level2.spend_policy(&kits.rec)?])
    };
    let spend = second.spend(&account, way(&level1, &level2)?, &coin)?;
    let (paid, entries) = second.sign(&kits, &spend, 10 * KAS)?;
    show(&paid, &entries)?;
    println!(
        "   Inputs: the account, level 1 on its recovery path, level 2 on its spend path, S2, the coin at the address."
    );
    println!(
        "   Level 1 comes back as it was, so it asks level 2 about a spend, and level 2 asks S2."
    );
    let (account, coin) = (spend.successors(&paid)?.0, change(&paid)?);
    let level1 = after(&level1, &level1.state, &paid)?;
    let level2 = after(&level2, &level2.state, &paid)?;
    let fresh = Keys::open(&kits, work, 0x1a)?;
    let next = RecoverableState { spend: fresh.id(), ..level1.state };
    let renaming = vec![level1.recovery_policy(&kits.rec, &next)?, level2.spend_policy(&kits.rec)?];
    let refused = second.authorize(&kits, &second.spend(&account, renaming, &coin)?, 0).is_err();
    println!(
        "   S2 cannot give level 1 another sigscheme: level 1 would ask level 2 about a change: {refused}"
    );
    let moving =
        second.spend(&account, way(&level1, &level2)?, &coin)?.next_controller(Some(second.id()));
    let refused = second.authorize(&kits, &moving, 0).is_err();
    println!("   Nor can it move the account: {refused}");
    println!("   No key was used for either: {}", second.next_key_is_free()?);

    step(7, "S3 gives level 1 a fresh sigscheme");
    let mut fresh = fresh;
    let path = vec![
        level1.recovery_policy(&kits.rec, &next)?,
        level2.recovery_policy(&kits.rec, &level2.state)?,
    ];
    let spend = third.spend(&account, path, &coin)?;
    let (repaired, entries) = third.sign(&kits, &spend, 0)?;
    show(&repaired, &entries)?;
    println!(
        "   Inputs: the account, levels 1 and 2 on their recovery paths, S3, the coin at the address."
    );
    println!(
        "   Level 1 is changed, so it asks level 2 about a change, and level 2 passes that on to S3."
    );
    println!(
        "   S3 signed all of it. Its journal ran the repair in the script engine before it bound a key."
    );
    let (account, coin) = (spend.successors(&repaired)?.0, change(&repaired)?);
    let level1 = after(&level1, &next, &repaired)?;
    let level2 = after(&level2, &level2.state, &repaired)?;
    println!("   Level 1 names the fresh sigscheme now: {}", level1.state.spend == fresh.id());

    let late = first.spend(&account, vec![level1.spend_policy(&kits.rec)?], &coin)?;
    let refused = first.authorize(&kits, &late, 10 * KAS).is_err();
    println!(
        "   If the lost journal turns up: asked to pay, its signing library refuses, as level 1 asks the fresh sigscheme: {refused}"
    );
    let spend = fresh.spend(&account, vec![level1.spend_policy(&kits.rec)?], &coin)?;
    let (paid, entries) = fresh.sign(&kits, &spend, 10 * KAS)?;
    show(&paid, &entries)?;
    println!("   The fresh sigscheme pays 10 KAS from the same account and the same address.");
    let (account, coin) = (spend.successors(&paid)?.0, change(&paid)?);
    let level1 = after(&level1, &level1.state, &paid)?;

    step(8, "S3 replaces S2 and itself, in one transaction");
    let (fresh_second, fresh_third) =
        (Keys::open(&kits, work, 0x2b)?, Keys::open(&kits, work, 0x3b)?);
    let second_next = RecoverableState {
        spend: fresh_second.id(),
        recovery: Recovery::Controller(fresh_third.id()),
    };
    let path = vec![
        level1.recovery_policy(&kits.rec, &level1.state)?,
        level2.recovery_policy(&kits.rec, &second_next)?,
    ];
    let spend = third.spend(&account, path, &coin)?;
    let (repaired, entries) = third.sign(&kits, &spend, 0)?;
    show(&repaired, &entries)?;
    let level2 = after(&level2, &second_next, &repaired)?;
    println!(
        "   Level 2 names fresh sigscheme {} to spend and {} to recover. Level 1 names level 2 as before.",
        short(&level2.state.spend.as_bytes()),
        short(&level2.state.recovery_id().as_bytes())
    );

    step(9, "A level that names no recovery controller is never changed");
    // A level whose recovery slot holds zero: no input carries covenant ID zero. The library
    // refuses the path. Built by hand past the library: an ordinary coin pays the fee at input 0,
    // and the level takes its recovery path at input 1.
    let last = open_recoverable(&kits, 0x53, fresh.id(), Recovery::Never)?;
    let next = RecoverableState { spend: fresh_second.id(), recovery: Recovery::Never };
    let Err(refusal) = last.recovery_policy(&kits.rec, &next) else {
        return Err("the library handed out the recovery path of a level that names none".into());
    };
    println!("   The library refuses: {refusal}.");
    let payer = funding(0xb2, KAS);
    let request = Request::new(0, false).ok_or("a request of input 0")?;
    let inputs = [
        (&payer, vec![]),
        (&last.coin, Recoverable::unlock_recovery(&kits.rec, &last.state, &request, &next)?),
    ];
    let outputs = vec![
        TransactionOutput::new(payer.utxo.amount - FEE, ordinary_script()),
        TransactionOutput::with_covenant(
            last.coin.utxo.amount,
            Recoverable::script(&kits.rec, &next)?,
            Some(CovenantBinding::new(1, last.id)),
        ),
    ];
    let entries: Vec<UtxoEntry> = inputs.iter().map(|(coin, _)| coin.utxo.clone()).collect();
    let spent = inputs
        .iter()
        .map(|(coin, unlock)| {
            TransactionInput::new_with_compute_budget(coin.outpoint, unlock.clone(), 0, 0)
        })
        .collect();
    let mut tx =
        Transaction::new(TX_VERSION_TOCCATA, spent, outputs, 0, SUBNETWORK_ID_NATIVE, 0, vec![]);
    tx.inputs[0].signature_script = sign_input(
        &PopulatedTransaction::new(&tx, entries.clone()),
        0,
        &generator_secret(),
        SIG_HASH_ALL,
    );
    tx.finalize();
    let run = |index: usize| tx.run(&entries, index);
    run(0).map_err(|error| format!("the ordinary coin did not pass: {error}"))?;
    let Err(refusal) = run(1) else {
        return Err("a level that names no recovery controller took its recovery path".into());
    };
    println!(
        "   Past the library, the script engine refuses that level, beside an ordinary coin: {refusal}"
    );
    println!(
        "   One refused input makes the transaction invalid. Such a level keeps its sigscheme for good."
    );

    println!(
        "\nShown here by local execution only. See docs/security.md for what is shown, assumed and not verified."
    );
    Ok(())
}
