//! A walkthrough of an account behind a chain of recovery policies, with
//! a key chain of the one-time-signature sigscheme at every level.
//!
//! The scheme is kaa-sigscheme-ots: a controller that holds a chain of
//! one-time keys and is spent by a signature over the whole transaction.
//! It is a sigscheme. It names nobody and knows nothing of this package,
//! and the library of this package knows nothing of it. It is a
//! dev-dependency: this example composes the two. Each recovery
//! policy hands itself out as a policy, on its spend path or on its
//! recovery path, and the signing library lays the policies between the
//! account and the controller that signs.
//!
//! The account starts out naming a key chain directly. That key chain
//! signs it over to a recovery policy. Then key chains are lost and the
//! levels below repair the levels above.
//!
//! Everything runs offline in Rusty Kaspa's script engine. No transaction
//! is submitted anywhere. The journals are created in a temporary
//! directory from public demo masters: these keys protect nothing.
//!
//! Run it with `cargo run --example chain`.

use std::path::Path;

use argent_runtime::{InputSigScript, TxContext};
use kaa_account::{
    Account, AccountState, Coin, Controller, Framework, Output, Policy, Prefix, Result, Word,
    vm::{Budget, Measurement, commit_storage_mass, execute, execute_input},
};
use kaa_policy_closed::{self as closed, Closed, ClosedState};
use kaa_policy_recovery::{Recoverable, RecoverableState, Scripts};
use kaa_sigscheme_ots::{self as ots, Kit, Ots, OtsState, Spend, Wallet};
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    hashing::sighash_type::SIG_HASH_ALL,
    sign::sign_input,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{
        CovenantBinding, MutableTransaction, PopulatedTransaction, ScriptPublicKey, Transaction, TransactionInput,
        TransactionOutpoint, TransactionOutput, UtxoEntry,
    },
};

const KAS: u64 = 100_000_000;
/// What the account and each controller hold. Storage mass penalizes
/// small outputs, and a transaction recreates every one it spends.
const RESERVE: u64 = 20 * KAS;
/// What the closed policy holds. No transaction recreates it, so nothing
/// asks for more. It never moves, so this is gone for good.
const CLOSED_SOMPI: u64 = KAS;
const FEE: u64 = 5_000_000;

/// The x-only public key of the secp256k1 generator. Anyone can sign for
/// it. It stands for every ordinary wallet in this walkthrough.
const ORDINARY_KEY: Word = [
    0x79, 0xbe, 0x66, 0x7e, 0xf9, 0xdc, 0xbb, 0xac, 0x55, 0xa0, 0x62, 0x95, 0xce, 0x87, 0x0b, 0x07, 0x02, 0x9b, 0xfc, 0xdb, 0x2d,
    0xce, 0x28, 0xd9, 0x59, 0xf2, 0x81, 0x5b, 0x16, 0xf8, 0x17, 0x98,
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

/// One kit of each library over the same apps. Each library takes its
/// own. A script is the same bytes through either.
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
    /// Create a journal of six keys from a public demo master and open
    /// the controller for it.
    fn open(kits: &Kits<'_>, work: &Path, tag: u8) -> Result<Self> {
        let journal = Wallet::create_with_master(&work.join(format!("{tag:02x}.journal")), 6, [tag; 32])?;
        let state = OtsState { guard: journal.head() };
        let tx = Ots::genesis(&kits.ots, &funding(tag, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[])?;
        Ok(Self { signer: Ots::verify_genesis(&tx, &kits.ots, &state)?, journal })
    }

    fn id(&self) -> Hash {
        self.signer.id
    }

    /// A transaction of `account` for the next key of this journal to
    /// sign, with `path` between the account and this controller. The
    /// one `coin` comes back at the account's address, less `paid` and the
    /// fee.
    fn plan(&self, kits: &Kits<'_>, account: &Account, path: Vec<Policy>, coin: &Coin, paid: u64) -> Result<Spend> {
        let mut outputs = vec![Output::unbound(coin.utxo.amount - paid - FEE, kits.ots.address_script(account.id)?)];
        if paid > 0 {
            outputs.insert(0, Output::unbound(paid, ordinary_script()));
        }
        Ok(Spend {
            account: account.clone(),
            path,
            repair: false,
            signer: self.signer.clone(),
            next_controller: None,
            next: OtsState { guard: self.journal.previous(self.signer.state.guard, None)? },
            coins: vec![coin.clone()],
            outputs,
            transfers: vec![],
            lock_time: 0,
            beside: vec![],
            output_order: vec![],
        })
    }

    /// Have the journal run `plan` in the script engine and sign it, and
    /// move this controller one key on.
    fn sign(&mut self, kits: &Kits<'_>, plan: &Spend) -> Result<Transaction> {
        let tx = self.journal.authorize(&kits.ots, plan)?.transaction;
        self.signer = plan.successors(&tx)?.1;
        Ok(tx)
    }

    /// Whether the next key of this journal is still unused.
    fn next_key_is_free(&mut self) -> Result<bool> {
        Ok(!self.journal.status(Some(self.signer.state.guard))?.bound)
    }
}

/// Fund a recovery policy that names `spend` and `recovery`, both
/// already open, and return it verified.
fn open_recoverable(kits: &Kits<'_>, tag: u8, spend: Hash, recovery: Hash) -> Result<Recoverable> {
    let state = RecoverableState { spend, recovery };
    let tx = Recoverable::genesis(&kits.rec, &funding(tag, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[])?;
    Recoverable::verify_genesis(&tx, &kits.rec, &state)
}

/// An ordinary payment of `value` to the account's address.
fn deposit(kits: &Kits<'_>, account: Hash, tag: u8, value: u64) -> Result<Coin> {
    let coin = funding(tag, value + FEE);
    let context = TxContext::new().input(coin.outpoint, coin.utxo.clone(), ordinary_unlock(), 0).output(
        kits.rec.address_script(account)?,
        None,
        value,
    );
    let mut tx = kits.rec.build(&context)?;
    commit_storage_mass(&mut tx, std::slice::from_ref(&coin.utxo))?;
    execute(&tx, std::slice::from_ref(&coin.utxo))?;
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
    println!("   every input passed in the script engine under its committed budget: {:?} units", measured.script_units);
    Ok(measured.estimated_tx_bytes)
}

fn main() -> Result<()> {
    println!("kaa-policy-recovery walkthrough. Offline, public demo keys, nothing is submitted.");
    let work = tempfile::tempdir()?;
    let work = work.path();

    step(1, "Compile the framework, the recovery policy and a sigscheme that signs");
    let framework = Framework::compile(&work.join("build"))?;
    let scripts = Scripts::compile(&work.join("build"))?;
    let signing = ots::Scripts::compile(&work.join("build"))?;
    // The closed policy's source is `policy.ag` as well: it gets a build
    // folder of its own.
    let closing = closed::Scripts::compile(&work.join("closed"))?;
    let kits = Kits {
        rec: scripts.kit(&framework, &[&closing.closed, &signing.ots])?,
        ots: signing.kit(&framework, &[&scripts.recoverable, &closing.closed])?,
    };
    for (name, bytes) in framework.script_bytes() {
        println!("   {name}: {bytes} bytes (kaa-account)");
    }
    println!("   Recovery policy: {} bytes (kaa-policy-recovery)", scripts.script_bytes()?);
    println!("   Closed policy: {} bytes (kaa-policy-closed)", closing.script_bytes()?);
    println!("   One-time-signature sigscheme: {} bytes (kaa-sigscheme-ots)", signing.script_bytes()?);
    println!("   None of the three libraries depends on another. This example is where they meet.");

    step(2, "An account that names a key chain directly");
    let mut first = Keys::open(&kits, work, 0x11)?;
    let state = AccountState::naming(first.id());
    let opening = Account::genesis(&kits.rec, &funding(0x61, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[])?;
    let account = Account::verify_genesis(&opening, &kits.rec, &AccountState::naming(first.id()))?;
    let address = kits.rec.receive_address(account.id, Prefix::Testnet)?;
    println!("   key chain 1, controller ID {}", short(&first.id().as_bytes()));
    println!("   account ID {}", short(&account.id.as_bytes()));
    println!("   receive address {address}");
    let coin = deposit(&kits, account.id, 0x71, 100 * KAS)?;
    let plan = first.plan(&kits, &account, vec![], &coin, 10 * KAS)?;
    let paid = first.sign(&kits, &plan)?;
    let direct_bytes = show(&paid, &plan.entries())?;
    println!("   A payment of 10 KAS: the account, the controller that signs, and the coin at its address.");
    println!("   Nothing stands between the account and its key chain. If that journal is lost, so is the account.");
    let (account, coin) = (plan.successors(&paid)?.0, change(&paid)?);

    step(3, "Open three levels of recovery");
    let state = ClosedState {};
    let opening = Closed::genesis(&kits.rec, &funding(0x31, CLOSED_SOMPI + FEE), ordinary_unlock(), &state, CLOSED_SOMPI, &[])?;
    let closed_policy = Closed::verify_genesis(&opening, &kits.rec, &state)?;
    let (mut second, mut third) = (Keys::open(&kits, work, 0x22)?, Keys::open(&kits, work, 0x33)?);
    let level3 = open_recoverable(&kits, 0x53, third.id(), closed_policy.id)?;
    let level2 = open_recoverable(&kits, 0x52, second.id(), level3.id)?;
    let level1 = open_recoverable(&kits, 0x51, first.id(), level2.id)?;
    for (number, level, keys, below) in [
        (1, &level1, &first, "level 2"),
        (2, &level2, &second, "level 3"),
        (3, &level3, &third, "a closed policy that refuses everything"),
    ] {
        println!(
            "   level {number}, controller ID {}: key chain {number} ({}) to spend, {below} to recover",
            short(&level.id.as_bytes()),
            short(&keys.id().as_bytes())
        );
    }
    println!("   A level holds no key. It is spent only beside one of the two controllers it names.");
    println!("   Level 1 names the key chain the account already has. Nothing of the account has moved yet.");

    step(4, "Key chain 1 signs the account over to level 1");
    let plan = Spend { next_controller: Some(level1.id), ..first.plan(&kits, &account, vec![], &coin, 0)? };
    let moved = first.sign(&kits, &plan)?;
    show(&moved, &plan.entries())?;
    let (account, coin) = (plan.successors(&moved)?.0, change(&moved)?);
    level1.check_named_by(&kits.rec, &account)?;
    println!("   The account names level 1 now. Its ID stayed, and so did its address: {}", {
        kits.rec.receive_address(account.id, Prefix::Testnet)? == address
    });

    step(5, "Pay through level 1");
    let plan = first.plan(&kits, &account, vec![level1.spend_policy(&kits.rec)?], &coin, 10 * KAS)?;
    let paid = first.sign(&kits, &plan)?;
    let behind_bytes = show(&paid, &plan.entries())?;
    println!("   The same payment with one more input and output: level 1 on its spend path, which checks no signature.");
    println!("   That level adds {} bytes to the payment.", behind_bytes - direct_bytes);
    let (account, coin) = (plan.successors(&paid)?.0, change(&paid)?);
    let level1 = level1.successor(&level1.state, &paid, 1)?;
    let leaving =
        Spend { next_controller: Some(first.id()), ..first.plan(&kits, &account, vec![level1.spend_policy(&kits.rec)?], &coin, 0)? };
    let refused = first.journal.authorize(&kits.ots, &leaving).is_err();
    println!("   Key chain 1 cannot take the account back out: its signing library refuses that transaction: {refused}");
    println!("   No key was used for it: {}", first.next_key_is_free()?);

    step(6, "Key chain 1 is lost. Level 2 gives level 1 a fresh key chain");
    let mut fresh = Keys::open(&kits, work, 0x1a)?;
    let next = RecoverableState { spend: fresh.id(), recovery: level2.id };
    let path = vec![level1.recovery_policy(&kits.rec, &next)?, level2.spend_policy(&kits.rec)?];
    let plan = Spend { repair: true, ..second.plan(&kits, &account, path, &coin, 0)? };
    let unsaid = second.journal.authorize(&kits.ots, &Spend { repair: false, ..plan.clone() }).is_err();
    println!("   The spend has to say that it is a repair. Asked for it as a payment, the journal refuses: {unsaid}");
    let repaired = second.sign(&kits, &plan)?;
    show(&repaired, &plan.entries())?;
    println!("   Inputs: level 2 on its spend path, the account, level 1 on its recovery path, key chain 2, the coin at the address.");
    println!("   Level 2 holds the input right before it. Level 1 comes back changed, so level 2 stands at input 0.");
    println!("   Key chain 2 signed all of it. Its journal ran the repair in the script engine before it bound a key.");
    let (account, coin) = (plan.successors(&repaired)?.0, change(&repaired)?);
    let at = plan.policy_indexes();
    let level1 = level1.successor(&next, &repaired, at[0])?;
    let level2 = level2.successor(&level2.state, &repaired, at[1])?;
    println!("   Level 1 names the fresh key chain now: {}", level1.state.spend == fresh.id());

    let late = first.plan(&kits, &account, vec![level1.spend_policy(&kits.rec)?], &coin, 10 * KAS)?;
    let refused = first.journal.authorize(&kits.ots, &late).is_err();
    println!("   If the lost journal turns up: asked to pay, it runs the payment and refuses: {refused}");
    let plan = fresh.plan(&kits, &account, vec![level1.spend_policy(&kits.rec)?], &coin, 10 * KAS)?;
    let paid = fresh.sign(&kits, &plan)?;
    show(&paid, &plan.entries())?;
    println!("   The fresh key chain pays 10 KAS from the same account and the same address.");
    let (account, coin) = (plan.successors(&paid)?.0, change(&paid)?);
    let level1 = level1.successor(&level1.state, &paid, 1)?;

    step(7, "Key chains 1 and 2 are both lost. Level 3 repairs both levels in one transaction");
    let (fresh_first, fresh_second) = (Keys::open(&kits, work, 0x1b)?, Keys::open(&kits, work, 0x2b)?);
    let first_next = RecoverableState { spend: fresh_first.id(), recovery: level2.id };
    let second_next = RecoverableState { spend: fresh_second.id(), recovery: level3.id };
    let path = vec![
        level1.recovery_policy(&kits.rec, &first_next)?,
        level2.recovery_policy(&kits.rec, &second_next)?,
        level3.spend_policy(&kits.rec)?,
    ];
    let plan = Spend { repair: true, ..third.plan(&kits, &account, path, &coin, 0)? };
    let repaired = third.sign(&kits, &plan)?;
    show(&repaired, &plan.entries())?;
    println!(
        "   Inputs: level 3 on its spend path, the account, levels 1 and 2 on their recovery paths, key chain 3, the coin at the address."
    );
    println!("   Level 2 among the inputs is all that level 1's recovery path asks for, so one signature repairs both.");
    let at = plan.policy_indexes();
    let level1 = level1.successor(&first_next, &repaired, at[0])?;
    let level2 = level2.successor(&second_next, &repaired, at[1])?;
    let level3 = level3.successor(&level3.state, &repaired, at[2])?;
    println!(
        "   Level 1 names fresh key chain {}, level 2 names fresh key chain {}.",
        short(&level1.state.spend.as_bytes()),
        short(&level2.state.spend.as_bytes())
    );

    step(8, "Nothing repairs the last level");
    // Built by hand: an ordinary coin pays the fee at input 0, level 3
    // takes its recovery path at input 1, and the closed policy it names
    // stands at input 2 with the only witness its script has.
    let next = RecoverableState { spend: fresh.id(), recovery: closed_policy.id };
    let payer = funding(0xb2, KAS);
    let inputs = [
        (&payer, vec![]),
        (&level3.coin, Recoverable::unlock_recovery(&kits.rec, &level3.state, &next)?),
        (&closed_policy.coin, Closed::unlock(&kits.rec, &closed_policy.state)?),
    ];
    let outputs = vec![
        TransactionOutput::new(payer.utxo.amount - FEE, ordinary_script()),
        TransactionOutput::with_covenant(
            level3.coin.utxo.amount,
            Recoverable::script(&kits.rec, &next)?,
            Some(CovenantBinding::new(1, level3.id)),
        ),
        TransactionOutput::with_covenant(
            closed_policy.coin.utxo.amount,
            closed_policy.coin.utxo.script_public_key.clone(),
            Some(CovenantBinding::new(2, closed_policy.id)),
        ),
    ];
    let entries: Vec<UtxoEntry> = inputs.iter().map(|(coin, _)| coin.utxo.clone()).collect();
    let spent =
        inputs.iter().map(|(coin, unlock)| TransactionInput::new_with_compute_budget(coin.outpoint, unlock.clone(), 0, 0)).collect();
    let mut tx = Transaction::new(TX_VERSION_TOCCATA, spent, outputs, 0, SUBNETWORK_ID_NATIVE, 0, vec![]);
    tx.inputs[0].signature_script = sign_input(&PopulatedTransaction::new(&tx, entries.clone()), 0, &generator_secret(), SIG_HASH_ALL);
    tx.finalize();
    let run = |index: usize| execute_input(&tx, &entries, index, Budget::Unlimited);
    run(0).map_err(|error| format!("the ordinary coin did not pass: {error}"))?;
    run(1).map_err(|error| format!("level 3 did not pass: {error}"))?;
    println!("   Level 3 takes its recovery path beside the closed policy it names. Its own script passes.");
    let Err(refusal) = run(2) else {
        return Err("the closed policy passed in the script engine".into());
    };
    println!("   The closed policy is refused by the script engine: {refusal}");
    println!("   One refused input makes the transaction invalid. If key chain 3 is lost, level 3 stays as it is.");

    println!("\nLocal execution in the script engine only. See docs/security.md for what is and is not established.");
    Ok(())
}
