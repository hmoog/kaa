//! KCC-20 tokens held by an account that names a one-time-signature
//! controller directly.
//!
//! The token is the KCC-20 reference implementation's program: its source,
//! compiled here and taken only because the result is the published
//! program byte for byte. It knows nothing about accounts. A token held by
//! the account's covenant ID asks for an input of that lineage, which is
//! the account. That is the framework's default form. A token held at the
//! account's address asks for an input locked to that address, which is
//! one of the account's KAS assets. That form is still accepted: it is
//! what a sender pays who has only the address. Either way the token
//! verifies no signature.
//!
//! The one-time-signature controller has no rule of its own for tokens.
//! Its one signature covers every input and every output of the
//! transaction, each output with the covenant ID it carries, and the
//! transaction holds nothing else. The tests below show what that gives a
//! token holder, and try the ways around it.
//!
//! Every transaction runs in Rusty Kaspa's script engine, the token's own
//! script included. Nothing is submitted anywhere. Every key is a public
//! test value, and one-time keys sign raw, with no journal, except where a
//! test is about the journal.

mod common;

use common::*;
use kaa_account::vm::Measurement;
use kaa_controller_ots::{
    Account, Coin, OtsController, OtsKit, Output, Spend,
    kcc20::{self, TokenCoin, TokenState, Transfer},
    message::MessageError,
    wallet::Wallet,
};
use kaspa_addresses::{Prefix, Version};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, Transaction, TransactionOutput, UtxoEntry},
};
use kaspa_txscript_errors::TxScriptError;

/// Public fixture secrets. Never keys to anything.
const ALICE: [u8; 32] = [0xa1; 32];
const BOB: [u8; 32] = [0xb2; 32];
const THIEF: [u8; 32] = [0x66; 32];

/// A token input carries the token program in its witness, about 4 KB, and
/// a token output is small, so a spend that moves tokens pays more than
/// the plain fixtures do.
const TOKEN_FEE: u64 = 3 * FEE;

/// Where the asset and the first token input of a spend with one asset
/// sit: after the account and the controller it names.
const ASSET: usize = FIRST_FREE;
const TOKEN: usize = FIRST_FREE + 1;
/// The first token output of such a spend when the asset's change is its
/// only other output: the two successors and the change come first.
const PAID: usize = FIRST_FREE + 1;

/// What is left of one 10 KAS asset after the fee when `tokens` moves beside
/// it. The asset pays for every token output the transfer creates beyond
/// those it spends, and takes back what the transfer frees.
fn left_over(tokens: &Transfer) -> u64 {
    let extra = (tokens.outputs.len() as u64).saturating_sub(tokens.inputs.len() as u64) * TOKEN_SOMPI;
    let surplus = (tokens.inputs.len() as u64).saturating_sub(tokens.outputs.len() as u64) * TOKEN_SOMPI;
    10 * KAS - TOKEN_FEE - extra + surplus
}

/// An account on a ten-key chain with one 10 KAS asset, and a token it can
/// be paid in.
struct Scene {
    chain: Chain,
    account: Account,
    /// The controller the account names.
    signer: OtsController,
    asset: Coin,
    minter: Minter,
}

impl Scene {
    fn new(kit: &OtsKit<'_>) -> Self {
        Self::on(kit, Chain::new(0x10, 10))
    }

    /// As [`Scene::new`], on a chain of the caller's choosing.
    fn on(kit: &OtsKit<'_>, chain: Chain) -> Self {
        let (account, signer) = open_account(kit, 0x71, chain.head());
        let asset = deposit(kit, account.id, 0x72, 10 * KAS);
        Self { chain, account, signer, asset, minter: Minter::launch(kit, 0x73) }
    }

    /// The lineages of the account: its own and its controller's.
    fn lineages(&self) -> [Hash; 2] {
        [self.account.id, self.signer.id]
    }

    fn id(&self) -> Hash {
        self.account.id
    }

    /// `amount` tokens at the account's address: what a sender pays who
    /// knows only the address.
    fn address(&self, kit: &OtsKit<'_>, amount: u64) -> TokenState {
        TokenState::held_at(kit, self.id(), amount, EXTENSION).unwrap()
    }

    /// `amount` tokens owned by the account's covenant ID: the default
    /// form.
    fn covenant(&self, amount: u64) -> TokenState {
        TokenState::held_by(self.id(), amount, EXTENSION)
    }

    /// A spend of `assets` to `outputs`, for the chain's first key to sign.
    fn spending(&self, assets: Vec<Coin>, outputs: Vec<Output>) -> Spend {
        spend(&self.account, &self.signer, self.chain.after(0), assets, outputs)
    }

    /// Mint `amount` tokens to the account's address.
    fn at_address(&mut self, kit: &OtsKit<'_>, tag: u8, amount: u64) -> TokenCoin {
        let state = self.address(kit, amount);
        self.minter.mint(kit, tag, state)
    }

    /// Mint `amount` tokens to the account's covenant ID.
    fn by_id(&mut self, kit: &OtsKit<'_>, tag: u8, amount: u64) -> TokenCoin {
        let state = self.covenant(amount);
        self.minter.mint(kit, tag, state)
    }

    /// Spend the asset for the fee and move `tokens`.
    fn moving(&self, kit: &OtsKit<'_>, tokens: Transfer) -> Spend {
        let back = change(kit, self.id(), left_over(&tokens));
        let mut plan = self.spending(vec![self.asset.clone()], vec![back]);
        plan.transfers = vec![tokens];
        plan
    }
}

/// Whether none of `entries` belongs to the lineage of `ours`.
fn untouched(entries: &[UtxoEntry], ours: &[Hash]) -> bool {
    entries.iter().all(|entry| !entry.covenant_id.is_some_and(|id| ours.contains(&id)))
}

/// Assert that the library refuses `plan` before any key is used, for a
/// reason that mentions `reason`.
#[track_caller]
fn refused(kit: &OtsKit<'_>, plan: &Spend, reason: &str) {
    let error = plan.check(kit).expect_err("the library accepted the spend").to_string();
    assert!(error.contains(reason), "refused for another reason: {error}");
    assert!(plan.message(kit).is_err());
}

// ---------------------------------------------------------------------------
// Receiving and paying
// ---------------------------------------------------------------------------

#[test]
fn tokens_reach_an_account_without_its_keys() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let account = scene.id();
    let ours = scene.lineages();

    // A sender that was given the account ID names it as the token
    // output's owner, under the KCC-2 scheme `covenant-id/v1`. That is the
    // default form.
    let by_id = scene.covenant(300);
    assert_eq!((by_id.owner_scheme, by_id.owner), (kcc20::OWNER_COVENANT_ID, account.as_bytes()));

    // A sender that knows the address and nothing else pays to it. The
    // script hash in it is the token output's owner, under the KCC-2
    // scheme `p2sh/v1`. The account holds and moves such tokens as well.
    let address = kit.asset_address(account, Prefix::Testnet).unwrap();
    let at_address = scene.address(&kit, 300);
    assert_eq!(address.version, Version::ScriptHash);
    assert_eq!((at_address.owner_scheme, &at_address.owner[..]), (kcc20::OWNER_P2SH, address.payload.as_slice()));
    assert_eq!(&kit.asset_script(account).unwrap().script()[2..34], &at_address.owner);

    // An ordinary KCC-20 transfer by a key holder, to both. Neither the
    // account nor its controller is in the transaction, and no key of the
    // account signs anything.
    let alice = scene.minter.mint(&kit, 0x74, key_held(&ALICE, 600));
    let (sent, entries) = key_transfer(&kit, &alice, &ALICE, &[to(by_id), to(at_address)], 0x75);
    assert_accepted(&sent, &entries);
    assert!(untouched(&entries, &ours));

    // A mint straight to the account, in either form.
    for (tag, state) in [(0x76, scene.covenant(500)), (0x77, scene.address(&kit, 500))] {
        let (minted, entries) = scene.minter.mint_tx(&kit, tag, state);
        assert_accepted(&minted, &entries);
        assert!(untouched(&entries, &ours));
    }

    // What Alice sent is the account's to spend, the one output and the
    // other.
    let received = vec![token_coin(&sent, 0, by_id), token_coin(&sent, 1, at_address)];
    let plan = scene.moving(&kit, Transfer { inputs: received, outputs: vec![to(key_held(&BOB, 600))] });
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    assert_accepted(&tx, &plan.entries());
}

#[test]
fn one_signature_moves_kas_and_tokens() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let account = scene.id();
    let held = scene.at_address(&kit, 0x74, 500);

    // 4 KAS to a payee, 300 tokens to Bob, the rest of both back to the
    // address.
    let kept = scene.address(&kit, 200);
    let outputs = vec![pay(4 * KAS), change(&kit, account, 5 * KAS - TOKEN_FEE)];
    let mut plan = scene.spending(vec![scene.asset.clone()], outputs);
    plan.transfers = vec![Transfer { inputs: vec![held], outputs: vec![to(key_held(&BOB, 300)), to(kept)] }];
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    let entries = plan.entries();
    assert_accepted(&tx, &entries);

    // The account, its controller, the asset and the token. The two
    // successors, the payee, the change and the two token outputs, which
    // the token input admits to its lineage. The signature covers every
    // one of them.
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (4, 6));
    let covered = plan.effects(&kit).unwrap();
    assert_eq!((covered.inputs.len(), covered.outputs.len()), (4, 6));
    for index in [FIRST_FREE + 2, FIRST_FREE + 3] {
        assert_eq!(tx.outputs[index].covenant, Some(CovenantBinding::new(TOKEN as u16, scene.minter.token_id)));
    }
    // The token input carries its program and no signature: its witness is
    // the program plus less than a signature's worth of arguments. A test
    // can write the same bytes with no key at all.
    let program = token().artifact.sil_abi.contracts["KCC20"].compiled.bytecode.len();
    let witness = &tx.inputs[TOKEN].signature_script;
    assert!(witness.len() > program && witness.len() < program + 64 + 2 * 112, "{} bytes for a {program}-byte program", witness.len());
    assert_eq!(witness, &token_witnesses(&plan.transfers, 1)[0]);
    let by_hand = Raw::honest(&kit, &plan);
    assert_eq!(by_hand.owner_signed(&kit, scene.chain.key(0)).outputs, tx.outputs);

    // What Bob received is an ordinary token output: his key moves it on.
    let bob = token_coin(&tx, FIRST_FREE as u32 + 2, key_held(&BOB, 300));
    let (sent, entries) = key_transfer(&kit, &bob, &BOB, &[to(key_held(&ALICE, 300))], 0x75);
    assert_accepted(&sent, &entries);

    // What the account kept moves again under its next key. The account
    // came back as it was, and its controller one key on.
    let (next_account, next_signer) = plan.successors(&tx).unwrap();
    assert_eq!((next_account.id, next_account.state), (account, scene.account.state));
    assert_eq!((next_signer.id, next_signer.state.guard), (scene.signer.id, scene.chain.after(0)));
    let asset = Coin::from_output(&tx, FIRST_FREE as u32 + 1).unwrap();
    let outputs = vec![change(&kit, account, 5 * KAS - 2 * TOKEN_FEE)];
    let mut next = spend(&next_account, &next_signer, scene.chain.after(1), vec![asset], outputs);
    let kept_tokens = token_coin(&tx, FIRST_FREE as u32 + 3, kept);
    next.transfers = vec![Transfer { inputs: vec![kept_tokens], outputs: vec![to(key_held(&ALICE, 200))] }];
    let tx = next.prove(&kit, &signature(&kit, &next, scene.chain.key(1))).unwrap();
    assert_accepted(&tx, &next.entries());
}

#[test]
fn tokens_held_by_covenant_id_move_beside_the_account() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let held = scene.by_id(&kit, 0x74, 500);
    assert_eq!((held.state.owner_scheme, held.state.owner), (kcc20::OWNER_COVENANT_ID, scene.id().as_bytes()));

    // The token asks for an input of the account's lineage. The account
    // output is one, it asks for its controller, and the controller asks
    // for a signature.
    let kept = scene.covenant(200);
    let plan = scene.moving(&kit, Transfer { inputs: vec![held.clone()], outputs: vec![to(key_held(&BOB, 300)), to(kept)] });
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    assert_accepted(&tx, &plan.entries());
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (4, 5));

    // Such a token needs no asset beside it. With no KAS in the spend at
    // all, the fee comes out of the sompi the token output itself carries.
    let mut bare = scene.spending(vec![], vec![]);
    let mut all = to(key_held(&BOB, 500));
    all.value -= TOKEN_FEE;
    bare.transfers = vec![Transfer { inputs: vec![held], outputs: vec![all] }];
    let tx = bare.prove(&kit, &signature(&kit, &bare, scene.chain.key(0))).unwrap();
    assert_accepted(&tx, &bare.entries());
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (3, 3));
    assert_eq!(Measurement::take(&tx, &bare.entries()).unwrap().fee_sompi, TOKEN_FEE);
}

#[test]
fn tokens_at_the_address_need_an_asset_and_any_deposit_will_do() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let account = scene.id();
    let held = scene.at_address(&kit, 0x74, 300);
    let all_to_bob = Transfer { inputs: vec![held.clone()], outputs: vec![to(key_held(&BOB, 300))] };

    // The token asks for an input locked to the address's script. An asset
    // of the account is one, the asset asks for the account, the account
    // asks for its controller, and the controller asks for a signature.
    let plan = scene.moving(&kit, all_to_bob.clone());
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    assert_accepted(&tx, &plan.entries());

    // An account that holds tokens at its address and no KAS has nothing
    // to point at. The library says so.
    let mut bare = scene.spending(vec![], vec![]);
    bare.transfers = vec![all_to_bob.clone()];
    refused(&kit, &bare, "need one of its KAS assets");

    // A coin from elsewhere does not help. The owner signs the bare spend
    // by hand, with an ordinary coin beside it that pays the fee.
    // Whichever input the token's witness points at, none is locked to the
    // address: not the account, not its controller, not the token itself,
    // not the ordinary coin.
    let (token_at, coin_at) = (FIRST_FREE, FIRST_FREE + 1);
    for pointed in 0..4u8 {
        let mut layout = Raw::honest(&kit, &Spend { transfers: vec![], ..bare.clone() });
        layout
            .extras
            .push(Extra { coin: held.coin.clone(), unlock: token_witness(&held.state, Some(&all_to_bob.outputs), &[pointed]) });
        layout.extras.push(Extra::ordinary(ordinary_coin(0xa1, 10 * KAS)));
        layout.outputs.extend(token_outputs(&kit, &all_to_bob.outputs, token_at, scene.minter.token_id));
        layout.outputs.push(TransactionOutput::new(10 * KAS - TOKEN_FEE, ordinary_script()));
        let tx = layout.owner_signed(&kit, scene.chain.key(0));
        let entries = layout.entries();
        assert_eq!(entries.len(), 4);
        // The owner signed all of it and the ordinary coin is a key lock,
        // so the account, its controller and the coin pass. The token
        // refuses.
        for index in [AT_ACCOUNT, AT_OTS_CONTROLLER, coin_at] {
            run(&tx, &entries, index).unwrap();
        }
        assert_rejected(&tx, &entries, token_at);
    }

    // What helps is any KAS at the address, from anybody. Here a stranger
    // pays 1 KAS to it, in an ordinary payment that needs nothing from the
    // account. The owner then signs a spend that moves the tokens beside
    // that KAS and takes the fee out of it.
    let (paid, spent) = deposit_tx(&kit, account, 0x75, KAS);
    assert_accepted(&paid, &[spent]);
    let dust = Coin::from_output(&paid, 0).unwrap();
    let mut plan = scene.spending(vec![dust], vec![change(&kit, account, KAS - TOKEN_FEE)]);
    plan.transfers = vec![all_to_bob.clone()];
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    let entries = plan.entries();
    assert_accepted(&tx, &entries);
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (4, 4));
    // The fee is all that the stranger's KAS gave up.
    assert_eq!(Measurement::take(&tx, &entries).unwrap().fee_sompi, TOKEN_FEE);

    // A sender can see to it in the transfer itself: one transaction that
    // pays the tokens and a little KAS to the same address. What arrives
    // then moves with no help from anybody.
    let alice = scene.minter.mint(&kit, 0x77, key_held(&ALICE, 40));
    let at_address = scene.address(&kit, 40);
    let (sent, entries) = key_transfer_with(&kit, &alice, &ALICE, &[to(at_address)], 0x78, &[change(&kit, account, 2 * KAS)]);
    assert_accepted(&sent, &entries);
    let (tokens, kas) = (token_coin(&sent, 0, at_address), Coin::from_output(&sent, 1).unwrap());
    let mut plan = scene.spending(vec![kas], vec![change(&kit, account, 2 * KAS - TOKEN_FEE)]);
    plan.transfers = vec![Transfer { inputs: vec![tokens], outputs: vec![to(key_held(&BOB, 40))] }];
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    assert_accepted(&tx, &plan.entries());

    // Tokens held by covenant ID, the default form, need not even that:
    // the account itself is what they ask for. A spend with no asset moves
    // them, and the sompi the token output carries pays the fee.
    let by_id = scene.by_id(&kit, 0x76, 300);
    let mut all = to(key_held(&BOB, 300));
    all.value -= TOKEN_FEE;
    let mut plan = scene.spending(vec![], vec![]);
    plan.transfers = vec![Transfer { inputs: vec![by_id], outputs: vec![all] }];
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    assert_accepted(&tx, &plan.entries());
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (3, 3));
}

#[test]
fn several_token_outputs_merge_under_one_signature() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let first = scene.at_address(&kit, 0x74, 300);
    let second = scene.by_id(&kit, 0x75, 200);
    let third = scene.at_address(&kit, 0x76, 100);

    // The first input leads and the token's rules run there. The others
    // only show that their owner agrees, each in the way its scheme asks.
    let merge = Transfer { inputs: vec![first, second, third], outputs: vec![to(key_held(&BOB, 600))] };
    let plan = scene.moving(&kit, merge);
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    assert_accepted(&tx, &plan.entries());
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (6, 4));
    assert_eq!(tx.outputs[PAID].covenant, Some(CovenantBinding::new(TOKEN as u16, scene.minter.token_id)));

    // A fourth input is more than this token moves at once.
    let fourth = scene.by_id(&kit, 0x77, 50);
    let mut over = plan.clone();
    over.transfers[0].inputs.push(fourth);
    over.transfers[0].outputs[0].state.amount = 650;
    refused(&kit, &over, "at most 3 inputs");
}

#[test]
fn two_tokens_move_in_one_spend() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let account = scene.id();
    let mut other = Minter::launch(&kit, 0x83);
    assert_ne!(other.token_id, scene.minter.token_id);
    let gold = scene.at_address(&kit, 0x74, 500);
    let silver = other.mint(&kit, 0x84, scene.covenant(70));

    let transfers = vec![
        Transfer { inputs: vec![gold], outputs: vec![to(key_held(&BOB, 500))] },
        Transfer { inputs: vec![silver], outputs: vec![to(key_held(&ALICE, 70))] },
    ];
    let back = change(&kit, account, 10 * KAS - TOKEN_FEE);
    let mut plan = scene.spending(vec![scene.asset.clone()], vec![back]);
    plan.transfers = transfers;
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    assert_accepted(&tx, &plan.entries());
    // Each token's outputs are admitted by its own leader.
    assert_eq!(tx.outputs[PAID].covenant, Some(CovenantBinding::new(TOKEN as u16, scene.minter.token_id)));
    assert_eq!(tx.outputs[PAID + 1].covenant, Some(CovenantBinding::new(TOKEN as u16 + 1, other.token_id)));

    // One token cannot be split over two transfers: its rules run once.
    let half = scene.by_id(&kit, 0x75, 10);
    let mut twice = plan.clone();
    twice.transfers[1] = Transfer { inputs: vec![half], outputs: vec![to(key_held(&ALICE, 10))] };
    refused(&kit, &twice, "one transfer per token");
}

// ---------------------------------------------------------------------------
// What the signature covers
// ---------------------------------------------------------------------------

/// An honest spend that sends 300 of the account's 500 tokens to Bob and
/// keeps the rest at the address, with its transaction. The inputs are the
/// account, its controller, the asset and the token. The outputs are the
/// two successors, the asset's change and the two token outputs.
fn payment(kit: &OtsKit<'_>, scene: &mut Scene) -> (Spend, Transaction) {
    let held = scene.at_address(kit, 0x74, 500);
    let kept = scene.address(kit, 200);
    let plan = scene.moving(kit, Transfer { inputs: vec![held], outputs: vec![to(key_held(&BOB, 300)), to(kept)] });
    let tx = signed(kit, &plan, scene.chain.key(0));
    assert_accepted(&tx, &plan.entries());
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (4, 5));
    (plan, tx)
}

#[test]
fn where_the_tokens_go_is_signed() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let (plan, tx) = payment(&kit, &mut scene);
    let entries = plan.entries();
    let (recipient, kept) = (plan.transfers[0].outputs[0], plan.transfers[0].outputs[1]);

    // The same spend with another recipient for the same amount, with
    // Bob's key read under another owner scheme, with the amounts swapped,
    // or with the recipient's output opened to borrowing. The token
    // accepts each of them: the total is the same. The owner's signature
    // is for none of them.
    let alternatives = [
        (to(key_held(&THIEF, 300)), kept),
        (to(TokenState { owner_scheme: kcc20::OWNER_P2PKH_SCHNORR, ..recipient.state }), kept),
        (to(key_held(&BOB, 200)), to(TokenState { amount: 300, ..kept.state })),
        (to(TokenState { borrow_scheme: kcc20::BORROW_AMOUNT_THRESHOLD, ..recipient.state }), kept),
        (to(TokenState { borrow_scheme: kcc20::BORROW_AMOUNT_THRESHOLD, borrow_guard: [7; 32], ..recipient.state }), kept),
        (recipient, to(scene.covenant(200))),
    ];
    for (recipient, kept) in alternatives {
        let mut other = plan.clone();
        other.transfers[0].outputs = vec![recipient, kept];
        // Signed for, it is a valid spend.
        let mut forged = signed(&kit, &other, scene.chain.key(0));
        assert_accepted(&forged, &entries);
        // Under the witness the owner released for the first spend, the
        // controller refuses it, and only the controller.
        forged.inputs[AT_OTS_CONTROLLER].signature_script = tx.inputs[AT_OTS_CONTROLLER].signature_script.clone();
        forged.finalize();
        for index in [AT_ACCOUNT, ASSET, TOKEN] {
            run(&forged, &entries, index).unwrap();
        }
        assert!(matches!(run(&forged, &entries, AT_OTS_CONTROLLER), Err(TxScriptError::VerifyError)));
    }

    // The sompi a token output carries. The token does not look at an
    // output's value. The signature does: one sompi less in Bob's output,
    // left to the fee or moved to the account's own token output.
    for moved_to in [None, Some(PAID + 1)] {
        let mut skimmed = tx.clone();
        skimmed.outputs[PAID].value -= 1;
        if let Some(index) = moved_to {
            skimmed.outputs[index].value += 1;
        }
        skimmed.finalize();
        for index in [AT_ACCOUNT, ASSET, TOKEN] {
            run(&skimmed, &entries, index).unwrap();
        }
        assert!(matches!(run(&skimmed, &entries, AT_OTS_CONTROLLER), Err(TxScriptError::VerifyError)));
    }

    // The covenant an output belongs to. An output that keeps its script
    // and loses its binding is no token output at all: a coin at a script
    // hash. The token objects too, for its own reasons. The controller
    // objects because the covenant ID is part of every signed output.
    let mut unbound = tx.clone();
    unbound.outputs[PAID].covenant = None;
    unbound.finalize();
    assert!(matches!(run(&unbound, &entries, AT_OTS_CONTROLLER), Err(TxScriptError::VerifyError)));
    assert_rejected(&unbound, &entries, TOKEN);
}

#[test]
fn which_token_input_admits_the_outputs_is_the_tokens_rule() {
    // A signature covers the covenant ID of every output. It does not cover
    // which input of that covenant admits the output: the script language
    // cannot read that. For a token it makes no difference. The token's
    // rules run in the input that leads a transfer, and that input counts
    // the outputs it admits itself.
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let first = scene.at_address(&kit, 0x74, 300);
    let second = scene.at_address(&kit, 0x75, 200);
    let plan = scene.moving(&kit, Transfer { inputs: vec![first, second], outputs: vec![to(key_held(&BOB, 500))] });
    let tx = signed(&kit, &plan, scene.chain.key(0));
    let entries = plan.entries();
    assert_accepted(&tx, &entries);
    assert_eq!(tx.outputs[PAID].covenant, Some(CovenantBinding::new(TOKEN as u16, scene.minter.token_id)));

    // Somebody rewrites the binding to name the second token input.
    let mut rebound = tx.clone();
    rebound.outputs[PAID].covenant = Some(CovenantBinding::new(TOKEN as u16 + 1, scene.minter.token_id));
    rebound.finalize();
    // The controller's message is unchanged, so it passes.
    run(&rebound, &entries, AT_OTS_CONTROLLER).unwrap();
    // The leader finds no output of its own and refuses.
    assert_rejected(&rebound, &entries, TOKEN);
}

/// The account's 500 tokens as somebody else would add them to a
/// transaction: the token input, with a witness that sends all of them to
/// a key of that somebody's, and the output that takes them. `leader` is
/// the index the token input will have. Held by the account's ID, the
/// tokens need nothing more in the witness. Held at the address, the
/// witness points at the asset at input 2.
fn loot(kit: &OtsKit<'_>, scene: &mut Scene, tag: u8, leader: usize, at_address: bool) -> (Extra, Vec<TransactionOutput>) {
    let (held, owner): (TokenCoin, &[u8]) =
        if at_address { (scene.at_address(kit, tag, 500), &[ASSET as u8]) } else { (scene.by_id(kit, tag, 500), &[]) };
    let taken = [to(key_held(&THIEF, 500))];
    let token = Extra { coin: held.coin.clone(), unlock: token_witness(&held.state, Some(&taken), owner) };
    (token, token_outputs(kit, &taken, leader, scene.minter.token_id))
}

#[test]
fn no_token_rides_along_unsigned() {
    let kit = token_kit();

    // The token and its output as a transaction of their own would be
    // refused only for want of the account among the inputs, or of an
    // asset at its address. Beside a spend of the account they have both.
    // So what follows is decided by the controller.
    //
    // The owner signed a KAS payment and nothing else. Somebody adds the
    // account's token and an output to themselves.
    for at_address in [false, true] {
        let mut scene = Scene::new(&kit);
        let own = scene.spending(vec![scene.asset.clone()], vec![pay(10 * KAS - FEE)]);
        let mut layout = Raw::honest(&kit, &own);
        let signature = scene.chain.key(0).sign_v2(&layout.message());
        assert_accepted(&layout.build(&kit, &signature), &layout.entries());
        let (token, taken) = loot(&kit, &mut scene, 0x74, TOKEN, at_address);
        layout.extras.push(token);
        layout.outputs.extend(taken);
        let carried = layout.build(&kit, &signature);
        let entries = layout.entries();
        assert_eq!((entries.len(), carried.outputs.len()), (4, 4));
        // The account sees its controller, the asset sees its account and
        // the token sees what it asks for. The controller is the one that
        // refuses: its signature covers neither the token input nor the
        // token output.
        for index in [AT_ACCOUNT, ASSET, TOKEN] {
            run(&carried, &entries, index).unwrap();
        }
        assert!(matches!(run(&carried, &entries, AT_OTS_CONTROLLER), Err(TxScriptError::VerifyError)));
    }

    // An output is refused as well when an input the owner signed admits
    // it. Here the owner signed a token transfer, and somebody adds a
    // second token output under the signed leader, paid out of the fee. It
    // holds no tokens, so the token's amounts still add up. The token's
    // witness holds no secret and no signature covers it, so that somebody
    // rewrites it to name both outputs.
    let mut scene = Scene::new(&kit);
    let held = scene.by_id(&kit, 0x75, 500);
    let paid = to(key_held(&BOB, 500));
    let own = scene.moving(&kit, Transfer { inputs: vec![held.clone()], outputs: vec![paid] });
    let layout = Raw::honest(&kit, &own);
    let signature = scene.chain.key(0).sign_v2(&layout.message());
    assert_accepted(&layout.build(&kit, &signature), &layout.entries());
    let mut extra = to(key_held(&THIEF, 0));
    extra.value = TOKEN_FEE / 2;
    let mut more = layout.clone();
    more.extras[TOKEN - FIRST_FREE].unlock = token_witness(&held.state, Some(&[paid, extra]), &[]);
    more.outputs.extend(token_outputs(&kit, &[extra], TOKEN, scene.minter.token_id));
    let tx = more.build(&kit, &signature);
    let entries = more.entries();
    assert_eq!((entries.len(), tx.outputs.len()), (4, 5));
    // The token is content with that. The controller is not: it signed
    // four outputs.
    for index in [AT_ACCOUNT, ASSET, TOKEN] {
        run(&tx, &entries, index).unwrap();
    }
    assert!(matches!(run(&tx, &entries, AT_OTS_CONTROLLER), Err(TxScriptError::VerifyError)));
}

// ---------------------------------------------------------------------------
// Who signs for the account
// ---------------------------------------------------------------------------

#[test]
fn tokens_follow_the_account_wherever_the_key_moves_it() {
    let kit = token_kit();
    // An account on a chain of one key.
    let mut scene = Scene::on(&kit, Chain::new(0x10, 1));
    let account = scene.id();
    let by_id = scene.by_id(&kit, 0x74, 500);
    let at_address = scene.at_address(&kit, 0x75, 200);

    // The chain's last key installs the head of a fresh chain, in an
    // ordinary spend. No token is in that transaction and none changes:
    // each names the account, by its ID or by its address, and neither of
    // those depends on the keys that sign for it.
    let fresh = Chain::new(0x40, 3);
    let back = change(&kit, account, 10 * KAS - FEE);
    let rekey = spend(&scene.account, &scene.signer, fresh.head(), vec![scene.asset.clone()], vec![back]);
    let tx = rekey.prove(&kit, &signature(&kit, &rekey, scene.chain.key(0))).unwrap();
    let (same_account, signer) = rekey.successors(&tx).unwrap();
    assert_eq!((same_account.id, same_account.state), (account, scene.account.state));
    assert_eq!(signer.state.guard, fresh.head());
    let asset = Coin::from_output(&tx, FIRST_FREE as u32).unwrap();

    // The fresh chain's first key moves both.
    let merge = Transfer { inputs: vec![at_address, by_id], outputs: vec![to(key_held(&BOB, 700))] };
    let back = change(&kit, account, asset.utxo.amount - TOKEN_FEE + TOKEN_SOMPI);
    let mut transfer = spend(&same_account, &signer, fresh.after(0), vec![asset.clone()], vec![back]);
    transfer.transfers = vec![merge];
    let tx = transfer.prove(&kit, &signature(&kit, &transfer, fresh.key(0))).unwrap();
    assert_accepted(&tx, &transfer.entries());
    assert_eq!(tx.inputs.len(), 5);

    // A controller the account does not name does not move its tokens.
    // The library refuses to sign for it.
    let other_chain = Chain::new(0x60, 3);
    let other = open_ots_controller(&kit, 0x78, other_chain.head());
    let foreign = Spend { signer: other.clone(), previous: other_chain.after(0), ..transfer.clone() };
    assert!(foreign.check(&kit).is_err());
    assert!(foreign.message(&kit).is_err());
    // Signed all the same, by hand, with a key of that controller's chain,
    // the same transfer has everything but the account's consent: that
    // controller, the asset and both tokens are content, and the account
    // does not follow that controller.
    let layout = Raw::honest(&kit, &foreign);
    let tx = layout.owner_signed(&kit, other_chain.key(0));
    let entries = layout.entries();
    assert_eq!(entries.len(), 5);
    for index in [AT_OTS_CONTROLLER, ASSET, TOKEN, TOKEN + 1] {
        run(&tx, &entries, index).unwrap();
    }
    assert_rejected(&tx, &entries, AT_ACCOUNT);

    // The key that does sign for the account can hand it to that
    // controller. An account that names a one-time-signature controller
    // directly belongs to its key chain altogether: the signature covers
    // the account's successor, and nothing else has a say. So a spend can
    // take the account, and the tokens that name it, to another
    // controller. An account behind a recoverable controller
    // (`kaa-controller-recoverable`) is different: there no spend moves
    // it. Here the transfer above also hands the account to the other
    // controller, and keeps 200 of the tokens for the account.
    let kept = scene.covenant(200);
    let mut handed = Spend { next_controller: Some(other.id), ..transfer.clone() };
    handed.transfers[0].outputs = vec![to(key_held(&BOB, 500)), to(kept)];
    handed.outputs = vec![change(&kit, account, asset.utxo.amount - TOKEN_FEE)];
    let tx = handed.prove(&kit, &signature(&kit, &handed, fresh.key(0))).unwrap();
    assert_accepted(&tx, &handed.entries());
    let (moved, left_behind) = handed.successors(&tx).unwrap();
    assert_eq!((moved.id, moved.state.controller), (account, other.id.as_bytes()));

    // The tokens it kept name the account ID, and the ID is what it was.
    // Who signs for them has changed. The chain that signed the move has
    // keys left and no account any more: the library refuses to sign with
    // it, and the account refuses the transaction that is built anyway.
    let kept = token_coin(&tx, PAID as u32 + 1, kept);
    let mut all = to(key_held(&BOB, 200));
    all.value -= TOKEN_FEE;
    let mut late = spend(&moved, &left_behind, fresh.after(1), vec![], vec![]);
    late.transfers = vec![Transfer { inputs: vec![kept], outputs: vec![all] }];
    assert_eq!(late.check(&kit).unwrap_err().to_string(), "the account does not name this controller");
    assert!(late.message(&kit).is_err());
    let layout = Raw::honest(&kit, &late);
    let tx = layout.owner_signed(&kit, fresh.key(1));
    let entries = layout.entries();
    // The account, the controller it no longer names, and the token.
    assert_eq!(entries.len(), 3);
    for index in [AT_OTS_CONTROLLER, FIRST_FREE] {
        run(&tx, &entries, index).unwrap();
    }
    assert_rejected(&tx, &entries, AT_ACCOUNT);

    // The controller the account names now signs for them.
    let plan = Spend { signer: other, previous: other_chain.after(0), ..late };
    let tx = plan.prove(&kit, &signature(&kit, &plan, other_chain.key(0))).unwrap();
    assert_accepted(&tx, &plan.entries());
}

// ---------------------------------------------------------------------------
// The token's own rules
// ---------------------------------------------------------------------------

#[test]
fn the_token_keeps_its_own_rules() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let held = scene.at_address(&kit, 0x74, 500);

    // The library says why before anything is signed.
    for (outputs, reason) in [
        (vec![to(key_held(&BOB, 501))], "spends 500 tokens and creates 501"),
        (vec![to(TokenState { owner_scheme: 0x05, ..key_held(&BOB, 500) })], "owner scheme"),
        (vec![to(TokenState { borrow_scheme: 0x04, ..key_held(&BOB, 500) })], "borrow scheme"),
        (vec![to(TokenState { extension_commitment: [1; 32], ..key_held(&BOB, 500) })], "extension commitment"),
        (
            vec![to(key_held(&BOB, 200)), to(key_held(&BOB, 100)), to(key_held(&BOB, 100)), to(key_held(&BOB, 100))],
            "between 1 and 3 outputs",
        ),
    ] {
        let plan = scene.moving(&kit, Transfer { inputs: vec![held.clone()], outputs });
        refused(&kit, &plan, reason);
    }
    // Tokens of somebody else, and an output that is no token at all.
    let foreign = scene.minter.mint(&kit, 0x75, key_held(&ALICE, 500));
    let plan = scene.moving(&kit, Transfer { inputs: vec![foreign], outputs: vec![to(key_held(&BOB, 500))] });
    refused(&kit, &plan, "not held by this account");
    let mut fake = held.clone();
    fake.state.amount = 5_000;
    let plan = scene.moving(&kit, Transfer { inputs: vec![fake], outputs: vec![to(key_held(&BOB, 5_000))] });
    refused(&kit, &plan, "not an output of a token program");
    // Tokens that name the account's controller. It is not the account,
    // and the library does not take such tokens for the account's.
    let theirs = scene.minter.mint(&kit, 0x79, TokenState::held_by(scene.signer.id, 500, EXTENSION));
    let plan = scene.moving(&kit, Transfer { inputs: vec![theirs], outputs: vec![to(key_held(&BOB, 500))] });
    refused(&kit, &plan, "not held by this account");

    // Where the library is wrong about a token, the token's script still
    // decides, and a key that signs once is not spent on the attempt. Here
    // a wallet believes the token moves four outputs at once.
    let mut lenient = rebuild_token(tempfile::tempdir().unwrap().path());
    lenient.max_outputs = 4;
    let lenient_kit = scripts().kit_holding(framework(), &[], &[&lenient]).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut wallet = Wallet::create(&directory.path().join("account.wallet"), 3).unwrap();
    let (account, signer) = open_account(&lenient_kit, 0x81, wallet.head());
    let asset = deposit(&lenient_kit, account.id, 0x82, 10 * KAS);
    let held = scene.minter.mint(&lenient_kit, 0x84, TokenState::held_at(&lenient_kit, account.id, 400, EXTENSION).unwrap());
    let previous = wallet.previous(signer.state.guard, None).unwrap();
    let back = change(&lenient_kit, account.id, 7 * KAS - TOKEN_FEE);
    let mut plan = spend(&account, &signer, previous, vec![asset], vec![back]);
    plan.transfers = vec![Transfer { inputs: vec![held], outputs: vec![to(key_held(&BOB, 100)); 4] }];
    plan.check(&lenient_kit).unwrap();
    // The token is input 3, after the asset.
    let error = wallet.authorize(&lenient_kit, &plan).err().unwrap().to_string();
    assert!(error.contains(&format!("input {TOKEN} script failed")), "{error}");
    assert!(!wallet.status(Some(signer.state.guard)).unwrap().bound);
}

// ---------------------------------------------------------------------------
// Borrowed receive
// ---------------------------------------------------------------------------

/// `state`, open to anyone who adds at least one token to it.
fn borrowable(state: TokenState) -> TokenState {
    TokenState { borrow_scheme: kcc20::BORROW_AMOUNT_THRESHOLD, ..state }
}

/// Alice adds `added` of her tokens to the output `open` without asking its
/// owner. The output leads the transfer on the borrowed path, and Alice
/// signs for her own. Returns the transaction, what it spent, and the
/// output that replaces `open`.
fn top_up(
    kit: &OtsKit<'_>,
    token_id: Hash,
    open: &TokenCoin,
    alice: &TokenCoin,
    added: u64,
    tag: u8,
) -> (Transaction, Vec<UtxoEntry>, TokenCoin) {
    use argent_runtime::{EntryCall, TxContext, args};
    let after = [
        TokenState { amount: open.state.amount + added, ..open.state },
        TokenState { amount: alice.state.amount - added, ..alice.state },
    ];
    let next: Vec<_> = after.iter().map(|state| state.artifact().unwrap()).collect();
    let lead = EntryCall::new("transfer").args(args![next.clone(), vec![kcc20::PATH_BORROW]]);
    let follow = EntryCall::new("transfer_delegator").args_with(|tx, index| args![transaction_signature(tx, index, &ALICE)]);
    let funding = ordinary_coin(tag, KAS + FEE);
    let binding = CovenantBinding::new(0, token_id);
    let context = TxContext::new()
        .actor_input(token().actor(), open.state.artifact().unwrap(), lead, open.coin.outpoint, open.coin.utxo.clone(), 0)
        .actor_input(token().actor(), alice.state.artifact().unwrap(), follow, alice.coin.outpoint, alice.coin.utxo.clone(), 0)
        .input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0)
        .actor_output(token().actor(), next[0].clone(), binding, TOKEN_SOMPI)
        .actor_output(token().actor(), next[1].clone(), binding, TOKEN_SOMPI);
    let tx = kit.build(&context).unwrap();
    let entries = vec![open.coin.utxo.clone(), alice.coin.utxo.clone(), funding.utxo];
    let topped = token_coin(&tx, 0, after[0]);
    (tx, entries, topped)
}

#[test]
fn a_top_up_voids_a_signature_over_an_open_token_output() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let ours = scene.lineages();

    for (tag, state) in [(0x74, borrowable(scene.covenant(200))), (0x84, borrowable(scene.address(&kit, 200)))] {
        let open = scene.minter.mint(&kit, tag, state);
        let alice = scene.minter.mint(&kit, tag + 1, key_held(&ALICE, 100));

        // The library refuses to spend a one-time key on such an output.
        let plan = scene.moving(&kit, Transfer { inputs: vec![open.clone()], outputs: vec![to(key_held(&BOB, 200))] });
        refused(&kit, &plan, "open to borrowed receive");

        // No script does. Signed by hand, the transfer is a valid
        // transaction: this is a rule for the signer, not for the chain.
        let layout = Raw::honest(&kit, &plan);
        let signature = scene.chain.key(0).sign_v2(&layout.message());
        let signed = layout.build(&kit, &signature);
        assert_accepted(&signed, &layout.entries());

        // Before it confirms, Alice adds 11 tokens to the open output.
        // Neither the account nor its controller is in her transaction.
        let (topped_up, entries, topped) = top_up(&kit, scene.minter.token_id, &open, &alice, 11, tag + 2);
        assert_accepted(&topped_up, &entries);
        assert!(untouched(&entries, &ours));
        // Both transactions spend the same output, so only one confirms.
        // If it is Alice's, the owner's is dead.
        assert_eq!(topped_up.inputs[0].previous_outpoint, signed.inputs[TOKEN].previous_outpoint);
        assert_ne!(topped.coin.outpoint, open.coin.outpoint);
        assert_eq!((topped.state.amount, topped.state.owner), (211, open.state.owner));

        // The account still holds the tokens, in the output that replaced
        // the open one. The signature the owner released does not move it:
        // a signature names the outputs it spends. Not with the outputs it
        // signed, where the token objects to the missing 11, and not with
        // all 211 paid to Bob, where the token is content.
        for outputs in [plan.transfers[0].outputs.clone(), vec![to(key_held(&BOB, 211))]] {
            let exact = outputs[0].state.amount == 211;
            let again = scene.moving(&kit, Transfer { inputs: vec![topped.clone()], outputs });
            let layout = Raw::honest(&kit, &again);
            let tx = layout.build(&kit, &signature);
            let entries = layout.entries();
            for index in [AT_ACCOUNT, ASSET] {
                run(&tx, &entries, index).unwrap();
            }
            assert_eq!(run(&tx, &entries, TOKEN).is_ok(), exact);
            assert!(matches!(run(&tx, &entries, AT_OTS_CONTROLLER), Err(TxScriptError::VerifyError)));
            // Only a second signature by the same key would do, and a
            // one-time key gives one.
            if exact {
                assert_accepted(&layout.owner_signed(&kit, scene.chain.key(0)), &entries);
            }
        }
    }

    // Nor does such an account leave its own tokens open.
    let closed = scene.at_address(&kit, 0x94, 300);
    for kept in [borrowable(scene.address(&kit, 300)), borrowable(scene.covenant(300))] {
        let plan = scene.moving(&kit, Transfer { inputs: vec![closed.clone()], outputs: vec![to(kept)] });
        refused(&kit, &plan, "open to borrowed receive");
    }
    // Paying somebody else into an open output is their business.
    let plan = scene.moving(&kit, Transfer { inputs: vec![closed], outputs: vec![to(borrowable(key_held(&BOB, 300)))] });
    plan.check(&kit).unwrap();
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    assert_accepted(&tx, &plan.entries());
}

// ---------------------------------------------------------------------------
// The journal
// ---------------------------------------------------------------------------

#[test]
fn the_journal_signs_a_spend_with_tokens_once() {
    let kit = token_kit();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("account.wallet");
    let mut wallet = Wallet::create(&path, 4).unwrap();
    let (account, signer) = open_account(&kit, 0x71, wallet.head());
    let asset = deposit(&kit, account.id, 0x72, 10 * KAS);
    let mut minter = Minter::launch(&kit, 0x73);
    let at_address = TokenState::held_at(&kit, account.id, 500, EXTENSION).unwrap();
    let held = minter.mint(&kit, 0x74, at_address);

    let guard = signer.state.guard;
    let previous = wallet.previous(guard, None).unwrap();
    let kept = TokenState { amount: 200, ..at_address };
    let outputs = vec![pay(4 * KAS), change(&kit, account.id, 5 * KAS - TOKEN_FEE)];
    let mut plan = spend(&account, &signer, previous, vec![asset], outputs);
    plan.transfers = vec![Transfer { inputs: vec![held], outputs: vec![to(key_held(&BOB, 300)), to(kept)] }];

    // One key, one message: KAS and tokens together.
    let authorized = wallet.authorize(&kit, &plan).unwrap();
    assert_accepted(&authorized.transaction, &plan.entries());
    assert_eq!((authorized.transaction.inputs.len(), authorized.transaction.outputs.len()), (4, 6));
    assert!(wallet.status(Some(guard)).unwrap().bound);

    // Asked again, also after the file was closed and opened, the journal
    // returns the same signature and the same transaction.
    let again = wallet.authorize(&kit, &plan).unwrap();
    assert!(again.signature == authorized.signature);
    assert_eq!(again.transaction, authorized.transaction);
    drop(wallet);
    let mut wallet = Wallet::open(&path).unwrap();
    assert!(wallet.authorize(&kit, &plan).unwrap().signature == authorized.signature);

    // The stored plan is the spend, transfers included.
    let stored: Spend = serde_json::from_slice(&wallet.pending(guard).unwrap().unwrap()).unwrap();
    assert_eq!(stored, plan);
    assert_eq!(stored.transfers[0].outputs[0].state, key_held(&BOB, 300));

    // The same key signs no other destination for the tokens, whatever
    // happens to the KAS.
    let mut other = plan.clone();
    other.transfers[0].outputs[0].state = key_held(&THIEF, 300);
    other.check(&kit).unwrap();
    let error = wallet.authorize(&kit, &other).err().unwrap().to_string();
    assert!(error.contains("slot already bound to a different"), "{error}");
}

// ---------------------------------------------------------------------------
// The bounds
// ---------------------------------------------------------------------------

/// A spend of `assets` deposits of 5 KAS and three token outputs of the
/// account, to `payees` ordinary outputs and `created` token outputs.
fn sized(kit: &OtsKit<'_>, scene: &mut Scene, assets: usize, payees: usize, created: usize) -> Spend {
    let coins: Vec<Coin> = (0..assets).map(|index| deposit(kit, scene.id(), 0xb0 + index as u8, 5 * KAS)).collect();
    let tokens = vec![scene.at_address(kit, 0x74, 300), scene.by_id(kit, 0x75, 200), scene.at_address(kit, 0x76, 100)];
    // Three token outputs come in. What the transfer frees goes to the payees.
    let total = 5 * KAS * assets as u64 + (3 - created as u64) * TOKEN_SOMPI - KAS;
    let each = total / payees as u64;
    let mut outputs = vec![pay(each); payees];
    outputs[0].value += total - each * payees as u64;
    let paid = (0..created).map(|index| to(key_held(&BOB, if index == 0 { 600 - 100 * (created as u64 - 1) } else { 100 }))).collect();
    let mut plan = scene.spending(coins, outputs);
    plan.transfers = vec![Transfer { inputs: tokens, outputs: paid }];
    plan
}

#[test]
fn tokens_count_against_the_bounds() {
    let kit = token_kit();
    let bounds = kit.bounds();
    assert_eq!((bounds.inputs, bounds.outputs), (16, 8));

    // The largest spend that carries this token's largest transfer: the
    // account, its controller, 11 assets and 3 token inputs. The two
    // successors, 3 payees and 3 token outputs.
    let mut scene = Scene::new(&kit);
    let largest = sized(&kit, &mut scene, 11, 3, 3);
    let tx = largest.prove(&kit, &signature(&kit, &largest, scene.chain.key(0))).unwrap();
    let measured = Measurement::take(&tx, &largest.entries()).unwrap();
    assert_eq!((measured.inputs, measured.outputs), (16, 8));
    let leader = FIRST_FREE + largest.assets.len();
    println!(
        "11 assets and 3 token inputs to 3 payees and 3 token outputs: {} tx bytes, controller {} script units, token leader {}, the inputs that follow it {} and {}, relay floor {} sompi",
        measured.estimated_tx_bytes,
        measured.script_units[AT_OTS_CONTROLLER],
        measured.script_units[leader],
        measured.script_units[leader + 1],
        measured.script_units[leader + 2],
        measured.relay_fee_floor_sompi
    );

    // One asset more makes 17 inputs. The library refuses before a key is
    // used, and the controller's script refuses what the owner signs by
    // hand: it counts the inputs of the transaction.
    let mut scene = Scene::new(&kit);
    let over = sized(&kit, &mut scene, 12, 3, 3);
    over.check(&kit).unwrap();
    assert_eq!(over.effects(&kit).unwrap().commitment(bounds), Err(MessageError::TooManyInputs(17, 16)));
    assert!(over.message(&kit).is_err());
    let layout = Raw::honest(&kit, &over);
    assert_eq!(layout.entries().len(), 17);
    let tx = layout.owner_signed(&kit, scene.chain.key(0));
    assert_rejected(&tx, &layout.entries(), AT_OTS_CONTROLLER);
    // Nor does a signature over the first 16 let the last token ride. The
    // transaction is over the bound all the same, and the signature does
    // not cover the input.
    let mut short = layout.clone();
    let last = short.extras.pop().unwrap();
    let partial = scene.chain.key(0).sign_v2(&short.message());
    short.extras.push(last);
    assert_rejected(&short.build(&kit, &partial), &short.entries(), AT_OTS_CONTROLLER);

    // One payee more makes 9 outputs.
    let mut scene = Scene::new(&kit);
    let over = sized(&kit, &mut scene, 11, 4, 3);
    over.check(&kit).unwrap();
    assert_eq!(over.effects(&kit).unwrap().commitment(bounds), Err(MessageError::TooManyOutputs(9, 8)));
    assert!(over.message(&kit).is_err());
    let layout = Raw::honest(&kit, &over);
    assert_eq!(layout.outputs.len(), 9);
    let tx = layout.owner_signed(&kit, scene.chain.key(0));
    assert_rejected(&tx, &layout.entries(), AT_OTS_CONTROLLER);
    // The last output is a token output. A signature over the first eight
    // does not let it follow, for the same two reasons.
    let mut short = layout.clone();
    let last = short.outputs.pop().unwrap();
    let partial = scene.chain.key(0).sign_v2(&short.message());
    short.outputs.push(last);
    assert_rejected(&short.build(&kit, &partial), &short.entries(), AT_OTS_CONTROLLER);
}
