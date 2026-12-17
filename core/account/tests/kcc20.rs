//! KCC-20 tokens held by an account.
//!
//! The token is the KCC-20 reference implementation's program: its source, compiled here and
//! accepted only because the result is the published program byte for byte. It is its authors'
//! reference implementation of a draft standard, and nobody reviewed it for this project. Every
//! transaction here runs in Rusty Kaspa's script engine with covenant rules on, the token's own
//! script included. That is local execution, not acceptance by a node, and it says nothing about
//! any deployed token.
//!
//! The token knows nothing about accounts. A token held at the account's address asks for an input
//! locked to that address, which is one of the account's coins at the address, and such a coin asks
//! for the account. A token held by the account's covenant ID asks for an input of that lineage,
//! which is the account output. Either way the question ends at the account, and the account lets
//! itself be spent only beside the controller it names.
//!
//! **The controllers here are open controllers, which check nothing.** So what these tests show is
//! what the token, the coin and the account enforce among themselves:
//!
//! - tokens arrive without the account taking part;
//! - they leave only in a transaction that spends the account beside the controller it names;
//! - the token's own rules hold inside such a transaction.
//!
//! They do not show that anybody in particular decided where the tokens go. With an open controller
//! anybody can build the account's transaction, and
//! `under_an_open_controller_anybody_moves_the_tokens` does. Who may, and over which outputs, is
//! the controller's to settle: `docs/controllers.md` says what a controller owes the framework.

mod common;

use argent_runtime::{EntryCall, InputSigScript, TxContext};
use common::*;
use kaa_core_account::{AccountRule, AddressRule};
use kaa_devkit_argent::{
    Kit,
    kcc20::{Layout, Token, TokenCoin, TokenOutput, TokenState, Transfer},
};
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh};
use kaspa_addresses::{Prefix, Version};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry},
};

/// Public fixture secrets. Never keys to anything.
const ALICE: [u8; 32] = [0xa1; 32];
const BOB: [u8; 32] = [0xb2; 32];
const THIEF: [u8; 32] = [0x66; 32];

/// A token input carries the token program in its witness, about 4 KB, so a transaction that moves
/// tokens pays more than the plain fixtures do.
const TOKEN_FEE: u64 = 3 * FEE;

/// Where the inputs sit when the transaction has one coin: the account, its controller, the coin,
/// then the first token input.
const ACCOUNT: usize = 0;
const CONTROLLER: usize = 1;
const ADDRESS: usize = 2;
const TOKEN: usize = 3;
/// The first token output of such a transaction when the coin's change is its only other output:
/// the two successors and the change come first.
const PAID: usize = 3;

/// An ordinary payment to the account's own address.
fn change(kit: &Kit<'_>, account: Hash, value: u64) -> TransactionOutput {
    TransactionOutput::new(value, kit.framework.address(account).unwrap().script_public_key())
}

/// What is left of one 10 KAS coin after the fee when `tokens` moves beside it. The coin pays for
/// every token output the transfer creates beyond those it spends, and takes back what the transfer
/// frees.
fn left_over(tokens: &Transfer) -> u64 {
    let extra = (tokens.outputs.len() as u64).saturating_sub(tokens.inputs.len() as u64)
        * TokenOutput::SOMPI;
    let surplus = (tokens.inputs.len() as u64).saturating_sub(tokens.outputs.len() as u64)
        * TokenOutput::SOMPI;
    10 * KAS - TOKEN_FEE - extra + surplus
}

/// An account behind an open controller, one 10 KAS coin, and a token it can be given.
struct Scene {
    account: AccountCoin,
    controller: Controller,
    coin: Coin,
    minter: Minter,
}

impl Scene {
    fn new(kit: &Kit<'_>) -> Self {
        let (account, controller) = open_account(kit, 0x71);
        let coin = kit.deposit(account.id, 0x72, 10 * KAS);
        Self { account, controller, coin, minter: Minter::launch(kit, 0x73) }
    }

    fn id(&self) -> Hash {
        self.account.id
    }

    /// `amount` tokens held at the account's address: what a sender pays who has only the address.
    fn at_address(&mut self, kit: &Kit<'_>, tag: u8, amount: u64) -> TokenCoin {
        let state = TokenState::held_at(kit, self.id(), amount, Token::EXTENSION).unwrap();
        self.minter.mint(kit, tag, state)
    }

    /// `amount` tokens held by the account ID: the default form.
    fn by_id(&mut self, kit: &Kit<'_>, tag: u8, amount: u64) -> TokenCoin {
        let state = TokenState::held_by(self.id(), amount, Token::EXTENSION);
        self.minter.mint(kit, tag, state)
    }

    /// The account's transaction that spends the coin for the fee and moves `tokens`, after the
    /// checks a wallet makes.
    fn moving(&self, kit: &Kit<'_>, tokens: &Transfer) -> (Transaction, Vec<UtxoEntry>) {
        Transfer::check_all(kit, self.id(), std::slice::from_ref(tokens), true).unwrap();
        self.laid_out(kit, tokens).unwrap()
    }

    /// The same layout with nothing checked first.
    fn laid_out(
        &self,
        kit: &Kit<'_>,
        tokens: &Transfer,
    ) -> Result<(Transaction, Vec<UtxoEntry>), argent_runtime::BuilderError> {
        let back = change(kit, self.id(), left_over(tokens));
        let coins = std::slice::from_ref(&self.coin);
        try_token_spend(
            kit,
            &self.account,
            &self.controller,
            coins,
            &[back],
            std::slice::from_ref(tokens),
            token_layout(1),
        )
    }

    /// Why a wallet would not build `tokens` into this account's transaction.
    fn refusal(&self, kit: &Kit<'_>, tokens: &Transfer) -> String {
        Transfer::check_all(kit, self.id(), std::slice::from_ref(tokens), true)
            .unwrap_err()
            .to_string()
    }
}

/// One transfer of `inputs` to `outputs`.
fn transfer(inputs: Vec<TokenCoin>, outputs: Vec<TokenState>) -> Transfer {
    Transfer { inputs, outputs: outputs.into_iter().map(TokenOutput::of).collect() }
}

/// `outputs` as the token outputs that input `leader` admits.
fn admitted_by(
    outputs: &[TransactionOutput],
    leader: usize,
    token_id: Hash,
) -> Vec<TransactionOutput> {
    let binding = Some(CovenantBinding::new(leader as u16, token_id));
    outputs
        .iter()
        .map(|output| {
            TransactionOutput::with_covenant(
                output.value,
                output.script_public_key.clone(),
                binding,
            )
        })
        .collect()
}

/// A covenant output that anyone can spend and that objects to nothing: its redeem script is
/// OP_TRUE. It stands in for whatever somebody might put where an account belongs.
fn open_covenant(tag: u8, id: Hash) -> Extra {
    let script = kaspa_txscript::pay_to_script_hash_script(&[0x51]);
    Extra {
        coin: Coin {
            utxo: UtxoEntry::new(RESERVE, script, 1, false, Some(id)),
            ..Coin::ordinary(tag, RESERVE)
        },
        unlock: vec![1, 0x51],
    }
}

// ---------------------------------------------------------------------------
// The token program
// ---------------------------------------------------------------------------

#[test]
fn the_token_is_the_published_reference_program() {
    let token = Token::reference();
    assert_eq!((token.max_inputs, token.max_outputs), (3, 3));
    for scheme in [TokenState::OWNER_P2SH, TokenState::OWNER_COVENANT_ID] {
        assert!(token.owner_schemes.contains(&scheme));
    }
    assert_eq!(token.actor(), "kcc20_public_mint::KCC20");

    // The scripts in use are the ones the reference publishes.
    let artifact = Token::checkout().join("fixtures/public-mint/artifact.json");
    let published: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&artifact).unwrap()).unwrap();
    let contracts = published["sil_abi"]["contracts"].as_object().unwrap();
    assert_eq!(contracts.len(), 3);
    for (name, contract) in contracts {
        let ours = serde_json::to_value(&token.artifact.sil_abi.contracts[name].compiled).unwrap();
        assert_eq!(contract["compiled"], ours, "{name}");
    }
    // The pinned Argent does not read the published artifact itself: it is written in the format
    // of the Argent that built it, although its scripts are the ones this compiler produces. That
    // format never reaches the chain and a script does, which is why the source is compiled again
    // and the scripts are what is compared.
    let error = Token::load(&Token::configuration()).err().unwrap().to_string();
    assert!(error.contains("invalid type"), "{error}");

    // A source that compiles to anything else is not that token.
    let directory = tempfile::tempdir().unwrap();
    let sources = directory.path().join("contracts");
    std::fs::create_dir(&sources).unwrap();
    for name in ["kcc20.ag", "public_mint.ag", "token_seed.ag"] {
        let source =
            std::fs::read_to_string(Token::checkout().join("contracts").join(name)).unwrap();
        let edited =
            source.replace("const int MAX_TOKEN_OUTPUTS = 3;", "const int MAX_TOKEN_OUTPUTS = 4;");
        assert_eq!(edited != source, name == "kcc20.ag");
        std::fs::write(sources.join(name), edited).unwrap();
    }
    let error = Token::compile(
        &Token::configuration(),
        &sources.join("public_mint.ag"),
        &directory.path().join("out"),
    );
    assert!(error.err().unwrap().to_string().contains("other than the published one"));

    // A configuration that names entrypoints the program does not have, or allows no token input at
    // all, is refused when it is read.
    let published = std::fs::read_to_string(Token::configuration()).unwrap();
    std::fs::copy(&artifact, directory.path().join("artifact.json")).unwrap();
    for (from, to, reason) in [
        (
            "\"transfer\": \"transfer\"",
            "\"transfer\": \"send\"",
            "no contract with the configured transfer entrypoints",
        ),
        ("\"max_token_inputs\": 3", "\"max_token_inputs\": 0", "at least one input and one output"),
    ] {
        assert!(published.contains(from));
        let configuration = directory.path().join("kcc20.json");
        std::fs::write(&configuration, published.replace(from, to)).unwrap();
        let error = Token::load_with(&configuration, token.artifact.clone());
        let error = error.err().unwrap().to_string();
        assert!(error.contains(reason), "{error}");
    }
}

// ---------------------------------------------------------------------------
// Receiving
// ---------------------------------------------------------------------------

#[test]
fn tokens_reach_an_account_without_the_account_taking_part() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let id = scene.id();
    // Neither the account, nor its controller, nor one of its coins is in a deposit.
    let receive_script = kit.framework.address(id).unwrap().script_public_key();
    let ours = [id, scene.controller.id];
    let untouched = |entries: &[UtxoEntry]| {
        entries.iter().all(|entry| {
            !entry.covenant_id.is_some_and(|id| ours.contains(&id))
                && entry.script_public_key != receive_script
        })
    };

    // The address form. What the token output names is the script hash in the account's receive
    // address, under KCC-2's `p2sh/v1`. A sender needs the address and nothing else.
    let at_address = TokenState::held_at(&kit, id, 300, Token::EXTENSION).unwrap();
    assert_eq!(at_address.owner_scheme, TokenState::OWNER_P2SH);
    let address = kit.framework.address(id).unwrap().p2sh(Prefix::Testnet);
    assert_eq!(address.version, Version::ScriptHash);
    assert_eq!(address.payload.as_slice(), at_address.owner);
    assert_eq!(kit.framework.address_commitment(id).unwrap(), at_address.owner);
    // The covenant-ID form names the account ID, under `covenant-id/v1`.
    let by_id = TokenState::held_by(id, 200, Token::EXTENSION);
    assert_eq!((by_id.owner_scheme, by_id.owner), (TokenState::OWNER_COVENANT_ID, id.as_bytes()));
    // Both are closed to borrowed receive unless the sender chooses otherwise.
    assert_eq!(
        (at_address.borrow_scheme, by_id.borrow_scheme),
        (TokenState::BORROW_DISABLED, TokenState::BORROW_DISABLED)
    );

    // An ordinary KCC-20 transfer by a key holder pays both forms.
    let alice = scene.minter.mint(&kit, 0x74, TokenState::key_held(&ALICE, 500));
    let (sent, entries) = key_transfer(
        &kit,
        &alice,
        &ALICE,
        &[TokenOutput::of(at_address), TokenOutput::of(by_id)],
        0x75,
    );
    sent.assert_accepted(&entries);
    assert!(untouched(&entries));
    // So does a mint.
    let minted_state = TokenState::held_at(&kit, id, 50, Token::EXTENSION).unwrap();
    let (minted, entries) = scene.minter.mint_tx(&kit, 0x76, minted_state);
    assert!(untouched(&entries));

    // What arrived is the account's: one transaction of the account moves all three outputs on.
    let received = vec![
        TokenCoin::from_output(&sent, 0, at_address),
        TokenCoin::from_output(&sent, 1, by_id),
        TokenCoin::from_output(&minted, 1, minted_state),
    ];
    let (tx, entries) =
        scene.moving(&kit, &transfer(received, vec![TokenState::key_held(&BOB, 550)]));
    tx.assert_accepted(&entries);
}

#[test]
fn a_sender_tops_up_the_accounts_tokens_without_the_account() {
    use argent_runtime::{EntryCall, TxContext, args};
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let id = scene.id();
    // An output the account holds, open to anyone who adds at least one token. KCC-20 calls this
    // borrowed receive: the sender spends the account's output and must return it with more in it.
    let borrowable = |amount| TokenState {
        borrow_scheme: TokenState::BORROW_AMOUNT_THRESHOLD,
        ..TokenState::held_by(id, amount, Token::EXTENSION)
    };
    let open = scene.minter.mint(&kit, 0x74, borrowable(200));
    let alice = scene.minter.mint(&kit, 0x75, TokenState::key_held(&ALICE, 100));

    // Alice adds 11 tokens. The account's output leads the transfer on the borrowed path, and Alice
    // signs for her own.
    let after = [borrowable(211), TokenState::key_held(&ALICE, 89)];
    let next: Vec<_> = after.iter().map(|state| state.artifact().unwrap()).collect();
    let lead = EntryCall::new("transfer").args(args![next.clone(), vec![Transfer::PATH_BORROW]]);
    let follow = EntryCall::new("transfer_delegator")
        .args_with(|tx, index| args![tx.signature_by(index, &ALICE)]);
    let funding = Coin::ordinary(0x76, KAS + FEE);
    let binding = CovenantBinding::new(0, scene.minter.token_id);
    let context = TxContext::new()
        .actor_input(
            Token::reference().actor(),
            open.state.artifact().unwrap(),
            lead,
            open.coin.outpoint,
            open.coin.utxo.clone(),
            0,
        )
        .actor_input(
            Token::reference().actor(),
            alice.state.artifact().unwrap(),
            follow,
            alice.coin.outpoint,
            alice.coin.utxo.clone(),
            0,
        )
        .input(funding.outpoint, funding.utxo.clone(), InputSigScript::ordinary(), 0)
        .actor_output(Token::reference().actor(), next[0].clone(), binding, TokenOutput::SOMPI)
        .actor_output(Token::reference().actor(), next[1].clone(), binding, TokenOutput::SOMPI);
    let topped_up = kit.build(&context).unwrap();
    let entries = vec![open.coin.utxo.clone(), alice.coin.utxo.clone(), funding.utxo];
    topped_up.assert_accepted(&entries);
    // Neither the account nor its controller is in the transaction.
    let ours = [id, scene.controller.id];
    assert!(entries.iter().all(|entry| !entry.covenant_id.is_some_and(|id| ours.contains(&id))));

    // The account still holds the output, now with more in it, and moves it.
    let topped = TokenCoin::from_output(&topped_up, 0, after[0]);
    assert_eq!(topped.state.owner, id.as_bytes());
    let (tx, entries) =
        scene.moving(&kit, &transfer(vec![topped.clone()], vec![TokenState::key_held(&BOB, 211)]));
    tx.assert_accepted(&entries);

    // But it is another output than before. A transaction of the account that was built to spend
    // the old one names an outpoint that the top-up has spent, and can no longer confirm. The
    // scripts have no objection to an open output, and neither has `check`.
    let stale = transfer(vec![open.clone()], vec![TokenState::key_held(&BOB, 200)]);
    let (old, entries) = scene.moving(&kit, &stale);
    old.assert_accepted(&entries);
    assert_eq!(old.inputs[TOKEN].previous_outpoint, open.coin.outpoint);
    assert_eq!(topped_up.inputs[0].previous_outpoint, open.coin.outpoint);
    assert_ne!(topped.coin.outpoint, open.coin.outpoint);

    // A sigscheme whose keys sign once cannot afford that, and asks `check_closed_to_borrowing`
    // before it signs.
    let closed = |tokens: &Transfer| {
        Transfer::check_closed_to_borrowing(&kit, id, std::slice::from_ref(tokens))
    };
    let error = closed(&stale).unwrap_err().to_string();
    assert!(error.contains("is open to borrowed receive"), "{error}");
    // Nor does such an account leave its own tokens open, in either form.
    let held = scene.by_id(&kit, 0x77, 300);
    let at_address = TokenState::held_at(&kit, id, 300, Token::EXTENSION).unwrap();
    for kept in [
        borrowable(300),
        TokenState { borrow_scheme: TokenState::BORROW_AMOUNT_THRESHOLD, ..at_address },
    ] {
        let tokens = transfer(vec![held.clone()], vec![kept]);
        Transfer::check_all(&kit, id, std::slice::from_ref(&tokens), true).unwrap();
        let error = closed(&tokens).unwrap_err().to_string();
        assert!(error.contains("the account keeps is open to borrowed receive"), "{error}");
    }
    // Paying somebody else into an open output is their business.
    let theirs = TokenState {
        borrow_scheme: TokenState::BORROW_AMOUNT_THRESHOLD,
        ..TokenState::key_held(&BOB, 300)
    };
    closed(&transfer(vec![held.clone()], vec![theirs])).unwrap();
    closed(&transfer(vec![held], vec![TokenState::key_held(&BOB, 300)])).unwrap();
}

// ---------------------------------------------------------------------------
// Moving
// ---------------------------------------------------------------------------

#[test]
fn tokens_at_the_address_move_beside_a_coin_there() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let id = scene.id();
    let held = scene.at_address(&kit, 0x74, 500);

    // 300 to Bob, the rest back to the address. The token asks for an input locked to the address's
    // script. A coin at the account's address is one, the coin asks for the account, and the
    // account asks for its controller.
    let kept = TokenState::held_at(&kit, id, 200, Token::EXTENSION).unwrap();
    let tokens = transfer(vec![held.clone()], vec![TokenState::key_held(&BOB, 300), kept]);
    let (tx, entries) = scene.moving(&kit, &tokens);
    tx.assert_accepted(&entries);
    // The account, the controller, the coin and the token. The two successors, the change and the
    // two token outputs, which the token input admits to its lineage.
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (4, 5));
    for index in [PAID, PAID + 1] {
        assert_eq!(
            tx.outputs[index].covenant,
            Some(CovenantBinding::new(TOKEN as u16, scene.minter.token_id))
        );
    }
    assert_eq!(
        tx.outputs[PAID].script_public_key,
        Token::reference().script(&kit, &TokenState::key_held(&BOB, 300)).unwrap()
    );
    // The token input carries its program, the two new states and a few bytes more. Nothing in it
    // is a signature.
    let program = Token::reference().artifact.sil_abi.contracts["KCC20"].compiled.bytecode.len();
    let witness = tx.inputs[TOKEN].signature_script.len();
    assert!(
        witness > program && witness < program + 64 + 2 * 112,
        "{witness} bytes for a {program}-byte program"
    );

    // What Bob received is an ordinary token output: his key moves it on.
    let bob = TokenCoin::from_output(&tx, PAID as u32, TokenState::key_held(&BOB, 300));
    let (sent, entries) =
        key_transfer(&kit, &bob, &BOB, &[TokenOutput::of(TokenState::key_held(&ALICE, 300))], 0x75);
    sent.assert_accepted(&entries);
    // What the account kept moves again, beside the coin's change.
    let account = scene.account.successor(&scene.account.account, &tx, 0).unwrap();
    let controller = scene.controller.successor(&tx);
    assert_eq!(account.id, id);
    let coin = Coin::from_output(&tx, 2).unwrap();
    let back = change(&kit, id, coin.utxo.amount - TOKEN_FEE);
    let rest = transfer(
        vec![TokenCoin::from_output(&tx, PAID as u32 + 1, kept)],
        vec![TokenState::key_held(&ALICE, 200)],
    );
    Transfer::check_all(&kit, id, std::slice::from_ref(&rest), true).unwrap();
    let (next, entries) =
        token_spend(&kit, &account, &controller, &[coin], &[back], std::slice::from_ref(&rest));
    next.assert_accepted(&entries);

    // With no coin among the inputs there is nothing to point at, and a wallet is told so.
    let error = Transfer::check_all(&kit, id, std::slice::from_ref(&tokens), false)
        .unwrap_err()
        .to_string();
    assert!(error.contains("need one of its KAS coins"), "{error}");
    // Only an input locked to the address will do. Pointed at the account, at the controller or at
    // itself, the token refuses.
    for pointed in [ACCOUNT, CONTROLLER, TOKEN] {
        let layout = Layout { first_input: TOKEN, coin: Some(pointed) };
        let back = change(&kit, id, left_over(&tokens));
        let coins = std::slice::from_ref(&scene.coin);
        let built = try_token_spend(
            &kit,
            &scene.account,
            &scene.controller,
            coins,
            &[back],
            std::slice::from_ref(&tokens),
            layout,
        );
        assert_eq!(refused_input(built), TOKEN, "pointed at input {pointed}");
    }
    // Any coin at the account's address will do, whoever paid it in and however little it holds.
    let small = kit.deposit(id, 0x7a, KAS / 5);
    let coins = [scene.coin.clone(), small];
    let back = change(&kit, id, left_over(&tokens));
    let layout = Layout { first_input: 4, coin: Some(3) };
    let (tx, entries) = try_token_spend(
        &kit,
        &scene.account,
        &scene.controller,
        &coins,
        &[back],
        std::slice::from_ref(&tokens),
        layout,
    )
    .unwrap();
    tx.assert_accepted(&entries);
}

#[test]
fn tokens_held_by_covenant_id_move_beside_the_account() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let held = scene.by_id(&kit, 0x74, 500);
    let tokens = transfer(vec![held], vec![TokenState::key_held(&BOB, 500)]);

    // The token asks for an input of the account's lineage, and the account output is the only one
    // there is. No coin is needed: the account, its controller and the token are a whole
    // transaction. (It pays no fee here. The scripts do not ask for one.)
    Transfer::check_all(&kit, scene.id(), std::slice::from_ref(&tokens), false).unwrap();
    let (tx, entries) = token_spend(
        &kit,
        &scene.account,
        &scene.controller,
        &[],
        &[],
        std::slice::from_ref(&tokens),
    );
    tx.assert_accepted(&entries);
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (3, 3));
    assert_eq!(tx.outputs[2].covenant, Some(CovenantBinding::new(2, scene.minter.token_id)));

    // Beside a coin it moves the same way.
    let (tx, entries) = scene.moving(&kit, &tokens);
    tx.assert_accepted(&entries);
    assert_eq!(
        tx.outputs[PAID].covenant,
        Some(CovenantBinding::new(TOKEN as u16, scene.minter.token_id))
    );
}

#[test]
fn tokens_move_with_the_account_away_from_input_0() {
    // The account stands at any input. Here a coin of whoever pays the fee stands at input 0, the
    // account at input 1, its controller right after it, then the coin and two token outputs in one
    // transfer: one held by the account ID, which asks for an input of the account's lineage
    // anywhere, and one held at the account's address, whose witness points at the coin. The
    // runtime runs every input as it builds.
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let id = scene.id();
    let by_id = scene.by_id(&kit, 0x74, 500);
    let at_address = scene.at_address(&kit, 0x75, 300);
    let transfers = [transfer(
        vec![by_id, at_address],
        vec![TokenState::key_held(&BOB, 500), TokenState::key_held(&ALICE, 300)],
    )];
    Transfer::check_all(&kit, id, &transfers, true).unwrap();
    let payer = Coin::ordinary(0x76, KAS);
    let controller = &scene.controller;
    let mut context = scene
        .account
        .enter(
            TxContext::new()
                .input(payer.outpoint, payer.utxo.clone(), InputSigScript::ordinary(), 0)
                .output(ScriptPublicKey::ordinary(), None, KAS - FEE),
            &scene.account.account,
            1,
        )
        .unwrap()
        .actor_input(
            OPEN,
            controller.state(),
            EntryCall::new("spend"),
            controller.coin.outpoint,
            controller.coin.utxo.clone(),
            0,
        )
        .actor_output(
            OPEN,
            controller.state(),
            CovenantBinding::new(2, controller.id),
            controller.coin.utxo.amount,
        );
    context = kit.address_input(context, id, &scene.coin).unwrap();
    let layout = Layout { first_input: 4, coin: Some(3) };
    context = Transfer::append_inputs(context, &kit, id, &transfers, layout).unwrap();
    let back = change(&kit, id, 10 * KAS - TOKEN_FEE);
    context = context.output(back.script_public_key, back.covenant, back.value);
    context = Transfer::append_outputs(context, &kit, &transfers, layout).unwrap();
    let tx = kit.build(&context).unwrap();
    let entries: Vec<UtxoEntry> = [&payer, &scene.account.coin, &controller.coin, &scene.coin]
        .into_iter()
        .chain(Transfer::coins(&transfers))
        .map(|coin| coin.utxo.clone())
        .collect();
    tx.assert_accepted(&entries);
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (6, 6));
    let account = scene.account.successor(&scene.account.account, &tx, 1).unwrap();
    assert_eq!(account.id, id);
    for (index, state) in
        [(4, TokenState::key_held(&BOB, 500)), (5, TokenState::key_held(&ALICE, 300))]
    {
        assert_eq!(
            tx.outputs[index].script_public_key,
            Token::reference().script(&kit, &state).unwrap()
        );
    }

    // Without the account the same tokens do not move: the coin stands in its place, and the token
    // held by the account ID refuses, as does the coin. Built by hand, because the runtime runs
    // what it builds.
    let mut inputs = vec![
        Extra::ordinary(payer.clone()),
        Extra::ordinary(Coin::ordinary(0x77, RESERVE)),
        Extra::controller(controller),
    ];
    inputs.push(Extra::address(&kit, id, scene.coin.clone()));
    let mut outputs = tx.outputs.clone();
    outputs[1] = TransactionOutput::new(RESERVE, ScriptPublicKey::ordinary());
    for (input, witness) in tx.inputs[4..].iter().zip(Transfer::coins(&transfers)) {
        inputs.push(Extra { coin: witness.clone(), unlock: input.signature_script.clone() });
    }
    let (without, entries) = raw(&inputs, &outputs);
    for index in [3, 4] {
        assert_rejected(&without, &entries, index);
    }
}

#[test]
fn several_token_outputs_merge_in_one_transaction() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let first = scene.by_id(&kit, 0x74, 300);
    let second = scene.at_address(&kit, 0x75, 200);
    let third = scene.by_id(&kit, 0x76, 100);

    // The first input leads and the token's rules run there. The others only show that their owner
    // agrees, each in the way its scheme asks: the second points at the coin, the third at nothing.
    let merge = transfer(vec![first, second, third], vec![TokenState::key_held(&BOB, 600)]);
    let (tx, entries) = scene.moving(&kit, &merge);
    tx.assert_accepted(&entries);
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (6, 4));
    assert_eq!(
        tx.outputs[PAID].covenant,
        Some(CovenantBinding::new(TOKEN as u16, scene.minter.token_id))
    );
    // A delegator's witness is its program and at most one byte of argument.
    let leader = tx.inputs[TOKEN].signature_script.len();
    for delegator in [TOKEN + 1, TOKEN + 2] {
        assert!(tx.inputs[delegator].signature_script.len() < leader);
    }

    // A fourth input is more than this token moves at once.
    let fourth = scene.by_id(&kit, 0x77, 50);
    let mut over = merge.clone();
    over.inputs.push(fourth);
    over.outputs[0].state.amount = 650;
    let error = scene.refusal(&kit, &over);
    assert!(error.contains("at most 3 inputs"), "{error}");
    // The Argent runtime will not lay it out either: the token's interface gives a leader at most
    // two further inputs. The bound inside the token's script is not what answers here.
    let error = scene.laid_out(&kit, &over).err().unwrap();
    assert!(
        matches!(
            error,
            argent_runtime::BuilderError::LeaderActorInputCardinalityMismatch {
                maximum: 3,
                found: 4,
                ..
            }
        ),
        "{error}"
    );
}

#[test]
fn two_tokens_move_in_one_transaction() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let id = scene.id();
    let mut other = Minter::launch(&kit, 0x83);
    assert_ne!(other.token_id, scene.minter.token_id);
    let gold = scene.at_address(&kit, 0x74, 500);
    let silver = other.mint(&kit, 0x84, TokenState::held_by(id, 70, Token::EXTENSION));

    let transfers = vec![
        transfer(vec![gold], vec![TokenState::key_held(&BOB, 500)]),
        transfer(vec![silver], vec![TokenState::key_held(&ALICE, 70)]),
    ];
    Transfer::check_all(&kit, id, &transfers, true).unwrap();
    assert_eq!((Transfer::input_count(&transfers), Transfer::output_count(&transfers)), (2, 2));
    let back = change(&kit, id, 10 * KAS - TOKEN_FEE);
    let (tx, entries) = token_spend(
        &kit,
        &scene.account,
        &scene.controller,
        std::slice::from_ref(&scene.coin),
        &[back],
        &transfers,
    );
    tx.assert_accepted(&entries);
    // Each token's outputs are admitted by its own leader.
    assert_eq!(tx.outputs[3].covenant, Some(CovenantBinding::new(3, scene.minter.token_id)));
    assert_eq!(tx.outputs[4].covenant, Some(CovenantBinding::new(4, other.token_id)));
    // What a controller signs for them is what the transaction holds.
    let created = Transfer::created(&kit, &transfers, token_layout(1)).unwrap();
    for (output, created) in tx.outputs[3..].iter().zip(&created) {
        assert_eq!(
            (output.value, &output.script_public_key, output.covenant),
            (created.value, &created.script_public_key, created.covenant)
        );
    }

    // One token cannot be split over two transfers: its rules run once.
    let half = scene.by_id(&kit, 0x75, 10);
    let mut twice = transfers.clone();
    twice[1] = transfer(vec![half], vec![TokenState::key_held(&ALICE, 10)]);
    let error = Transfer::check_all(&kit, id, &twice, true).unwrap_err().to_string();
    assert!(error.contains("one transfer per token"), "{error}");
}

// ---------------------------------------------------------------------------
// Attacks. Every witness in these transactions is one that anybody could write: a token input's
// holds the program, the new states and a path byte, and an account's or an address's holds no
// secret either.
// ---------------------------------------------------------------------------

/// What somebody needs to put the account's tokens into a transaction of their own: the token input
/// with a witness that sends 300 of the 500 to the thief's key, and the two token outputs, taken
/// from the transaction the account itself would make.
struct Loot {
    token: Extra,
    outputs: Vec<TransactionOutput>,
}

impl Loot {
    fn admitted_by(&self, leader: usize, token_id: Hash) -> Vec<TransactionOutput> {
        admitted_by(&self.outputs, leader, token_id)
    }
}

fn loot(kit: &Kit<'_>, scene: &Scene, held: TokenCoin) -> Loot {
    let kept = TokenState { amount: 200, ..held.state };
    let (tx, entries) = scene
        .moving(kit, &transfer(vec![held.clone()], vec![TokenState::key_held(&THIEF, 300), kept]));
    tx.assert_accepted(&entries);
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (4, 5));
    Loot {
        token: Extra { coin: held.coin, unlock: tx.inputs[TOKEN].signature_script.clone() },
        outputs: tx.outputs[PAID..].to_vec(),
    }
}

#[test]
fn a_token_does_not_move_without_its_account() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let token_id = scene.minter.token_id;
    let by_id = scene.by_id(&kit, 0x74, 500);
    let by_id = loot(&kit, &scene, by_id);
    // The witness of a token held at the address names input 2 as the one locked to that address.
    let at_address = scene.at_address(&kit, 0x75, 500);
    let at_address = loot(&kit, &scene, at_address);

    // Somebody else's account, with a controller, a coin and change of its own.
    let (thief, thiefs_controller) = open_account(&kit, 0x91);
    let thiefs_coin = kit.deposit(thief.id, 0x92, 10 * KAS);
    let thiefs_change = TransactionOutput::new(
        10 * KAS - TokenOutput::SOMPI - TOKEN_FEE,
        kit.framework.address(thief.id).unwrap().script_public_key(),
    );
    // That account's own transaction with `loot` behind it.
    let beside = |loot: &Loot, coin: Coin, coin_of: Hash| {
        let (mut inputs, mut outputs) =
            honest(&kit, &thief, &thiefs_controller, &[], std::slice::from_ref(&thiefs_change));
        inputs.push(Extra::address(&kit, coin_of, coin));
        inputs.push(loot.token.clone());
        outputs.extend(loot.admitted_by(TOKEN, token_id));
        raw(&inputs, &outputs)
    };

    // 1. The token input alone.
    let (alone, entries) = raw(std::slice::from_ref(&by_id.token), &by_id.admitted_by(0, token_id));
    assert_rejected(&alone, &entries, 0);

    // 2. Beside another account, that account's controller and one of its coins. Those three have
    //    nothing to object to. The token asks for an input of its own account's lineage, and none
    //    is there.
    let (stolen, entries) = beside(&by_id, thiefs_coin.clone(), thief.id);
    for index in [ACCOUNT, CONTROLLER, ADDRESS] {
        stolen.assert_passes(&entries, index);
    }
    assert_rejected(&stolen, &entries, TOKEN);

    // 3. The same for tokens held at the address. They ask for an input locked to that address, and
    //    the coin at input 2 is locked to another account's.
    let (stolen, entries) = beside(&at_address, thiefs_coin.clone(), thief.id);
    for index in [ACCOUNT, CONTROLLER, ADDRESS] {
        stolen.assert_passes(&entries, index);
    }
    assert_rejected(&stolen, &entries, TOKEN);

    // 4. So the thief brings an input that is locked to the victim's address. Anyone can make one:
    //    it is a payment to that address. Now the token is content, and the coin is not. It asks
    //    for the account it belongs to, and input 0 is another account.
    let bait = kit.deposit(scene.id(), 0x93, KAS);
    let (stolen, entries) = beside(&at_address, bait.clone(), scene.id());
    for index in [ACCOUNT, CONTROLLER, TOKEN] {
        stolen.assert_passes(&entries, index);
    }
    assert_rejected(&stolen, &entries, ADDRESS);
    // The same with no account in the transaction at all, only coins.
    let coins =
        [Extra::ordinary(Coin::ordinary(0x94, KAS)), Extra::ordinary(Coin::ordinary(0x95, KAS))];
    let mut inputs = coins.to_vec();
    inputs.push(Extra::address(&kit, scene.id(), bait));
    inputs.push(at_address.token.clone());
    let (stolen, entries) = raw(&inputs, &at_address.admitted_by(TOKEN, token_id));
    for index in [0, 1, TOKEN] {
        stolen.assert_passes(&entries, index);
    }
    assert_rejected(&stolen, &entries, ADDRESS);

    // 5. The victim's account output itself, beside the thief's controller. The token sees its
    //    account. The account does not see the controller it names.
    let inputs = [
        Extra::account(&scene.account, scene.account.account.controller),
        Extra::controller(&thiefs_controller),
        by_id.token.clone(),
    ];
    let mut outputs = vec![
        account_output(&scene.account, &scene.account.account, scene.account.coin.utxo.amount, 0),
        controller_output(&kit, &thiefs_controller, 1),
    ];
    outputs.extend(by_id.admitted_by(2, token_id));
    let (stolen, entries) = raw(&inputs, &outputs);
    stolen.assert_passes(&entries, CONTROLLER);
    stolen.assert_passes(&entries, 2);
    assert_rejected(&stolen, &entries, ACCOUNT);
    // And with no controller at all: the token sits where the controller belongs.
    let inputs =
        [Extra::account(&scene.account, scene.account.account.controller), by_id.token.clone()];
    let mut outputs = vec![account_output(
        &scene.account,
        &scene.account.account,
        scene.account.coin.utxo.amount,
        0,
    )];
    outputs.extend(by_id.admitted_by(1, token_id));
    let (stolen, entries) = raw(&inputs, &outputs);
    stolen.assert_passes(&entries, 1);
    assert_rejected(&stolen, &entries, ACCOUNT);

    // 6. A token the thief's account does hold moves in the very layout of attempt 2. The owner
    //    named in the token is all that differed.
    let theirs =
        scene.minter.mint(&kit, 0x96, TokenState::held_by(thief.id, 500, Token::EXTENSION));
    let kept = TokenState { amount: 200, ..theirs.state };
    let tokens = transfer(vec![theirs.clone()], vec![TokenState::key_held(&THIEF, 300), kept]);
    let back = change(&kit, thief.id, left_over(&tokens));
    let (own, _) = token_spend(
        &kit,
        &thief,
        &thiefs_controller,
        std::slice::from_ref(&thiefs_coin),
        &[back],
        std::slice::from_ref(&tokens),
    );
    let own = Loot {
        token: Extra { coin: theirs.coin, unlock: own.inputs[TOKEN].signature_script.clone() },
        outputs: own.outputs[PAID..].to_vec(),
    };
    let (moved, entries) = beside(&own, thiefs_coin, thief.id);
    moved.assert_accepted(&entries);
}

#[test]
fn a_tokens_safety_rests_on_one_rule_of_the_address_and_one_of_the_account() {
    // Two of the attempts above, each against the framework and against a copy of it with one rule
    // taken out. The framework refuses and the copy accepts every input, so that rule is what stood
    // between the token and whoever wrote the transaction. The token's script is the same in both.

    // Tokens held at the address, an input locked to that address that somebody paid in, and two
    // coins. No account anywhere.
    let with_a_coin_alone = |kit: &Kit<'_>| {
        let mut scene = Scene::new(kit);
        let held = scene.at_address(kit, 0x75, 500);
        let held = loot(kit, &scene, held);
        let bait = kit.deposit(scene.id(), 0x93, KAS);
        let inputs = [
            Extra::ordinary(Coin::ordinary(0x94, KAS)),
            Extra::ordinary(Coin::ordinary(0x95, KAS)),
            Extra::address(kit, scene.id(), bait),
            held.token.clone(),
        ];
        raw(&inputs, &held.admitted_by(TOKEN, scene.minter.token_id))
    };
    let (tx, entries) = with_a_coin_alone(&token_kit());
    assert_rejected(&tx, &entries, ADDRESS);
    let (tx, entries) = with_a_coin_alone(&token_kit().without_rule(AddressRule::AccountIsSpent));
    tx.assert_accepted(&entries);

    // Tokens held by covenant ID, the account, and right after it a controller that the account
    // does not name.
    let beside_another_controller = |kit: &Kit<'_>| {
        let mut scene = Scene::new(kit);
        let held = scene.by_id(kit, 0x74, 500);
        let held = loot(kit, &scene, held);
        let other = open_controller(kit, 0x91);
        assert_ne!(other.id, scene.account.account.controller);
        let inputs = [
            Extra::account(&scene.account, scene.account.account.controller),
            Extra::controller(&other),
            held.token.clone(),
        ];
        let mut outputs = vec![
            account_output(
                &scene.account,
                &scene.account.account,
                scene.account.coin.utxo.amount,
                0,
            ),
            controller_output(kit, &other, 1),
        ];
        outputs.extend(held.admitted_by(2, scene.minter.token_id));
        raw(&inputs, &outputs)
    };
    let (tx, entries) = beside_another_controller(&token_kit());
    assert_rejected(&tx, &entries, ACCOUNT);
    let (tx, entries) =
        beside_another_controller(&token_kit().without_rule(AccountRule::ControllerFollowsAccount));
    tx.assert_accepted(&entries);
}

#[test]
fn what_a_token_takes_for_its_account_is_any_input_of_that_lineage() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let token_id = scene.minter.token_id;
    let by_id = scene.by_id(&kit, 0x74, 500);
    let by_id = loot(&kit, &scene, by_id);

    // This is the one transaction here that cannot exist. Beside a pretended output that carries
    // the account's ID and objects to nothing, the token is content: to the token, any input of
    // that lineage is the owner. No such output can be made. The account's script returns one
    // successor, and consensus admits no other output under its ID. Tokens held by covenant ID are
    // as safe as that, and as what the one account output asks for.
    let stand_in = open_covenant(0x96, scene.id());
    let (led, pretended) = raw(&[by_id.token.clone(), stand_in], &by_id.admitted_by(0, token_id));
    led.assert_accepted(&pretended);
    // The same stand-in under any other ID is nothing to the token.
    let other = open_covenant(0x96, Hash::from_bytes([0x99; 32]));
    let (led, pretended) = raw(&[by_id.token.clone(), other], &by_id.admitted_by(0, token_id));
    assert_rejected(&led, &pretended, 0);
}

#[test]
fn under_an_open_controller_anybody_moves_the_tokens() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let id = scene.id();
    let held = scene.at_address(&kit, 0x74, 500);

    // Nobody signs anything in this transaction. The open controller asks for nothing, so whoever
    // builds the account's transaction decides where its tokens go, and its KAS with them. The
    // framework has done its part: the tokens left only beside the account and the controller it
    // names. Whether that controller's owner agreed is what a real controller settles, by
    // authenticating every output of the transaction.
    let tokens = transfer(vec![held], vec![TokenState::key_held(&THIEF, 500)]);
    let taken = TransactionOutput::new(10 * KAS - TOKEN_FEE, ScriptPublicKey::other());
    let (tx, entries) = token_spend(
        &kit,
        &scene.account,
        &scene.controller,
        std::slice::from_ref(&scene.coin),
        &[taken],
        std::slice::from_ref(&tokens),
    );
    tx.assert_accepted(&entries);
    assert!(entries.iter().all(|entry| entry.script_public_key != ScriptPublicKey::ordinary()));
    assert_eq!(scene.account.successor(&scene.account.account, &tx, 0).unwrap().id, id);

    // The thief's key moves them on.
    let stolen = TokenCoin::from_output(&tx, PAID as u32, TokenState::key_held(&THIEF, 500));
    let (sent, entries) = key_transfer(
        &kit,
        &stolen,
        &THIEF,
        &[TokenOutput::of(TokenState::key_held(&THIEF, 500))],
        0x75,
    );
    sent.assert_accepted(&entries);
}

// ---------------------------------------------------------------------------
// The token's own rules
// ---------------------------------------------------------------------------

#[test]
fn the_token_keeps_its_own_rules() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let id = scene.id();
    let held = scene.by_id(&kit, 0x74, 500);

    // A wallet is told why before anything is built, and the token's script refuses the same
    // transfer when it is built anyway.
    for (outputs, reason) in [
        (vec![TokenState::key_held(&BOB, 501)], "spends 500 tokens and creates 501"),
        (vec![TokenState::key_held(&BOB, 499)], "spends 500 tokens and creates 499"),
        (
            vec![TokenState { owner_scheme: 0x05, ..TokenState::key_held(&BOB, 500) }],
            "owner scheme",
        ),
        (
            vec![TokenState { borrow_scheme: 0x04, ..TokenState::key_held(&BOB, 500) }],
            "borrow scheme",
        ),
        (
            vec![TokenState { extension_commitment: [1; 32], ..TokenState::key_held(&BOB, 500) }],
            "extension commitment",
        ),
    ] {
        let tokens = transfer(vec![held.clone()], outputs);
        let error = scene.refusal(&kit, &tokens);
        assert!(error.contains(reason), "{error}");
        assert_eq!(refused_input(scene.laid_out(&kit, &tokens)), TOKEN, "{reason}");
    }
    // Four outputs are more than this token creates at once. `check` goes by the token's
    // configuration.
    let four = transfer(vec![held.clone()], vec![TokenState::key_held(&BOB, 125); 4]);
    assert!(scene.refusal(&kit, &four).contains("between 1 and 3 outputs"));
    assert!(
        scene
            .refusal(&kit, &transfer(vec![held.clone()], vec![]))
            .contains("between 1 and 3 outputs")
    );
    // Where a wallet is wrong about a token, the token's script still decides. Here a wallet
    // believes the token creates four.
    let directory = tempfile::tempdir().unwrap();
    let mut lenient = Token::rebuild(directory.path());
    lenient.max_outputs = 4;
    let lenient_kit = Kit::holding(&[open_type()], &[&lenient]).unwrap();
    Transfer::check_all(&lenient_kit, id, std::slice::from_ref(&four), true).unwrap();
    assert_eq!(refused_input(scene.laid_out(&lenient_kit, &four)), TOKEN);

    // An output without sompi. The token's script does not look at an output's value on this path,
    // so this one is the wallet's rule alone.
    let empty = Transfer {
        inputs: vec![held.clone()],
        outputs: vec![TokenOutput { state: TokenState::key_held(&BOB, 500), value: 0 }],
    };
    assert!(scene.refusal(&kit, &empty).contains("a token output carries sompi"));

    // Tokens of somebody else. The token asks for their owner's signature and finds none.
    let foreign = scene.minter.mint(&kit, 0x75, TokenState::key_held(&ALICE, 500));
    let tokens = transfer(vec![foreign], vec![TokenState::key_held(&BOB, 500)]);
    assert!(scene.refusal(&kit, &tokens).contains("not held by this account"));
    assert_eq!(refused_input(scene.laid_out(&kit, &tokens)), TOKEN);
    // Tokens the account's controller holds. The controller is not the account, and a wallet does
    // not take its tokens for the account's.
    let theirs = scene.minter.mint(
        &kit,
        0x76,
        TokenState::held_by(scene.controller.id, 500, Token::EXTENSION),
    );
    assert!(
        scene
            .refusal(&kit, &transfer(vec![theirs], vec![TokenState::key_held(&BOB, 500)]))
            .contains("not held by this account")
    );
    // An output that does not hold the stated state: 500 tokens presented as 5,000. Its script is
    // not the one that state gives.
    let mut inflated = held.clone();
    inflated.state.amount = 5_000;
    let tokens = transfer(vec![inflated], vec![TokenState::key_held(&BOB, 5_000)]);
    assert!(
        scene.refusal(&kit, &tokens).contains("not an output of a token program this kit knows")
    );
    // Nor is there a way to lay it out: no program the kit knows gives that script for that state.
    let error = Transfer::created(&kit, std::slice::from_ref(&tokens), token_layout(1))
        .unwrap_err()
        .to_string();
    assert!(error.contains("not an output of a token program this kit knows"), "{error}");
    // A coin at the account's address presented as a token output.
    let no_token = TokenCoin { coin: scene.coin.clone(), state: held.state };
    assert!(
        scene
            .refusal(&kit, &transfer(vec![no_token], vec![TokenState::key_held(&BOB, 500)]))
            .contains("carries a covenant ID")
    );
    // A wallet that was not given the token's program moves none of it.
    let plain = common::kit();
    let tokens = transfer(vec![held.clone()], vec![TokenState::key_held(&BOB, 500)]);
    let error = Transfer::check_all(&plain, id, std::slice::from_ref(&tokens), true)
        .unwrap_err()
        .to_string();
    assert!(error.contains("not an output of a token program this kit knows"), "{error}");
    // An empty transfer spends nothing.
    assert!(
        scene
            .refusal(&kit, &transfer(vec![], vec![TokenState::key_held(&BOB, 500)]))
            .contains("spends at least one token output")
    );

    // The honest transfer of the same output passes, so each refusal above was for its own reason.
    let (mut tx, entries) = scene.moving(&kit, &tokens);
    tx.assert_accepted(&entries);
    // And the same with half the sompi in the token output. The token conserves tokens. The KAS an
    // output carries is not its concern on this path, so it is the concern of whoever authenticates
    // the outputs.
    tx.outputs[PAID].value /= 2;
    tx.finalize();
    tx.assert_accepted(&entries);
}

#[test]
fn a_transfer_is_stored_and_read_back_as_it_was() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let held = scene.at_address(&kit, 0x74, 500);
    let tokens = transfer(vec![held], vec![TokenState::key_held(&BOB, 500)]);
    // A wallet that stores a spend before it signs keeps the transfers in it.
    let stored = serde_json::to_string(&tokens).unwrap();
    assert_eq!(serde_json::from_str::<Transfer>(&stored).unwrap(), tokens);
    // A field it does not know is refused, not dropped.
    let odd = stored.replacen("{\"inputs\"", "{\"note\":1,\"inputs\"", 1);
    assert_ne!(odd, stored);
    assert!(serde_json::from_str::<Transfer>(&odd).is_err());
}
