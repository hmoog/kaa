//! A walkthrough of an account behind a chain of recovery policies.
//!
//! Every spend slot holds a one-time-signature sigscheme of kaa-examples-sigscheme-ots-contract, a
//! dev-dependency, each with a journal of its own. Neither library knows the other: this example
//! composes them. Each recovery policy hands itself out as a policy, on its spend path or on its
//! recovery path, and the signing library lays the policies between the account and the sigscheme
//! that signs.
//!
//! The account starts out naming a sigscheme directly. That sigscheme signs it over to a recovery
//! policy, which names a second recovery policy for recovery. Then journals are lost: the sigscheme
//! of the second level still pays, and the sigscheme the second level names for recovery repairs
//! both levels.
//!
//! Everything runs offline in Rusty Kaspa's script engine. No transaction is submitted anywhere.
//! The journals are created in a temporary directory from public demo masters: these keys protect
//! nothing.
//!
//! Run it with `cargo run -p kaa-examples-policy-recovery-contract --example chain`.

use std::path::Path;

use argent_runtime::{InputSigScript, TxContext};
use kaa_core_account::{Account, Address, CallerRef};
use kaa_devkit_argent::{Controller, Kit, LiveExt, Spend, TxContextExt};
use kaa_devkit_wallet::{AccountExt, AddressExt, Coin, Live, P2sh, Policy};
use kaa_examples_policy_recovery_contract::{Recovery, RecoveryPolicy, RecoveryPolicyExt};
use kaa_examples_sigscheme_ots_contract::Ots;
use kaa_examples_sigscheme_ots_wallet::Journal;
use kaa_testing::{
    CoinTestExt, ControllerTestExt, FEE, InputSigScriptTestExt, KAS, KitTestExt, LiveTestExt,
    Measurement, ScriptPublicKeyTestExt, TransactionTestExt,
};
use kaspa_addresses::Prefix;
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{ScriptPublicKey, Transaction, TransactionInput, TransactionOutput, UtxoEntry},
};

/// A result of this program: whatever went wrong, to be printed.
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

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

/// A journal of one-time keys and the controller that holds its head.
struct Keys {
    journal: Journal,
    sigscheme: Live<Ots>,
}

impl Keys {
    /// Create a journal of six keys from a public demo master and open the controller for it.
    fn open(kit: &Kit<'_>, work: &Path, tag: u8) -> Result<Self> {
        let journal =
            Journal::create_with_master(&work.join(format!("{tag:02x}.journal")), 6, [tag; 32])?;
        let state = Ots { public_key: journal.head() };
        let funding = Coin::ordinary(tag, RESERVE + FEE);
        let tx = state.genesis(kit, &funding, InputSigScript::ordinary(), RESERVE, &[])?;
        Ok(Self { sigscheme: state.verify_genesis(kit, &tx)?, journal })
    }

    fn id(&self) -> Hash {
        self.sigscheme.id
    }

    /// A spend of `account` for the next key of this journal to sign, with `path` between the
    /// account and this controller. It takes the one `coin`.
    fn spend(&self, account: &Live<Account>, path: Vec<Policy>, coin: &Coin) -> Result<Spend<Ots>> {
        let next = self.journal.next(&self.sigscheme.state)?;
        Ok(Spend::new(account, &self.sigscheme, next).path(path).coins(vec![coin.clone()]))
    }

    /// Have the journal build the transaction of `spend`, run it in the script engine and sign it.
    /// `paid` goes to an ordinary script and the rest of the coin comes back at the account's
    /// address, less the fee. Returns the transaction and the entries it spends.
    fn authorize(
        &self,
        kit: &Kit<'_>,
        spend: &Spend<Ots>,
        paid: u64,
    ) -> Result<(Transaction, Vec<UtxoEntry>)> {
        // The spend lays in the account, the path, this controller and the coin, and the successors
        // of the first three. It signs through the journal when the transaction is built.
        let mut context = TxContext::new().spend(kit, spend, &self.journal)?;
        if paid > 0 {
            context = context.output(ScriptPublicKey::ordinary(), None, paid);
        }
        let context = context.change(spend.account.id, FEE)?;
        Ok((self.journal.authorize(kit, &context)?.transaction, context.entries()))
    }

    /// [`Keys::authorize`], and take the transaction as confirmed: this controller is one key on.
    fn carry_out(
        &mut self,
        kit: &Kit<'_>,
        spend: &Spend<Ots>,
        paid: u64,
    ) -> Result<(Transaction, Vec<UtxoEntry>)> {
        let signed = self.authorize(kit, spend, paid)?;
        self.sigscheme = spend.successors(&signed.0)?.1;
        Ok(signed)
    }

    /// Whether the next key of this journal is still unused.
    fn next_key_is_free(&self) -> Result<bool> {
        Ok(!self.journal.status(Some(self.sigscheme.state.public_key))?.bound)
    }
}

/// Fund a recovery policy that names `spend` and `recovery`, both already open, and return it
/// verified.
fn open_policy(
    kit: &Kit<'_>,
    tag: u8,
    spend: Hash,
    recovery: Recovery,
) -> Result<Live<RecoveryPolicy>> {
    let state = RecoveryPolicy { spend, recovery };
    let funding = Coin::ordinary(tag, RESERVE + FEE);
    let tx = state.genesis(kit, &funding, InputSigScript::ordinary(), RESERVE, &[])?;
    Ok(state.verify_genesis(kit, &tx)?)
}

/// The coin that came back at the account's address: the last output.
fn change(tx: &Transaction) -> Result<Coin> {
    Ok(Coin::from_output(tx, tx.outputs.len() as u32 - 1)?)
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
        "kaa-examples-policy-recovery-contract walkthrough. Offline, public demo keys, nothing is submitted."
    );
    let work = tempfile::tempdir()?;
    let work = work.path();

    step(1, "Read the scripts of the recovery policy and of a sigscheme that signs");
    let scripts = RecoveryPolicy::artifact()?;
    let signing = Ots::artifact()?;
    let kit = Kit::new(&[&scripts, &signing])?;
    println!("   Account: {} bytes (kaa-core-account)", size_of::<Account>());
    println!("   Address: {} bytes (kaa-core-account)", size_of::<Address>());
    println!(
        "   Recovery policy: {} bytes (kaa-examples-policy-recovery-contract)",
        RecoveryPolicy::script_len(&scripts)?
    );
    println!(
        "   One-time-signature sigscheme: {} bytes (kaa-examples-sigscheme-ots-contract)",
        Ots::script_len(&signing)?
    );
    println!("   None of the three libraries depends on another. This example is where they meet.");

    step(2, "An account that names a sigscheme directly");
    let mut first = Keys::open(&kit, work, 0x11)?;
    let initial = Account::try_new(first.id())?;
    let opening = kit.account_genesis(
        &Coin::ordinary(0x61, RESERVE + FEE),
        InputSigScript::ordinary(),
        &initial,
        RESERVE,
        &[],
    )?;
    let account = initial.verify_genesis(&opening)?;
    let address = Address::try_new(account.id)?.p2sh_address(Prefix::Testnet);
    println!("   sigscheme S1, one-time signatures, ID {}", short(&first.id().as_bytes()));
    println!("   account ID {}", short(&account.id.as_bytes()));
    println!("   receive address {address}");
    let coin = kit.deposit(account.id, 0x71, 100 * KAS);
    let spend = first.spend(&account, vec![], &coin)?;
    let (paid, entries) = first.carry_out(&kit, &spend, 10 * KAS)?;
    let direct_bytes = show(&paid, &entries)?;
    println!(
        "   A payment of 10 KAS: the account, the controller that signs, and the coin at its address."
    );
    println!(
        "   Nothing stands between the account and S1. If the journal of S1 is lost, so is the account."
    );
    let (account, coin) = (spend.successors(&paid)?.0, change(&paid)?);

    step(3, "Open two levels of recovery");
    let (mut second, mut third) = (Keys::open(&kit, work, 0x22)?, Keys::open(&kit, work, 0x33)?);
    let level2 = open_policy(&kit, 0x52, second.id(), Recovery::Controller(third.id()))?;
    let level1 = open_policy(&kit, 0x51, first.id(), Recovery::Controller(level2.id))?;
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
    let spend = first.spend(&account, vec![], &coin)?.change_controller(level1.id);
    let (moved, entries) = first.carry_out(&kit, &spend, 0)?;
    show(&moved, &entries)?;
    let (account, coin) = (spend.successors(&moved)?.0, change(&moved)?);
    level1.check_named_by(&kit, &account)?;
    println!("   The account names level 1 now. Its ID stayed, and so did its address: {}", {
        Address::try_new(account.id)?.p2sh_address(Prefix::Testnet) == address
    });

    step(5, "Pay through level 1");
    let spend = first.spend(&account, vec![level1.on_spend_path(&kit)?], &coin)?;
    let (paid, entries) = first.carry_out(&kit, &spend, 10 * KAS)?;
    let behind_bytes = show(&paid, &entries)?;
    println!(
        "   The same payment with one more input and output: level 1 on its spend path, which checks no signature."
    );
    println!("   That level adds {} bytes to the payment.", behind_bytes - direct_bytes);
    let (account, coin) = (spend.successors(&paid)?.0, change(&paid)?);
    let level1 = level1.successor(&level1.state, &paid)?;
    let leaving = first
        .spend(&account, vec![level1.on_spend_path(&kit)?], &coin)?
        .change_controller(first.id());
    let refused = first.authorize(&kit, &leaving, 0).is_err();
    println!(
        "   S1 cannot take the account back out: the account would ask level 1 about a change, and its spend path answers none: {refused}"
    );
    println!("   No key was used for it: {}", first.next_key_is_free()?);

    step(6, "The journal of S1 is lost. S2 still pays");
    let way =
        |level1: &Live<RecoveryPolicy>, level2: &Live<RecoveryPolicy>| -> Result<Vec<Policy>> {
            Ok(vec![level1.on_recovery_path(&kit, &level1.state)?, level2.on_spend_path(&kit)?])
        };
    let spend = second.spend(&account, way(&level1, &level2)?, &coin)?;
    let (paid, entries) = second.carry_out(&kit, &spend, 10 * KAS)?;
    show(&paid, &entries)?;
    println!(
        "   Inputs: the account, level 1 on its recovery path, level 2 on its spend path, S2, the coin at the address."
    );
    println!(
        "   Level 1 comes back as it was, so it asks level 2 about a spend, and level 2 asks S2."
    );
    let (account, coin) = (spend.successors(&paid)?.0, change(&paid)?);
    let level1 = level1.successor(&level1.state, &paid)?;
    let level2 = level2.successor(&level2.state, &paid)?;
    let fresh = Keys::open(&kit, work, 0x1a)?;
    let next = RecoveryPolicy { spend: fresh.id(), ..level1.state };
    let renaming = vec![level1.on_recovery_path(&kit, &next)?, level2.on_spend_path(&kit)?];
    let refused = second.authorize(&kit, &second.spend(&account, renaming, &coin)?, 0).is_err();
    println!(
        "   S2 cannot give level 1 another sigscheme: level 1 would ask level 2 about a change: {refused}"
    );
    let moving =
        second.spend(&account, way(&level1, &level2)?, &coin)?.change_controller(second.id());
    let refused = second.authorize(&kit, &moving, 0).is_err();
    println!("   Nor can it move the account: {refused}");
    println!("   No key was used for either: {}", second.next_key_is_free()?);

    step(7, "S3 gives level 1 a fresh sigscheme");
    let mut fresh = fresh;
    let path =
        vec![level1.on_recovery_path(&kit, &next)?, level2.on_recovery_path(&kit, &level2.state)?];
    let spend = third.spend(&account, path, &coin)?;
    let (repaired, entries) = third.carry_out(&kit, &spend, 0)?;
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
    let level1 = level1.successor(&next, &repaired)?;
    let level2 = level2.successor(&level2.state, &repaired)?;
    println!("   Level 1 names the fresh sigscheme now: {}", level1.state.spend == fresh.id());

    let late = first.spend(&account, vec![level1.on_spend_path(&kit)?], &coin)?;
    let refused = first.authorize(&kit, &late, 10 * KAS).is_err();
    println!(
        "   If the lost journal turns up: asked to pay, its signing library refuses, as level 1 asks the fresh sigscheme: {refused}"
    );
    let spend = fresh.spend(&account, vec![level1.on_spend_path(&kit)?], &coin)?;
    let (paid, entries) = fresh.carry_out(&kit, &spend, 10 * KAS)?;
    show(&paid, &entries)?;
    println!("   The fresh sigscheme pays 10 KAS from the same account and the same address.");
    let (account, coin) = (spend.successors(&paid)?.0, change(&paid)?);
    let level1 = level1.successor(&level1.state, &paid)?;

    step(8, "S3 replaces S2 and itself, in one transaction");
    let (fresh_second, fresh_third) =
        (Keys::open(&kit, work, 0x2b)?, Keys::open(&kit, work, 0x3b)?);
    let second_next = RecoveryPolicy {
        spend: fresh_second.id(),
        recovery: Recovery::Controller(fresh_third.id()),
    };
    let path = vec![
        level1.on_recovery_path(&kit, &level1.state)?,
        level2.on_recovery_path(&kit, &second_next)?,
    ];
    let spend = third.spend(&account, path, &coin)?;
    let (repaired, entries) = third.carry_out(&kit, &spend, 0)?;
    show(&repaired, &entries)?;
    let level2 = level2.successor(&second_next, &repaired)?;
    println!(
        "   Level 2 names fresh sigscheme {} to spend and {} to recover. Level 1 names level 2 as before.",
        short(&level2.state.spend.as_bytes()),
        short(&level2.state.recovery_id().as_bytes())
    );

    step(9, "A level that names no recovery controller is never changed");
    // A level whose recovery slot holds zero: no input carries covenant ID zero. The library
    // refuses the path. Built by hand past the library: an ordinary coin pays the fee at input 0,
    // and the level takes its recovery path at input 1.
    let last = open_policy(&kit, 0x53, fresh.id(), Recovery::Never)?;
    let next = RecoveryPolicy { spend: fresh_second.id(), recovery: Recovery::Never };
    let Err(refusal) = last.on_recovery_path(&kit, &next) else {
        return Err("the library handed out the recovery path of a level that names none".into());
    };
    println!("   The library refuses: {refusal}.");
    let payer = Coin::ordinary(0xb2, KAS);
    let caller_ref = CallerRef::new(0, false).ok_or("a caller reference to input 0")?;
    let signature_script = last.state.recovery_signature_script(&kit, &caller_ref, &next)?;
    let inputs = vec![
        TransactionInput::new_with_compute_budget(payer.outpoint, vec![], 0, 0),
        TransactionInput::new_with_compute_budget(last.coin.outpoint, signature_script, 0, 0),
    ];
    let outputs = vec![
        TransactionOutput::new(payer.utxo.amount - FEE, ScriptPublicKey::ordinary()),
        last.coin.back(next.script_public_key(&kit)?, last.id, 1),
    ];
    let entries = [payer.utxo, last.coin.utxo.clone()];
    let mut tx =
        Transaction::new(TX_VERSION_TOCCATA, inputs, outputs, 0, SUBNETWORK_ID_NATIVE, 0, vec![]);
    tx.sign_ordinary(&entries, 0);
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

/// What the account and each controller hold. Storage mass penalizes small outputs, and a
/// transaction recreates every one it spends.
const RESERVE: u64 = 20 * KAS;
