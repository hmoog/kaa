//! Measure payments of an account that names the one-time-signature sigscheme directly, and print
//! the tables `docs/costs.md` reports.
//!
//! Every transaction is built from synthetic funding, run input by input in Rusty Kaspa's script
//! engine under its committed budget, and measured with the pinned mainnet mass parameters. These
//! are offline measurements. No transaction is submitted anywhere, and every key here is a public
//! value.

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{ArtifactValue, EntryCall, InputSigScript, TxContext, args, state};
use kaa_core_account::{Account, Address};
use kaa_devkit_argent::{
    AccountCoinExt, Controller, Kit, TxContextExt,
    kcc20::{Token, TokenCoin, TokenOutput, TokenState, Transfer},
};
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh, Result, TransactionExt, Word};
use kaa_examples_sigscheme_ots::{Ots, OtsState, SigningKey, Spend};
use kaa_testing::{Measurement, TokenTestExt};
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
/// Where the sigscheme stands when the account names it directly, and the first input and output
/// behind it. Every payment measured here has that layout.
const OTS_INPUT: usize = 1;
const FIRST_FREE: usize = 2;
/// What the account and the one-time-signature sigscheme each hold. Storage mass penalizes small
/// outputs, and every spend recreates both, so the reserve is part of what a payment costs. The
/// last table varies it.
const RESERVE: u64 = 20 * KAS;
const DEPOSIT: u64 = 100 * KAS;
const FEE: u64 = 5_000_000;
/// Sompi each token output carries. A token output is a UTXO like any other, and storage mass
/// penalizes small ones, so the tables use the same amount as the reserves. The last token table
/// varies it.
const TOKEN_SOMPI: u64 = 20 * KAS;
/// The x-only public key of the secp256k1 generator.
const GENERATOR_KEY: &str = "79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";

/// kaspa-ots-chain at 1ceab42, docs/receive-vault.md, "What fits in a block". These are that
/// project's published numbers. Nothing here measures them.
const UPSTREAM_VAULT_SCRIPT: usize = 7_073;
const UPSTREAM_SELF_PAID: Row =
    Row { bytes: 9_530, compute: 12_060, transient: 38_120, storage: 1_011, per_block: 26 };

struct Row {
    bytes: u64,
    compute: u64,
    transient: u64,
    storage: u64,
    per_block: u64,
}

impl From<&Measurement> for Row {
    fn from(measured: &Measurement) -> Self {
        Self {
            bytes: measured.estimated_tx_bytes,
            compute: measured.compute_mass,
            transient: measured.transient_mass,
            storage: measured.storage_mass,
            per_block: measured.mass_only_txs_per_block,
        }
    }
}

fn generator_key() -> Word {
    hex::decode(GENERATOR_KEY).expect("a hex constant").try_into().expect("32 bytes")
}

/// The script of the secp256k1 generator key: version 0, a push of the 32-byte key, `OP_CHECKSIG`.
/// Anyone can spend it.
fn ordinary_script() -> ScriptPublicKey {
    let mut script = vec![0x20];
    script.extend(generator_key());
    script.push(0xac);
    ScriptPublicKey::from_vec(0, script)
}

fn funding(tag: u8, index: u32, value: u64) -> Coin {
    Coin {
        outpoint: TransactionOutpoint::new(Hash::from_bytes([tag; 32]), index),
        utxo: UtxoEntry::new(value, ordinary_script(), 1, false, None),
    }
}

fn generator_signs(tx: &MutableTransaction<Transaction>, index: usize) -> Vec<u8> {
    let mut secret = [0; 32];
    secret[31] = 1;
    sign_input(&tx.as_verifiable(), index, &secret, SIG_HASH_ALL)
}

fn ordinary_unlock() -> InputSigScript<'static> {
    InputSigScript::with_transaction(generator_signs)
}

/// Two public one-time keys in a chain: the head commits to the first.
fn chain(tag: u8) -> ([Word; 2], [Word; 2]) {
    let seeds = [[tag; 32], [tag.wrapping_add(1); 32]];
    let last = SigningKey::link([0; 32], SigningKey::from_seed(seeds[1]).public_key());
    let head = SigningKey::link(last, SigningKey::from_seed(seeds[0]).public_key());
    (seeds, [head, last])
}

struct Opened {
    account: AccountCoin,
    signer: Ots,
    seeds: [Word; 2],
    guards: [Word; 2],
    /// The two opening transactions in the order they are made, each with what it spent.
    openings: [(&'static str, Transaction, UtxoEntry); 2],
}

/// Open a one-time-signature sigscheme and the account that names it. Each holds `reserve`.
fn open(kit: &Kit<'_>, tag: u8, reserve: u64) -> Result<Opened> {
    let (seeds, guards) = chain(tag);

    let state = OtsState { guard: guards[0] };
    let signer_coin = funding(tag, 1, reserve + FEE);
    let signer_tx = Ots::genesis(kit, &signer_coin, ordinary_unlock(), &state, reserve, &[])?;
    let signer = Ots::verify_genesis(&signer_tx, kit, &state)?;

    let account_coin = funding(tag, 3, reserve + FEE);
    let account_tx = AccountCoin::genesis(
        kit,
        &account_coin,
        ordinary_unlock(),
        &kit.framework.account(signer.id).unwrap(),
        reserve,
        &[],
    )?;
    let account = AccountCoin::verify_genesis(&account_tx, &kit.framework.account(signer.id)?)?;

    Ok(Opened {
        account,
        signer,
        seeds,
        guards,
        openings: [
            ("Open the one-time-signature sigscheme", signer_tx, signer_coin.utxo),
            ("Open the account", account_tx, account_coin.utxo),
        ],
    })
}

/// An ordinary payment of `value` to the account's address.
fn deposit(
    kit: &Kit<'_>,
    account: Hash,
    tag: u8,
    index: u32,
    value: u64,
) -> Result<(Transaction, UtxoEntry)> {
    let coin = funding(tag, index, value + FEE);
    let context = TxContext::new()
        .input(coin.outpoint, coin.utxo.clone(), ordinary_unlock(), 0)
        .output(kit.framework.address(account)?.script_public_key(), None, value);
    let mut tx = kit.build(&context)?;
    tx.commit_storage_mass(std::slice::from_ref(&coin.utxo))?;
    Ok((tx, coin.utxo))
}

/// A payment from `count` deposits to `payees` outputs of an ordinary script: 60 KAS of each
/// deposit, in equal parts, with the rest back at the account's address.
fn payment(
    kit: &Kit<'_>,
    opened: &Opened,
    tag: u8,
    count: usize,
    payees: usize,
) -> Result<(Spend, Vec<TransactionOutput>)> {
    let mut coins = Vec::with_capacity(count);
    for index in 0..count {
        coins.push(Coin::from_output(
            &deposit(kit, opened.account.id, tag, index as u32, DEPOSIT)?.0,
            0,
        )?);
    }
    let paid = 60 * KAS * count as u64;
    let share = paid / payees as u64;
    let kept = DEPOSIT * count as u64 - share * payees as u64;
    let mut outputs = vec![TransactionOutput::new(share, ordinary_script()); payees];
    outputs.push(TransactionOutput::new(
        kept - FEE,
        kit.framework.address(opened.account.id)?.script_public_key(),
    ));
    let spend = opened
        .account
        .spend(opened.signer.clone(), OtsState { guard: opened.guards[1] })
        .coins(coins);
    Ok((spend, outputs))
}

/// The transaction of `spend`, with `outputs` after the outputs the spend makes. The spend signs
/// with the chain's first key, with no journal, when the transaction is built.
fn context<'a>(
    kit: &'a Kit<'_>,
    opened: &Opened,
    spend: &Spend,
    outputs: &[TransactionOutput],
) -> Result<TxContext<'a>> {
    let seed = opened.seeds[0];
    let context = spend.append(TxContext::new(), kit, move |message| {
        Ok(SigningKey::from_seed(seed).sign(&message.bytes()?))
    })?;
    Ok(outputs.iter().fold(context, |context, output| {
        context.output(output.script_public_key.clone(), output.covenant, output.value)
    }))
}

/// [`context`] built and run in the script engine, and the entries it spends. With `relay`, what a
/// node's mempool would require is checked as well.
fn built(
    kit: &Kit<'_>,
    opened: &Opened,
    spend: &Spend,
    outputs: &[TransactionOutput],
    relay: bool,
) -> Result<(Transaction, Vec<UtxoEntry>)> {
    let context = context(kit, opened, spend, outputs)?;
    let tx = if relay { kit.prove(&context)? } else { kit.assemble(&context)? };
    Ok((tx, context.entries()))
}

// ---------------------------------------------------------------------------
// KCC-20. The token is the reference implementation's public-mint program, compiled from its
// checkout and taken only if it is the published program.
// ---------------------------------------------------------------------------

/// `amount` tokens owned by the generator key, as an ordinary wallet holds them: KCC-2 scheme
/// `p2pk-schnorr/v1`, closed to borrowed receive.
fn key_held(amount: u64) -> TokenState {
    TokenState {
        amount,
        owner: generator_key(),
        owner_scheme: TokenState::OWNER_P2PK_SCHNORR,
        borrow_scheme: TokenState::BORROW_DISABLED,
        borrow_guard: [0; 32],
        extension_commitment: [0; 32],
    }
}

fn token_output(state: TokenState, sompi: u64) -> TokenOutput {
    TokenOutput { state, value: sompi }
}

/// The reference token's public minter and what is left of its supply.
struct Minter<'a> {
    token: &'a Token,
    token_id: Hash,
    coin: Coin,
    remaining: u64,
}

impl<'a> Minter<'a> {
    const LIMIT: u64 = 1_000_000;

    fn actor(token: &Token, name: &str) -> String {
        format!("{}::{name}", token.actor().split("::").next().unwrap_or_default())
    }

    fn state(remaining: u64) -> BTreeMap<String, ArtifactValue> {
        state! {
            remaining: remaining as i64,
            mint_amount: Self::LIMIT as i64,
            owner: generator_key(),
            extension_commitment: [0u8; 32]
        }
    }

    fn launch(kit: &Kit<'_>, token: &'a Token, tag: u8) -> Result<Self> {
        let supply = 21 * Self::LIMIT;
        let coin = funding(tag, 0, 2 * KAS + FEE);
        let context = TxContext::new()
            .input(coin.outpoint, coin.utxo.clone(), ordinary_unlock(), 0)
            .actor_genesis_output(
                0,
                "launch::token",
                Self::actor(token, "PublicMint").as_str(),
                Self::state(supply),
                KAS,
            )
            .actor_genesis_output(
                0,
                "launch::token",
                Self::actor(token, "TokenSeed").as_str(),
                state! { owner: generator_key(), extension_commitment: [0u8; 32] },
                KAS,
            );
        let tx = kit.build(&context)?;
        let coin = Coin::from_output(&tx, 0)?;
        Ok(Self {
            token,
            token_id: coin.utxo.covenant_id.ok_or("the minter carries a covenant ID")?,
            coin,
            remaining: supply,
        })
    }

    /// Mint `state.amount` tokens into a new output holding `state` and carrying `sompi`.
    fn mint(
        &mut self,
        kit: &Kit<'_>,
        tag: u8,
        index: u32,
        state: TokenState,
        sompi: u64,
    ) -> Result<TokenCoin> {
        let coin = funding(tag, index, sompi + FEE);
        let left = self.remaining - state.amount;
        let binding = CovenantBinding::new(0, self.token_id);
        let minter = Self::actor(self.token, "PublicMint");
        let context = TxContext::new()
            .actor_input(
                minter.as_str(),
                Self::state(self.remaining),
                EntryCall::new("mint").args(args![state.artifact()?]),
                self.coin.outpoint,
                self.coin.utxo.clone(),
                0,
            )
            .input(coin.outpoint, coin.utxo.clone(), ordinary_unlock(), 0)
            .actor_output(minter.as_str(), Self::state(left), binding, self.coin.utxo.amount)
            .actor_output(self.token.actor(), state.artifact()?, binding, sompi);
        let tx = kit.build(&context)?;
        self.coin = Coin::from_output(&tx, 0)?;
        self.remaining = left;
        Ok(TokenCoin { coin: Coin::from_output(&tx, 1)?, state })
    }
}

/// An ordinary KCC-20 transfer by the generator key: `from` is spent with its signature and `to` is
/// created. An ordinary coin pays the fee.
fn key_transfer(
    kit: &Kit<'_>,
    token: &Token,
    from: &TokenCoin,
    to: TokenState,
    tag: u8,
) -> Result<(Transaction, Vec<UtxoEntry>)> {
    let coin = funding(tag, 0, KAS + FEE);
    let next = vec![to.artifact()?];
    let call = EntryCall::new("transfer").args_with(|tx, index| {
        // The path byte, then the signature and its type without the push.
        let mut witness = vec![Transfer::PATH_NORMAL];
        witness.extend_from_slice(&generator_signs(tx, index)[1..]);
        args![next.clone(), witness]
    });
    let binding = CovenantBinding::new(0, from.token_id()?);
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
        .actor_output(token.actor(), to.artifact()?, binding, from.coin.utxo.amount)
        .output(ordinary_script(), None, KAS);
    let mut tx = kit.build(&context)?;
    let entries = vec![from.coin.utxo.clone(), coin.utxo];
    tx.commit_storage_mass(&entries)?;
    Ok((tx, entries))
}

/// How an account holds a token output.
#[derive(Clone, Copy)]
enum Held {
    /// By its account ID: KCC-2 scheme `covenant-id/v1`. The default.
    Id,
    /// At its receive address: KCC-2 scheme `p2sh/v1`.
    Address,
}

impl Held {
    fn state(self, kit: &Kit<'_>, account: Hash, amount: u64) -> Result<TokenState> {
        match self {
            Self::Id => Ok(TokenState::held_by(account, amount, [0; 32])),
            Self::Address => TokenState::held_at(kit, account, amount, [0; 32]),
        }
    }
}

/// A spend that moves the account's token outputs `held` to `paid` tokens for the generator key,
/// keeping the rest in one output if any is left. Every token output carries `sompi`. One 100 KAS
/// deposit pays the fee and takes the change, unless `with_coin` is false: then the fee comes out
/// of the first token output's own sompi.
#[allow(clippy::too_many_arguments)]
fn token_spend(
    kit: &Kit<'_>,
    minter: &mut Minter<'_>,
    tag: u8,
    form: Held,
    held: &[u64],
    paid: u64,
    with_coin: bool,
    sompi: u64,
) -> Result<(Opened, Spend, Vec<TransactionOutput>)> {
    let opened = open(kit, tag, RESERVE)?;
    let account = opened.account.id;
    let mut inputs = Vec::new();
    for (index, amount) in held.iter().enumerate() {
        inputs.push(minter.mint(
            kit,
            tag + 1,
            index as u32,
            form.state(kit, account, *amount)?,
            sompi,
        )?);
    }
    let kept = held.iter().sum::<u64>() - paid;
    let mut outputs = vec![token_output(key_held(paid), sompi)];
    if kept > 0 {
        outputs.push(token_output(form.state(kit, account, kept)?, sompi));
    }
    let (coins, change) = if with_coin {
        let coin = Coin::from_output(&deposit(kit, account, tag + 2, 0, DEPOSIT)?.0, 0)?;
        // The coin pays for a token output more than came in and takes back the sompi of one less.
        let value = DEPOSIT + sompi * inputs.len() as u64 - sompi * outputs.len() as u64 - FEE;
        (
            vec![coin],
            vec![TransactionOutput::new(
                value,
                kit.framework.address(account)?.script_public_key(),
            )],
        )
    } else {
        outputs[0].value -= FEE;
        (vec![], vec![])
    };
    let spend = opened
        .account
        .spend(opened.signer.clone(), OtsState { guard: opened.guards[1] })
        .coins(coins)
        .transfers(vec![Transfer { inputs, outputs }]);
    Ok((opened, spend, change))
}

fn thousands(number: u64) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

fn mass_row(name: &str, row: &Row) -> String {
    format!(
        "| {name} | {} | {} | {} | {} | {} |",
        thousands(row.bytes),
        thousands(row.compute),
        thousands(row.transient),
        thousands(row.storage),
        row.per_block
    )
}

const MASS_HEAD: &str = "| Transaction | Estimated tx bytes | Compute mass | Transient mass | Storage mass | Txs/block |\n| --- | ---: | ---: | ---: | ---: | ---: |";

fn main() -> Result<()> {
    let build = tempfile::tempdir()?;
    let ots = Ots::CONTRACTS.compile(build.path())?;
    let kit = ots.kit(&[])?;

    println!("## Scripts\n");
    println!("| Script | Bytes |\n| --- | ---: |");
    println!("| Account (kaa-core-account) | {} |", size_of::<Account>());
    println!("| Address (kaa-core-account) | {} |", size_of::<Address>());
    println!(
        "| One-time-signature sigscheme (kaa-examples-sigscheme-ots) | {} |",
        thousands(ots.script_len()? as u64)
    );
    println!(
        "| Vault (kaspa-ots-chain, measured there) | {} |",
        thousands(UPSTREAM_VAULT_SCRIPT as u64)
    );

    println!("\n## Opening and receiving\n");
    println!("{MASS_HEAD}");
    let opened = open(&kit, 0x10, RESERVE)?;
    for (name, tx, entry) in &opened.openings {
        println!(
            "{}",
            mass_row(name, &Row::from(&Measurement::take(tx, std::slice::from_ref(entry))?))
        );
    }
    let (tx, entry) = deposit(&kit, opened.account.id, 0x11, 0, DEPOSIT)?;
    println!(
        "{}",
        mass_row(
            "Ordinary wallet pays the account's address",
            &Row::from(&Measurement::take(&tx, &[entry])?)
        )
    );
    // What an opening above put into its one new output.
    let holds = |opening: usize| opened.openings[opening].1.outputs[0].value / KAS;
    println!(
        "\nThe sigscheme and the account hold {} KAS each. Storage mass penalizes small outputs, and every payment recreates both.",
        holds(1)
    );

    println!("\n## One signature, n coins, one payee and change\n");
    println!(
        "| Coins | Inputs | Estimated tx bytes | One-time-signature sigscheme witness bytes | One-time-signature sigscheme script units | Compute mass | Transient mass | Storage mass | Relay fee floor (sompi) | Txs/block |"
    );
    println!("| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    let mut one_coin = None;
    let mut sizes = Vec::new();
    // The account and its sigscheme are inputs of every spend. The script has no bound on inputs or
    // outputs.
    for (index, count) in [1, 2, 4, 8, 14, 30].into_iter().enumerate() {
        let opened = open(&kit, 0x20 + 8 * index as u8, RESERVE)?;
        let (spend, outputs) = payment(&kit, &opened, 0x24 + 8 * index as u8, count, 1)?;
        let (tx, entries) = built(&kit, &opened, &spend, &outputs, true)?;
        let measured = Measurement::take(&tx, &entries)?;
        println!(
            "| {count} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            measured.inputs,
            thousands(measured.estimated_tx_bytes),
            thousands(measured.input_script_bytes[OTS_INPUT] as u64),
            thousands(measured.script_units[OTS_INPUT]),
            thousands(measured.compute_mass),
            thousands(measured.transient_mass),
            thousands(measured.storage_mass),
            thousands(measured.relay_fee_floor_sompi),
            measured.mass_only_txs_per_block
        );
        sizes.push((count as u64, measured.estimated_tx_bytes, measured.compute_mass));
        if count == 1 {
            let message = spend.message(&kit, &context(&kit, &opened, &spend, &outputs)?)?;
            let signature = SigningKey::from_seed(opened.seeds[0]).sign(&message.bytes()?);
            one_coin = Some((measured, signature.proof.len()));
        }
    }
    let (one_coin, proof_bytes) = one_coin.ok_or("no one-coin row")?;
    let (first, last) = (sizes[0], sizes[sizes.len() - 1]);
    println!(
        "\nEach further coin adds about {} transaction bytes and {} compute mass.",
        (last.1 - first.1) / (last.0 - first.0),
        (last.2 - first.2) / (last.0 - first.0)
    );

    println!("\n## Compared with kaspa-ots-chain's vault payment\n");
    println!("{MASS_HEAD}");
    println!(
        "{}",
        mass_row("kaa-examples-sigscheme-ots: one coin, one payee, change", &Row::from(&one_coin))
    );
    println!(
        "{}",
        mass_row(
            "kaspa-ots-chain: vault pays ordinary script, self-paid (measured there)",
            &UPSTREAM_SELF_PAID
        )
    );
    let (ours, theirs) = (one_coin.estimated_tx_bytes, UPSTREAM_SELF_PAID.bytes);
    println!(
        "\nThe payment is {} bytes {} than kaspa-ots-chain's ({:+.1}%).",
        thousands(ours.abs_diff(theirs)),
        if ours >= theirs { "larger" } else { "smaller" },
        100.0 * (ours as f64 / theirs as f64 - 1.0),
    );
    println!(
        "\nThis compares one kind of payment, not what the two projects can do. kaspa-ots-chain also has a sponsored payment, where somebody else pays the fee. This sigscheme has none: a signature here covers every input and every output."
    );
    println!("\nWhere the bytes of that payment go:\n");
    println!("| Part | Bytes |\n| --- | ---: |");
    println!("| AccountCoin witness (input 0) | {} |", one_coin.input_script_bytes[0]);
    println!(
        "| One-time-signature sigscheme witness (input {OTS_INPUT}): script, {}-byte proof, salt, arguments | {} |",
        thousands(proof_bytes as u64),
        thousands(one_coin.input_script_bytes[OTS_INPUT] as u64)
    );
    println!(
        "| Address witness (input {FIRST_FREE}) | {} |",
        one_coin.input_script_bytes[FIRST_FREE]
    );
    let witnesses: usize = one_coin.input_script_bytes.iter().sum();
    println!(
        "| Everything else: outpoints, {} outputs, framing | {} |",
        one_coin.outputs,
        one_coin.estimated_tx_bytes - witnesses as u64
    );

    println!("\n## Tokens\n");
    println!(
        "KCC-20 tokens of the reference implementation's public-mint program (kcc20-reference at 27f8403). Each token output carries {} KAS, as the account and the one-time-signature sigscheme do.\n",
        TOKEN_SOMPI / KAS
    );
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../upstream/kcc20-reference");
    let token = Token::compile(
        &reference.join("fixtures/public-mint/kcc20.json"),
        &reference.join("contracts/public_mint.ag"),
        &build.path().join("token"),
    )
    .map_err(|error| {
        format!("the KCC-20 reference checkout is expected at {}: {error}", reference.display())
    })?;
    let token_kit = ots.kit_holding(&[], &[&token])?;
    let mut minter = Minter::launch(&token_kit, &token, 0x70)?;
    for (name, contract) in &token.artifact.sil_abi.contracts {
        if token.actor().ends_with(name.as_str()) {
            println!(
                "The token's script is {} bytes. It travels in the witness of every token input.\n",
                thousands(contract.compiled.bytecode.len() as u64)
            );
        }
    }

    println!("{MASS_HEAD}");
    let sender = minter.mint(&token_kit, 0x71, 0, key_held(500), TOKEN_SOMPI)?;
    let receiver = open(&token_kit, 0x72, RESERVE)?;
    let to_account = Held::Id.state(&token_kit, receiver.account.id, 500)?;
    let (tx, entries) = key_transfer(&token_kit, &token, &sender, to_account, 0x73)?;
    println!(
        "{}",
        mass_row(
            "A key holder pays tokens to the account ID (ordinary KCC-20 transfer)",
            &Row::from(&Measurement::take(&tx, &entries)?)
        )
    );

    println!();
    println!(
        "| Token transfer in one signed spend | Inputs | Estimated tx bytes | One-time-signature sigscheme witness bytes | One-time-signature sigscheme script units | Compute mass | Transient mass | Storage mass | Relay fee floor (sompi) | Txs/block |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    // Tokens that name the account ID first: the default. Then the same for tokens a sender paid to
    // the address.
    let rows: [(&str, Held, &[u64], u64, bool); 7] = [
        ("By account ID: 1 token input, all to one payee", Held::Id, &[500], 500, true),
        ("By account ID: 1 token input, a payee and the rest kept", Held::Id, &[500], 300, true),
        (
            "By account ID: 3 token inputs merged to one payee",
            Held::Id,
            &[300, 200, 100],
            600,
            true,
        ),
        (
            "By account ID: 1 token input, all to one payee, no coin in the spend",
            Held::Id,
            &[500],
            500,
            false,
        ),
        ("At the address: 1 token input, all to one payee", Held::Address, &[500], 500, true),
        (
            "At the address: 1 token input, a payee and the rest kept",
            Held::Address,
            &[500],
            300,
            true,
        ),
        (
            "At the address: 3 token inputs merged to one payee",
            Held::Address,
            &[300, 200, 100],
            600,
            true,
        ),
    ];
    let mut token_inputs = Vec::new();
    for (index, (name, form, held, paid, with_coin)) in rows.into_iter().enumerate() {
        let (opened, spend, outputs) = token_spend(
            &token_kit,
            &mut minter,
            0x48 + 3 * index as u8,
            form,
            held,
            paid,
            with_coin,
            TOKEN_SOMPI,
        )?;
        let (tx, entries) = built(&token_kit, &opened, &spend, &outputs, true)?;
        let measured = Measurement::take(&tx, &entries)?;
        println!(
            "| {name} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            measured.inputs,
            thousands(measured.estimated_tx_bytes),
            thousands(measured.input_script_bytes[OTS_INPUT] as u64),
            thousands(measured.script_units[OTS_INPUT]),
            thousands(measured.compute_mass),
            thousands(measured.transient_mass),
            thousands(measured.storage_mass),
            thousands(measured.relay_fee_floor_sompi),
            measured.mass_only_txs_per_block
        );
        let first = measured.inputs - held.len();
        token_inputs.push((
            measured.input_script_bytes[first],
            measured.script_units[first],
            measured.input_script_bytes[first + 1..].to_vec(),
            measured.script_units[first + 1..].to_vec(),
        ));
    }
    // Rows 0 and 2: one token input, and the merge of three, both held by account ID.
    let (leader_bytes, leader_units, ..) = token_inputs[0];
    let (_, merge_units, follower_bytes, follower_units) = &token_inputs[2];
    println!(
        "\nFor tokens held by account ID, the token input that leads a transfer has a witness of {} bytes. It runs {} script units for one input and one output, and {} when it leads the merge of three. An input that follows it has a witness of {} bytes and runs {} units.",
        thousands(leader_bytes as u64),
        thousands(leader_units),
        thousands(*merge_units),
        thousands(follower_bytes[0] as u64),
        thousands(follower_units[0])
    );

    println!(
        "\nWhat small token outputs cost. The second row of the table above, a payee and the rest kept, with other amounts of KAS in each token output:\n"
    );
    println!("| KAS in each token output | Storage mass | Relay fee floor (sompi) | Txs/block |");
    println!("| ---: | ---: | ---: | ---: |");
    for (index, sompi) in [1, 2, 5, 10, 20].into_iter().enumerate() {
        let (opened, spend, outputs) = token_spend(
            &token_kit,
            &mut minter,
            0xf0 + 3 * index as u8,
            Held::Id,
            &[500],
            300,
            true,
            sompi * KAS,
        )?;
        let (tx, entries) = built(&token_kit, &opened, &spend, &outputs, false)?;
        let measured = Measurement::take(&tx, &entries)?;
        println!(
            "| {sompi} | {} | {} | {} |",
            thousands(measured.storage_mass),
            thousands(measured.relay_fee_floor_sompi),
            measured.mass_only_txs_per_block
        );
    }

    println!("\n## Inputs and outputs\n");
    println!(
        "Payments from one or more coins of 100 KAS each, 60 KAS of each paid out in equal parts. The rows vary the inputs with one payee, then the outputs with one coin. Outputs are the two successors, the payees and the change. The relay fee is not checked here: small payees raise the storage mass.\n"
    );
    println!(
        "| Inputs | Outputs | Estimated tx bytes | One-time-signature sigscheme script units | Compute mass |"
    );
    println!("| ---: | ---: | ---: | ---: | ---: |");
    let shapes = [(1, 1), (6, 1), (14, 1), (30, 1), (1, 5), (1, 13), (1, 29)];
    for (index, (count, payees)) in shapes.into_iter().enumerate() {
        let opened = open(&kit, 0x80 + 8 * index as u8, RESERVE)?;
        let (spend, outputs) = payment(&kit, &opened, 0x84 + 8 * index as u8, count, payees)?;
        let (tx, entries) = built(&kit, &opened, &spend, &outputs, false)?;
        let measured = Measurement::take(&tx, &entries)?;
        println!(
            "| {} | {} | {} | {} | {} |",
            measured.inputs,
            measured.outputs,
            thousands(measured.estimated_tx_bytes),
            thousands(measured.script_units[OTS_INPUT]),
            thousands(measured.compute_mass)
        );
    }

    println!("\n## The reserve: what small outputs cost\n");
    println!(
        "| Reserve of the account and of the one-time-signature sigscheme (KAS) | Storage mass | Relay fee floor (sompi) | Txs/block |"
    );
    println!("| ---: | ---: | ---: | ---: |");
    for (index, reserve) in [1, 2, 5, 10, 20, 50].into_iter().enumerate() {
        let opened = open(&kit, 0xc0 + 8 * index as u8, reserve * KAS)?;
        let (spend, outputs) = payment(&kit, &opened, 0xc4 + 8 * index as u8, 1, 1)?;
        let (tx, entries) = built(&kit, &opened, &spend, &outputs, false)?;
        let measured = Measurement::take(&tx, &entries)?;
        println!(
            "| {reserve} | {} | {} | {} |",
            thousands(measured.storage_mass),
            thousands(measured.relay_fee_floor_sompi),
            measured.mass_only_txs_per_block
        );
    }
    Ok(())
}
