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
//! kaa-examples-policy-recovery's example `chain`.

use std::path::Path;

use argent_runtime::{EntryCall, InputSigScript, TxContext, args, state};
use kaa_core_account::{Account, Address};
use kaa_devkit_argent::{
    AccountCoinExt, Controller, Kit, TxContextExt,
    kcc20::{Token, TokenCoin, TokenOutput, TokenState, Transfer},
};
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh, Result, TransactionExt, Word};
use kaa_examples_sigscheme_ots::{Ots, OtsState, Spend, Wallet};
use kaa_testing::{Measurement, TokenTestExt, TransactionTestExt};
use kaspa_addresses::Prefix;
use kaspa_consensus_core::{
    Hash,
    hashing::sighash_type::SIG_HASH_ALL,
    sign::sign_input,
    tx::{
        CovenantBinding, MutableTransaction, ScriptPublicKey, Transaction, TransactionOutpoint,
        TransactionOutput, UtxoEntry,
    },
};

const KAS: u64 = 100_000_000;
/// What the account and its sigscheme each hold. Storage mass penalizes smaller outputs:
/// docs/costs.md.
const RESERVE: u64 = 20 * KAS;
const FEE: u64 = 5_000_000;
/// Public demo masters. Never use a master anyone else knows.
const FIRST_MASTER: Word = [0x11; 32];
const SECOND_MASTER: Word = [0x22; 32];

/// The x-only public key of the secp256k1 generator. Anyone can sign for it. It stands for every
/// ordinary wallet in this walkthrough.
fn ordinary_key() -> Word {
    hex::decode("79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798")
        .expect("a hex constant")
        .try_into()
        .expect("32 bytes")
}

/// The script of that key: anyone can spend it.
fn ordinary_script() -> ScriptPublicKey {
    let mut script = vec![0x20];
    script.extend(ordinary_key());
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
    format!("{}..", hex::encode(&word[..6]))
}

fn step(number: usize, title: &str) {
    println!("\n{number}. {title}");
}

fn open_ots(kit: &Kit<'_>, tag: u8, guard: Word) -> Result<Ots> {
    let state = OtsState { guard };
    let tx =
        Ots::genesis(kit, &funding(tag, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[])?;
    Ots::verify_genesis(&tx, kit, &state)
}

/// An ordinary payment of `value` to the account's address.
fn deposit(kit: &Kit<'_>, account: Hash, tag: u8, value: u64) -> Result<Coin> {
    let coin = funding(tag, value + FEE);
    let context = TxContext::new()
        .input(coin.outpoint, coin.utxo.clone(), ordinary_unlock(), 0)
        .output(kit.framework.address(account)?.script_public_key(), None, value);
    let mut tx = kit.build(&context)?;
    tx.commit_storage_mass(std::slice::from_ref(&coin.utxo))?;
    tx.execute(std::slice::from_ref(&coin.utxo))?;
    Coin::from_output(&tx, 0)
}

/// What a token output carries in KAS. Storage mass penalizes smaller outputs: docs/costs.md.
const TOKEN_SOMPI: u64 = 20 * KAS;

/// `amount` tokens owned by the ordinary key, closed to borrowed receive.
fn key_held(amount: u64) -> TokenState {
    TokenState {
        amount,
        owner: ordinary_key(),
        owner_scheme: TokenState::OWNER_P2PK_SCHNORR,
        borrow_scheme: TokenState::BORROW_DISABLED,
        borrow_guard: [0; 32],
        extension_commitment: [0; 32],
    }
}

/// Launch a token of the reference program and mint 500 to the ordinary key. The minter is public:
/// it asks nobody.
fn mint_to_ordinary_key(kit: &Kit<'_>, token: &Token) -> Result<TokenCoin> {
    let app = token.actor().split("::").next().unwrap_or_default();
    let (minter, seed) = (format!("{app}::PublicMint"), format!("{app}::TokenSeed"));
    let allowance = |remaining: i64| {
        state! { remaining: remaining, mint_amount: 1_000_000i64, owner: ordinary_key(), extension_commitment: [0u8; 32] }
    };
    let coin = funding(0xa1, 2 * KAS + FEE);
    let launch = TxContext::new()
        .input(coin.outpoint, coin.utxo.clone(), ordinary_unlock(), 0)
        .actor_genesis_output(0, "launch::token", minter.as_str(), allowance(21_000_000), KAS)
        .actor_genesis_output(
            0,
            "launch::token",
            seed.as_str(),
            state! { owner: ordinary_key(), extension_commitment: [0u8; 32] },
            KAS,
        );
    let launched = Coin::from_output(&kit.build(&launch)?, 0)?;
    let token_id = launched.utxo.covenant_id.ok_or("the minter carries a covenant ID")?;

    let state = key_held(500);
    let coin = funding(0xa2, TOKEN_SOMPI + FEE);
    let binding = CovenantBinding::new(0, token_id);
    let mint = TxContext::new()
        .actor_input(
            minter.as_str(),
            allowance(21_000_000),
            EntryCall::new("mint").args(args![state.artifact()?]),
            launched.outpoint,
            launched.utxo.clone(),
            0,
        )
        .input(coin.outpoint, coin.utxo.clone(), ordinary_unlock(), 0)
        .actor_output(minter.as_str(), allowance(21_000_000 - 500), binding, launched.utxo.amount)
        .actor_output(token.actor(), state.artifact()?, binding, TOKEN_SOMPI);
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
    let coin = funding(0xa3, KAS + FEE);
    let next = vec![to.artifact()?];
    let call = EntryCall::new("transfer").args_with(|tx, index| {
        // The path byte, then the signature and its type without the push.
        let mut witness = vec![Transfer::PATH_NORMAL];
        witness.extend_from_slice(&generator_signs(tx, index)[1..]);
        args![next.clone(), witness]
    });
    let context = TxContext::new()
        .actor_input(
            token.actor(),
            from.state.artifact()?,
            call,
            from.coin.outpoint,
            from.coin.utxo.clone(),
            0,
        )
        .input(coin.outpoint, coin.utxo.clone(), ordinary_unlock(), 0)
        .actor_output(
            token.actor(),
            to.artifact()?,
            CovenantBinding::new(0, from.token_id()?),
            from.coin.utxo.amount,
        )
        .output(ordinary_script(), None, KAS);
    let mut tx = kit.build(&context)?;
    let entries = vec![from.coin.utxo.clone(), coin.utxo];
    tx.commit_storage_mass(&entries)?;
    tx.execute(&entries)?;
    Ok((tx, entries))
}

/// The transaction of `spend`, with `outputs` after the outputs the spend makes. The spend signs
/// through the journal `wallet` when the transaction is built.
fn transaction<'a>(
    kit: &'a Kit<'_>,
    wallet: &'a Wallet,
    spend: &Spend,
    outputs: &[TransactionOutput],
) -> Result<TxContext<'a>> {
    let context = spend.append(TxContext::new(), kit, wallet.signer())?;
    Ok(outputs.iter().fold(context, |context, output| {
        context.output(output.script_public_key.clone(), output.covenant, output.value)
    }))
}

/// Whether `after` is `before` again: the same script, value and covenant.
fn as_it_was(before: &Coin, after: &Coin) -> bool {
    let (before, after) = (&before.utxo, &after.utxo);
    before.script_public_key == after.script_public_key
        && before.amount == after.amount
        && before.covenant_id == after.covenant_id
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
        "kaa-examples-sigscheme-ots walkthrough. Offline, public demo keys, nothing is submitted."
    );
    let work = tempfile::tempdir()?;

    step(1, "Compile the one-time-signature sigscheme");
    let ots = Ots::CONTRACTS.compile(&work.path().join("build"))?;
    // The token program is somebody else's. Its source is compiled here and taken only if the
    // result is the program its checkout publishes.
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../upstream/kcc20-reference");
    let token = Token::compile(
        &reference.join("fixtures/public-mint/kcc20.json"),
        &reference.join("contracts/public_mint.ag"),
        &work.path().join("token"),
    )
    .map_err(|error| {
        format!("the KCC-20 reference checkout is expected at {}: {error}", reference.display())
    })?;
    let kit = ots.kit_holding(&[], &[&token])?;
    println!("   Account: {} bytes (kaa-core-account)", size_of::<Account>());
    println!("   Address: {} bytes (kaa-core-account)", size_of::<Address>());
    println!("   One-time-signature sigscheme: {} bytes (this crate)", ots.script_len()?);

    step(2, "Create a signing journal with six one-time keys");
    let wallet = Wallet::create_with_master(&work.path().join("first.wallet"), 6, FIRST_MASTER)?;
    println!("   head guard {}", short(&wallet.head()));
    println!("   The journal binds each key to one message before a signature leaves it.");

    step(3, "Open a one-time-signature sigscheme that holds the head guard, and verify it");
    let signer = open_ots(&kit, 0x41, wallet.head())?;
    println!("   sigscheme ID {}", short(&signer.id.as_bytes()));
    println!("   It verifies the one-time signatures. It names no controller: it is a sigscheme.");

    step(4, "Open the account that names the sigscheme, and verify it");
    let state = kit.framework.account(signer.id).unwrap();
    let opening = AccountCoin::genesis(
        &kit,
        &funding(0x61, RESERVE + FEE),
        ordinary_unlock(),
        &state,
        RESERVE,
        &[],
    )?;
    let account: AccountCoin =
        AccountCoin::verify_genesis(&opening, &kit.framework.account(signer.id)?)?;
    let address = kit.framework.address(account.id)?.p2sh(Prefix::Testnet);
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
    let spend = account
        .spend(signer.clone(), OtsState { guard: wallet.previous(signer.state.guard, None)? })
        .coins(vec![first, second]);
    let to_account = kit.framework.address(account.id)?.script_public_key();
    let context = spend.append(TxContext::new(), &kit, wallet.signer())?;
    let to_payee = context.outputs.len();
    let context = context.output(ordinary_script(), None, 120 * KAS).output(
        to_account.clone(),
        None,
        30 * KAS - FEE,
    );
    // The journal builds the transaction, in which the spend checks it and the key signs, runs it,
    // and only then binds the key.
    let authorized = wallet.authorize(&kit, &context)?;
    let payment = authorized.transaction;
    let entries = context.entries();
    show(&payment, &entries)?;
    println!(
        "   The signature covers all {} inputs and all {} outputs.",
        payment.inputs.len(),
        payment.outputs.len()
    );
    let again = wallet.authorize(&kit, &context)?;
    println!(
        "   Asked again for the same transaction, the journal returns the same signature: {}",
        again.signature == authorized.signature
    );
    let other = spend
        .append(TxContext::new(), &kit, wallet.signer())?
        .output(ordinary_script(), None, 119 * KAS)
        .output(to_account, None, 31 * KAS - FEE);
    println!(
        "   Asked for a different transaction with the same key, it refuses: {}",
        wallet.authorize(&kit, &other).is_err()
    );

    let mut tampered = payment.clone();
    tampered.outputs[to_payee].value -= 1;
    tampered.finalize();
    let refused = tampered.run(&entries, payment.input_index(&signer.coin.outpoint)?).is_err();
    println!(
        "   One sompi taken from the payee in the signed transaction: the sigscheme refuses: {refused}"
    );

    let (next_account, next_signer) = spend.successors(&payment)?;
    // Each check compares the output in the transaction with the script of the state it is said to
    // hold.
    next_account.check()?;
    next_signer.check_named_by(&kit, &next_account)?;
    println!(
        "   Two outputs come back. Output 0 is the account as it was: {}",
        as_it_was(&account.coin, &next_account.coin)
    );
    println!(
        "   Output 1 is the sigscheme, one key on: its guard {} became {}",
        short(&signer.state.guard),
        short(&next_signer.state.guard)
    );
    let (account, signer) = (next_account, next_signer);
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
    // 5 KAS of the coin go to the payee and the rest comes back, less the fee. The KAS in the token
    // output that came in is split between the two token outputs that replace it.
    let back = change.utxo.amount - 5 * KAS - FEE;
    let spend = account
        .spend(signer.clone(), OtsState { guard: wallet.previous(signer.state.guard, None)? })
        .coins(vec![change])
        .transfers(vec![Transfer {
            inputs: vec![tokens],
            outputs: vec![
                TokenOutput { state: key_held(300), value: TOKEN_SOMPI / 2 },
                TokenOutput { state: kept, value: TOKEN_SOMPI / 2 },
            ],
        }]);
    let outputs = [
        TransactionOutput::new(5 * KAS, ordinary_script()),
        TransactionOutput::new(back, kit.framework.address(account.id)?.script_public_key()),
    ];
    let context = transaction(&kit, &wallet, &spend, &outputs)?;
    let to_payee = context.outputs.len() - outputs.len();
    let paid = wallet.authorize(&kit, &context)?.transaction;
    let entries = context.entries();
    show(&paid, &entries)?;
    println!(
        "   The token verifies no signature. It asks for the account among the inputs, as a coin at its address does."
    );
    // The outputs the spend makes end with the transfer's two token outputs.
    let tokens_to_payee = to_payee - 2;
    let mut tampered = paid.clone();
    tampered.outputs[tokens_to_payee].script_public_key =
        token.script(&kit, &TokenState { owner: [0x66; 32], ..key_held(300) })?;
    tampered.finalize();
    let refused = tampered.run(&entries, paid.input_index(&signer.coin.outpoint)?).is_err();
    println!(
        "   The 300 tokens sent to another key in the signed transaction: the sigscheme refuses: {refused}"
    );
    let (account, signer) = spend.successors(&paid)?;
    let change = Coin::from_output(&paid, to_payee as u32 + 1)?;

    step(9, "Hand the account to a second key chain with one signature");
    let second_wallet =
        Wallet::create_with_master(&work.path().join("second.wallet"), 4, SECOND_MASTER)?;
    let second_signer = open_ots(&kit, 0xb1, second_wallet.head())?;
    println!("   second sigscheme ID {}", short(&second_signer.id.as_bytes()));
    let spend = account
        .spend(signer.clone(), OtsState { guard: wallet.previous(signer.state.guard, None)? })
        .next_controller(Some(second_signer.id))
        .coins(vec![change.clone()]);
    let outputs = [TransactionOutput::new(
        change.utxo.amount - FEE,
        kit.framework.address(account.id)?.script_public_key(),
    )];
    let context = transaction(&kit, &wallet, &spend, &outputs)?;
    let handed = wallet.authorize(&kit, &context)?.transaction;
    show(&handed, &context.entries())?;
    let (moved, left_behind) = spend.successors(&handed)?;
    second_signer.check_named_by(&kit, &moved)?;
    println!(
        "   The account names the second sigscheme now. Its ID stayed: {}",
        moved.id == account.id
    );
    println!(
        "   Its address stayed: {}",
        kit.framework.address(moved.id)?.p2sh(Prefix::Testnet) == address
    );
    println!(
        "   Nothing but the first key chain had a say: an account that names this sigscheme directly belongs to its keys."
    );
    let change = Coin::from_output(&handed, context.outputs.len() as u32 - 1)?;
    // A payment of 1 KAS from the account by `signer`, whose journal is `wallet`.
    let pay = |wallet: &Wallet, signer: &Ots| -> Result<(Transaction, Vec<UtxoEntry>)> {
        let previous = wallet.previous(signer.state.guard, None)?;
        let spend =
            moved.spend(signer.clone(), OtsState { guard: previous }).coins(vec![change.clone()]);
        let outputs = [
            TransactionOutput::new(KAS, ordinary_script()),
            TransactionOutput::new(
                change.utxo.amount - KAS - FEE,
                kit.framework.address(moved.id)?.script_public_key(),
            ),
        ];
        let context = transaction(&kit, wallet, &spend, &outputs)?;
        Ok((wallet.authorize(&kit, &context)?.transaction, context.entries()))
    };
    let Err(refusal) = pay(&wallet, &left_behind) else {
        return Err("the first key chain still signed for the account".into());
    };
    println!(
        "   The first chain has keys left. Asked to pay from the account, its signing library refuses: {refusal}"
    );
    println!(
        "   No key was used for that: {}",
        !wallet.status(Some(left_behind.state.guard))?.bound
    );
    let (paid, entries) = pay(&second_wallet, &second_signer)?;
    show(&paid, &entries)?;
    println!("   The second chain pays 1 KAS from the same account.");

    println!(
        "\nA stopped key chain freezes an account that names its sigscheme directly: nothing else can spend it."
    );
    println!(
        "kaa-examples-policy-recovery puts the recovery policy between the account and this sigscheme."
    );
    println!("Its example `chain` walks through that, with this sigscheme at every level.");
    println!(
        "\nShown here by local execution only. See docs/security.md for what is shown, assumed and not verified."
    );
    Ok(())
}
