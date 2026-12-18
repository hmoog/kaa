//! A walkthrough of an account that names a one-time-signature sigscheme directly: open the
//! sigscheme and the account, receive, pay, receive and pay KCC-20 tokens, and hand the account to
//! another key chain.
//!
//! Everything runs offline in Rusty Kaspa's script engine. No transaction is submitted anywhere.
//! The journals are created in a temporary directory from public demo masters: these keys protect
//! nothing.
//!
//! The token is the KCC-20 reference implementation's public-mint program, read from the
//! `kcc20-reference` checkout under `upstream/`.
//!
//! The same sigscheme behind a recovery policy, and a chain of such policies, is walked through in
//! kaa-examples-policy-recovery-contract's example `chain`.

use argent_runtime::{EntryCall, InputSigScript, TxContext, args, state};
use kaa_core_account::{Account, Address};
use kaa_devkit_argent::{
    Controller, Kit, Spend, TxContextExt,
    kcc20::{Token, TokenCoin, TokenOutput, TokenState, Transfer},
};
use kaa_devkit_wallet::{AccountExt, AddressExt, Coin, Live, P2sh, TransactionExt, Word};
use kaa_examples_sigscheme_ots_contract::Ots;
use kaa_examples_sigscheme_ots_wallet::Journal;
use kaa_testing::{
    CoinTestExt, ControllerTestExt, FEE, GENERATOR_SECRET, InputSigScriptTestExt, KAS, KitTestExt,
    LiveTestExt, Measurement, MutableTransactionTestExt, ScriptPublicKeyTestExt, TokenStateTestExt,
    TokenTestExt, TransactionTestExt,
};
use kaspa_addresses::Prefix;
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, Transaction, UtxoEntry},
};

/// A result of this program: whatever went wrong, to be printed.
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn kas(sompi: u64) -> String {
    let text = format!("{}.{:08}", sompi / KAS, sompi % KAS);
    format!("{} KAS", text.trim_end_matches('0').trim_end_matches('.'))
}

fn short(word: &[u8]) -> String {
    format!("{}..", hex::encode(&word[..6]))
}

fn step(number: usize, title: &str) {
    println!("\n{number}. {title}");
}

fn open_ots(kit: &Kit<'_>, tag: u8, public_key: Word) -> Result<Live<Ots>> {
    let state = Ots { public_key };
    let funding = Coin::ordinary(tag, RESERVE + FEE);
    let tx = state.genesis(kit, &funding, InputSigScript::ordinary(), RESERVE, &[])?;
    Ok(state.verify_genesis(kit, &tx)?)
}

/// An ordinary payment of `value` to the account's address, run in the script engine.
fn deposit(kit: &Kit<'_>, account: Hash, tag: u8, value: u64) -> Result<Coin> {
    let (tx, spent) = kit.deposit_tx(account, tag, value);
    tx.execute(&[spent])?;
    Ok(Coin::from_output(&tx, 0)?)
}

/// Launch a token of the reference program and mint 500 to the ordinary key. The minter is public:
/// it asks nobody.
fn mint_to_ordinary_key(kit: &Kit<'_>, token: &Token) -> Result<TokenCoin> {
    let app = token.actor().split("::").next().unwrap_or_default();
    let (minter, seed) = (format!("{app}::PublicMint"), format!("{app}::TokenSeed"));
    let state = TokenState::key_held(&GENERATOR_SECRET, 500);
    let allowance = |remaining: i64| {
        state! {
            remaining: remaining,
            mint_amount: 1_000_000i64,
            owner: state.owner,
            extension_commitment: [0u8; 32]
        }
    };
    let coin = Coin::ordinary(0xa1, 2 * KAS + FEE);
    let launch = TxContext::new()
        .input(coin.outpoint, coin.utxo.clone(), InputSigScript::ordinary(), 0)
        .actor_genesis_output(0, "launch::token", minter.as_str(), allowance(21_000_000), KAS)
        .actor_genesis_output(
            0,
            "launch::token",
            seed.as_str(),
            state! { owner: state.owner, extension_commitment: [0u8; 32] },
            KAS,
        );
    let launched = Coin::from_output(&kit.build(&launch)?, 0)?;
    let token_id = launched.utxo.covenant_id.ok_or("the minter carries a covenant ID")?;

    let coin = Coin::ordinary(0xa2, TOKEN_SOMPI + FEE);
    let binding = CovenantBinding::new(0, token_id);
    let mint = TxContext::new()
        .actor_input(
            minter.as_str(),
            allowance(21_000_000),
            EntryCall::new("mint").args(args![state.values()?]),
            launched.outpoint,
            launched.utxo.clone(),
            0,
        )
        .input(coin.outpoint, coin.utxo.clone(), InputSigScript::ordinary(), 0)
        .actor_output(minter.as_str(), allowance(21_000_000 - 500), binding, launched.utxo.amount)
        .actor_output(token.actor(), state.values()?, binding, TOKEN_SOMPI);
    let tx = kit.build(&mint)?;
    tx.execute(&[launched.utxo, coin.utxo])?;
    Ok(TokenCoin { coin: Coin::from_output(&tx, 1)?, state })
}

/// An ordinary KCC-20 transfer: the ordinary key signs `from` over to `to`.
fn key_transfer(
    kit: &Kit<'_>,
    token: &Token,
    from: &TokenCoin,
    to: TokenState,
) -> Result<(Transaction, Vec<UtxoEntry>)> {
    let coin = Coin::ordinary(0xa3, KAS + FEE);
    let next = vec![to.values()?];
    let call = EntryCall::new("transfer").args_with(|tx, index| {
        // The path byte, then the signature and its type without the push.
        let mut witness = vec![Transfer::PATH_NORMAL];
        witness.extend(tx.signature_by(index, &GENERATOR_SECRET));
        args![next.clone(), witness]
    });
    let context = TxContext::new()
        .actor_input(
            token.actor(),
            from.state.values()?,
            call,
            from.coin.outpoint,
            from.coin.utxo.clone(),
            0,
        )
        .input(coin.outpoint, coin.utxo.clone(), InputSigScript::ordinary(), 0)
        .actor_output(
            token.actor(),
            to.values()?,
            CovenantBinding::new(0, from.token_id()?),
            from.coin.utxo.amount,
        )
        .output(ScriptPublicKey::ordinary(), None, KAS);
    let mut tx = kit.build(&context)?;
    let entries = vec![from.coin.utxo.clone(), coin.utxo];
    tx.commit_storage_mass(&entries)?;
    tx.execute(&entries)?;
    Ok((tx, entries))
}

fn show(tx: &Transaction, entries: &[UtxoEntry]) -> Result<()> {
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
    Ok(())
}

fn main() -> Result<()> {
    println!(
        "kaa-examples-sigscheme-ots-wallet walkthrough. Offline, public demo keys, nothing is submitted."
    );
    let work = tempfile::tempdir()?;

    step(1, "Read the script of the one-time-signature sigscheme");
    let ots = Ots::artifact()?;
    // The token program is somebody else's. Its source is compiled here and taken only if the
    // result is the program its checkout publishes.
    let token = Token::rebuild(&work.path().join("token"));
    let kit = Kit::holding(&[&ots], &[&token])?;
    println!("   Account: {} bytes (kaa-core-account)", size_of::<Account>());
    println!("   Address: {} bytes (kaa-core-account)", size_of::<Address>());
    println!("   One-time-signature sigscheme: {} bytes (this crate)", Ots::script_len(&ots)?);

    step(2, "Create a signing journal with six one-time keys");
    let journal = Journal::create_with_master(&work.path().join("first.journal"), 6, FIRST_MASTER)?;
    println!("   head of the key chain {}", short(&journal.head()));
    println!("   The journal binds each key to one message before a signature leaves it.");

    step(
        3,
        "Open a one-time-signature sigscheme that holds the head of the key chain, and verify it",
    );
    let sigscheme = open_ots(&kit, 0x41, journal.head())?;
    println!("   sigscheme ID {}", short(&sigscheme.id.as_bytes()));
    println!("   It verifies the one-time signatures. It names no controller: it is a sigscheme.");

    step(4, "Open the account that names the sigscheme, and verify it");
    let state = Account::try_new(sigscheme.id)?;
    let opening = kit.account_genesis(
        &Coin::ordinary(0x61, RESERVE + FEE),
        InputSigScript::ordinary(),
        &state,
        RESERVE,
        &[],
    )?;
    let account = state.verify_genesis(&opening)?;
    let address = Address::try_new(account.id)?.p2sh_address(Prefix::Testnet);
    println!("   account ID {}", short(&account.id.as_bytes()));
    println!("   receive address {address}");
    println!("   The address is derived from the account ID alone. The account holds no key.");
    println!(
        "   It names the sigscheme directly, so the key chain decides everything the account does."
    );

    step(5, "Two ordinary wallets pay the address");
    let first = deposit(&kit, account.id, 0x71, 100 * KAS)?;
    let second = deposit(&kit, account.id, 0x72, 50 * KAS)?;
    println!("   {} and {} arrive as two coins.", kas(first.utxo.amount), kas(second.utxo.amount));
    println!("   Neither payment touched the account or its sigscheme.");

    step(6, "Pay 120 KAS out of both coins with one signature");
    // The spend says what the signature authorizes. Appended to a transaction, it lays in the
    // account, the sigscheme and the coins, and the successors of the first two. The payee and the
    // change follow as ordinary outputs.
    let spend = Spend::new(&account, &sigscheme, journal.next(&sigscheme.state)?)
        .coins(vec![first, second]);
    let laid_in = || TxContext::new().spend(&kit, &spend);
    let to_payee = laid_in()?.outputs.len();
    // The transaction that pays `amount`, with the witness of the sigscheme still open.
    let paying = |amount: u64| -> Result<TxContext<'static>> {
        let context = laid_in()?.output(ScriptPublicKey::ordinary(), None, amount);
        Ok(context.change(account.id, FEE)?)
    };
    let context = paying(120 * KAS)?;
    let entries = context.entries();
    // The journal has the spend check the transaction, signs in memory, runs the signed
    // transaction, and only then binds the key.
    let authorized = journal.authorize(&kit, &spend, context)?;
    let payment = authorized.transaction;
    show(&payment, &entries)?;
    println!(
        "   The signature covers all {} inputs and all {} outputs.",
        payment.inputs.len(),
        payment.outputs.len()
    );
    let again = journal.authorize(&kit, &spend, paying(120 * KAS)?)?;
    println!(
        "   Asked again for the same transaction, the journal returns the same signature: {}",
        again.signature == authorized.signature
    );
    println!(
        "   Asked for a different transaction with the same key, it refuses: {}",
        journal.authorize(&kit, &spend, paying(119 * KAS)?).is_err()
    );

    let mut tampered = payment.clone();
    tampered.outputs[to_payee].value -= 1;
    tampered.finalize();
    let refused = tampered.run(&entries, payment.input_index(&sigscheme.coin.outpoint)?).is_err();
    println!(
        "   One sompi taken from the payee in the signed transaction: the sigscheme refuses: {refused}"
    );

    let (next_account, next_sigscheme) = spend.successors(&payment)?;
    // Each check compares the output in the transaction with the script of the state it is said to
    // hold.
    next_account.check()?;
    next_sigscheme.check_named_by(&kit, &next_account)?;
    // The same script, value and covenant.
    let (before, after) = (&account.coin.utxo, &next_account.coin.utxo);
    let as_it_was = before.script_public_key == after.script_public_key
        && before.amount == after.amount
        && before.covenant_id == after.covenant_id;
    println!("   Two outputs come back. Output 0 is the account as it was: {as_it_was}");
    println!(
        "   Output 1 is the sigscheme, one key on: its public key {} became {}",
        short(&sigscheme.state.public_key),
        short(&next_sigscheme.state.public_key)
    );
    let (account, sigscheme) = (next_account, next_sigscheme);
    let change = Coin::from_output(&payment, to_payee as u32 + 1)?;

    step(7, "A token holder pays 500 KCC-20 tokens to the account ID");
    let senders = mint_to_ordinary_key(&kit, &token)?;
    let by_id = TokenState::held_by(account.id, 500, [0; 32]);
    let (sent, entries) = key_transfer(&kit, &token, &senders, by_id)?;
    show(&sent, &entries)?;
    println!(
        "   The token output's owner is the account ID itself: {}",
        by_id.owner == account.id.as_bytes()
    );
    println!(
        "   KAS is paid to the address, which is derived from the account ID. A token output names the ID itself."
    );
    println!("   An ordinary KCC-20 transfer. It touched neither the account nor its sigscheme.");
    let tokens = TokenCoin { coin: Coin::from_output(&sent, 0)?, state: by_id };

    step(8, "Pay 300 tokens and 5 KAS with one signature");
    let kept = TokenState::held_by(account.id, 200, [0; 32]);
    let paid_tokens = TokenState::key_held(&GENERATOR_SECRET, 300);
    let transfer = Transfer {
        inputs: vec![tokens],
        outputs: vec![
            TokenOutput { state: paid_tokens, value: TOKEN_SOMPI / 2 },
            TokenOutput { state: kept, value: TOKEN_SOMPI / 2 },
        ],
    };
    let spend = Spend::new(&account, &sigscheme, journal.next(&sigscheme.state)?)
        .coins(vec![change])
        .transfers(vec![transfer]);
    let context = TxContext::new().spend(&kit, &spend)?;
    let to_payee = context.outputs.len();
    // 5 KAS of the coin go to the payee and the rest comes back, less the fee. The KAS in the token
    // output that came in is split between the two token outputs that replace it.
    let context =
        context.output(ScriptPublicKey::ordinary(), None, 5 * KAS).change(account.id, FEE)?;
    let entries = context.entries();
    let paid = journal.authorize(&kit, &spend, context)?.transaction;
    show(&paid, &entries)?;
    println!(
        "   The token verifies no signature. It asks for the account among the inputs, as a coin at its address does."
    );
    // The outputs the spend makes end with the transfer's two token outputs.
    let tokens_to_payee = to_payee - 2;
    let mut tampered = paid.clone();
    tampered.outputs[tokens_to_payee].script_public_key =
        token.script_public_key(&kit, &TokenState { owner: [0x66; 32], ..paid_tokens })?;
    tampered.finalize();
    let refused = tampered.run(&entries, paid.input_index(&sigscheme.coin.outpoint)?).is_err();
    println!(
        "   The 300 tokens sent to another key in the signed transaction: the sigscheme refuses: {refused}"
    );
    let (account, sigscheme) = spend.successors(&paid)?;
    let change = Coin::from_output(&paid, to_payee as u32 + 1)?;

    step(9, "Hand the account to a second key chain with one signature");
    let second_journal =
        Journal::create_with_master(&work.path().join("second.journal"), 4, SECOND_MASTER)?;
    let second_sigscheme = open_ots(&kit, 0xb1, second_journal.head())?;
    println!("   second sigscheme ID {}", short(&second_sigscheme.id.as_bytes()));
    let spend = Spend::new(&account, &sigscheme, journal.next(&sigscheme.state)?)
        .change_controller(second_sigscheme.id)
        .coins(vec![change]);
    let context = TxContext::new().spend(&kit, &spend)?.change(account.id, FEE)?;
    let (entries, outputs) = (context.entries(), context.outputs.len());
    let handed = journal.authorize(&kit, &spend, context)?.transaction;
    show(&handed, &entries)?;
    let (moved, left_behind) = spend.successors(&handed)?;
    second_sigscheme.check_named_by(&kit, &moved)?;
    println!(
        "   The account names the second sigscheme now. Its ID stayed: {}",
        moved.id == account.id
    );
    println!(
        "   Its address stayed: {}",
        Address::try_new(moved.id)?.p2sh_address(Prefix::Testnet) == address
    );
    println!(
        "   Nothing but the first key chain had a say: an account that names this sigscheme directly belongs to its keys."
    );
    let change = Coin::from_output(&handed, outputs as u32 - 1)?;
    // A payment of 1 KAS from the account by `sigscheme`, whose journal is `wallet`.
    let pay = |journal: &Journal, sigscheme: &Live<Ots>| -> Result<(Transaction, Vec<UtxoEntry>)> {
        let spend = Spend::new(&moved, sigscheme, journal.next(&sigscheme.state)?)
            .coins(vec![change.clone()]);
        let context = TxContext::new()
            .spend(&kit, &spend)?
            .output(ScriptPublicKey::ordinary(), None, KAS)
            .change(moved.id, FEE)?;
        let entries = context.entries();
        Ok((journal.authorize(&kit, &spend, context)?.transaction, entries))
    };
    let Err(refusal) = pay(&journal, &left_behind) else {
        return Err("the first key chain still signed for the account".into());
    };
    println!(
        "   The first chain has keys left. Asked to pay from the account, its signing library refuses: {refusal}"
    );
    println!(
        "   No key was used for that: {}",
        !journal.status(Some(left_behind.state.public_key))?.bound
    );
    let (paid, entries) = pay(&second_journal, &second_sigscheme)?;
    show(&paid, &entries)?;
    println!("   The second chain pays 1 KAS from the same account.");

    println!(
        "\nA stopped key chain freezes an account that names its sigscheme directly: nothing else can spend it."
    );
    println!(
        "kaa-examples-policy-recovery-contract puts the recovery policy between the account and this sigscheme."
    );
    println!("Its example `chain` walks through that, with this sigscheme at every level.");
    println!(
        "\nShown here by local execution only. See docs/security.md for what is shown, assumed and not verified."
    );
    Ok(())
}

/// What the account and its sigscheme each hold. Storage mass penalizes smaller outputs:
/// docs/costs.md.
const RESERVE: u64 = 20 * KAS;
/// Public demo masters. Never use a master anyone else knows.
const FIRST_MASTER: Word = [0x11; 32];
const SECOND_MASTER: Word = [0x22; 32];

/// What a token output carries in KAS. Storage mass penalizes smaller outputs: docs/costs.md.
const TOKEN_SOMPI: u64 = 20 * KAS;
