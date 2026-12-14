//! KCC-20 tokens held by an account that names a one-time-signature sigscheme directly.
//!
//! The token is the KCC-20 reference implementation's program: its source, compiled here and taken
//! only because the result is the published program byte for byte. It knows nothing about accounts.
//! A token held by the account's covenant ID asks for an input of that lineage, which is the
//! account. That is the framework's default form. A token held at the account's address asks for an
//! input locked to that address, which is a coin at the account's address. That form is still
//! accepted: it is what a sender pays who has only the address. Either way the token verifies no
//! signature.
//!
//! The one-time-signature sigscheme has no rule of its own for tokens. Its one signature covers
//! every input and every output of the transaction, each output with the covenant ID it carries,
//! and the transaction holds nothing else. The tests below show what that gives a token holder, and
//! try the ways around it.
//!
//! Every transaction runs in Rusty Kaspa's script engine, the token's own script included. Nothing
//! is submitted anywhere. Every key is a public test value, and one-time keys sign raw, with no
//! journal, except where a test is about the journal.

mod common;

use argent_runtime::InputSigScript;
use common::*;
use kaa_devkit_argent::{
    Kit,
    kcc20::{Token, TokenCoin, TokenOutput, TokenState, Transfer},
};
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh};
use kaa_examples_sigscheme_ots::{Ots, OtsState, Spend, wallet::Wallet};
use kaa_testing::Measurement;
use kaspa_addresses::{Prefix, Version};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry},
};
use kaspa_txscript_errors::TxScriptError;

/// Public fixture secrets. Never keys to anything.
const ALICE: [u8; 32] = [0xa1; 32];
const BOB: [u8; 32] = [0xb2; 32];
const THIEF: [u8; 32] = [0x66; 32];

/// A token input carries the token program in its witness, about 4 KB, and a token output is small,
/// so a spend that moves tokens pays more than the plain fixtures do.
const TOKEN_FEE: u64 = 3 * FEE;

/// Where the coin and the first token input of a spend with one coin sit: after the account and the
/// controller it names.
const ADDRESS: usize = FIRST_FREE;
const TOKEN: usize = FIRST_FREE + 1;
/// The first token output of such a spend when the coin's change is its only other output: the two
/// successors and the change come first.
const PAID: usize = FIRST_FREE + 1;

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

/// An account on a ten-key chain with one 10 KAS coin, and a token it can be paid in.
struct Scene {
    chain: Chain,
    account: AccountCoin,
    /// The controller the account names.
    signer: Ots,
    coin: Coin,
    minter: Minter,
}

impl Scene {
    fn new(kit: &Kit<'_>) -> Self {
        Self::on(kit, Chain::new(0x10, 10))
    }

    /// As [`Scene::new`], on a chain of the caller's choosing.
    fn on(kit: &Kit<'_>, chain: Chain) -> Self {
        let (account, signer) = open_account(kit, 0x71, chain.head());
        let coin = kit.deposit(account.id, 0x72, 10 * KAS);
        Self { chain, account, signer, coin, minter: Minter::launch(kit, 0x73) }
    }

    /// The lineages of the account: its own and its controller's.
    fn lineages(&self) -> [Hash; 2] {
        [self.account.id, self.signer.id]
    }

    fn id(&self) -> Hash {
        self.account.id
    }

    /// `amount` tokens at the account's address: what a sender pays who knows only the address.
    fn address(&self, kit: &Kit<'_>, amount: u64) -> TokenState {
        TokenState::held_at(kit, self.id(), amount, Token::EXTENSION).unwrap()
    }

    /// `amount` tokens owned by the account's covenant ID: the default form.
    fn covenant(&self, amount: u64) -> TokenState {
        TokenState::held_by(self.id(), amount, Token::EXTENSION)
    }

    /// A spend of `coins` to `outputs`, for the chain's first key to sign.
    fn spending(&self, coins: Vec<Coin>, outputs: Vec<TransactionOutput>) -> Spend {
        spend(&self.account, &self.signer, self.chain.after(0), coins, outputs)
    }

    /// Mint `amount` tokens to the account's address.
    fn at_address(&mut self, kit: &Kit<'_>, tag: u8, amount: u64) -> TokenCoin {
        let state = self.address(kit, amount);
        self.minter.mint(kit, tag, state)
    }

    /// Mint `amount` tokens to the account's covenant ID.
    fn by_id(&mut self, kit: &Kit<'_>, tag: u8, amount: u64) -> TokenCoin {
        let state = self.covenant(amount);
        self.minter.mint(kit, tag, state)
    }

    /// Spend the coin for the fee and move `tokens`.
    fn moving(&self, kit: &Kit<'_>, tokens: Transfer) -> Spend {
        let back = change(kit, self.id(), left_over(&tokens));
        let mut plan = self.spending(vec![self.coin.clone()], vec![back]);
        plan.transfers = vec![tokens];
        plan
    }
}

/// Whether none of `entries` belongs to the lineage of `ours`.
fn untouched(entries: &[UtxoEntry], ours: &[Hash]) -> bool {
    entries.iter().all(|entry| !entry.covenant_id.is_some_and(|id| ours.contains(&id)))
}

/// Assert that the library refuses `plan` before any key is used, for a reason that mentions
/// `reason`.
#[track_caller]
fn refused(kit: &Kit<'_>, plan: &Spend, reason: &str) {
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

    // A sender that was given the account ID names it as the token output's owner, under the KCC-2
    // scheme `covenant-id/v1`. That is the default form.
    let by_id = scene.covenant(300);
    assert_eq!(
        (by_id.owner_scheme, by_id.owner),
        (TokenState::OWNER_COVENANT_ID, account.as_bytes())
    );

    // A sender that knows the address and nothing else pays to it. The script hash in it is the
    // token output's owner, under the KCC-2 scheme `p2sh/v1`. The account holds and moves such
    // tokens as well.
    let address = kit.framework.address(account).unwrap().p2sh(Prefix::Testnet);
    let at_address = scene.address(&kit, 300);
    assert_eq!(address.version, Version::ScriptHash);
    assert_eq!(
        (at_address.owner_scheme, &at_address.owner[..]),
        (TokenState::OWNER_P2SH, address.payload.as_slice())
    );
    assert_eq!(
        &kit.framework.address(account).unwrap().script_public_key().script()[2..34],
        &at_address.owner
    );

    // An ordinary KCC-20 transfer by a key holder, to both. Neither the account nor its controller
    // is in the transaction, and no key of the account signs anything.
    let alice = scene.minter.mint(&kit, 0x74, TokenState::key_held(&ALICE, 600));
    let (sent, entries) = key_transfer(
        &kit,
        &alice,
        &ALICE,
        &[TokenOutput::of(by_id), TokenOutput::of(at_address)],
        0x75,
    );
    sent.assert_accepted(&entries);
    assert!(untouched(&entries, &ours));

    // A mint straight to the account, in either form.
    for (tag, state) in [(0x76, scene.covenant(500)), (0x77, scene.address(&kit, 500))] {
        let (minted, entries) = scene.minter.mint_tx(&kit, tag, state);
        minted.assert_accepted(&entries);
        assert!(untouched(&entries, &ours));
    }

    // What Alice sent is the account's to spend, the one output and the other.
    let received =
        vec![TokenCoin::from_output(&sent, 0, by_id), TokenCoin::from_output(&sent, 1, at_address)];
    let plan = scene.moving(
        &kit,
        Transfer {
            inputs: received,
            outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 600))],
        },
    );
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    tx.assert_accepted(&plan.entries());
}

#[test]
fn one_signature_moves_kas_and_tokens() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let account = scene.id();
    let held = scene.at_address(&kit, 0x74, 500);

    // 4 KAS to a payee, 300 tokens to Bob, the rest of both back to the address.
    let kept = scene.address(&kit, 200);
    let outputs = vec![pay(4 * KAS), change(&kit, account, 5 * KAS - TOKEN_FEE)];
    let mut plan = scene.spending(vec![scene.coin.clone()], outputs);
    plan.transfers = vec![Transfer {
        inputs: vec![held],
        outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 300)), TokenOutput::of(kept)],
    }];
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    let entries = plan.entries();
    tx.assert_accepted(&entries);

    // The account, its controller, the coin and the token. The two successors, the payee, the
    // change and the two token outputs, which the token input admits to its lineage. The signature
    // covers every one of them through the engine's signing hash of the transaction.
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (4, 6));
    let covered = plan.unsigned(&kit).unwrap();
    assert_eq!((covered.inputs.len(), covered.outputs.len()), (4, 6));
    for index in [FIRST_FREE + 2, FIRST_FREE + 3] {
        assert_eq!(
            tx.outputs[index].covenant,
            Some(CovenantBinding::new(TOKEN as u16, scene.minter.token_id))
        );
    }
    // The token input carries its program and no signature: its witness is the program plus less
    // than a signature's worth of arguments. A test can write the same bytes with no key at all.
    let program = Token::reference().artifact.sil_abi.contracts["KCC20"].compiled.bytecode.len();
    let witness = &tx.inputs[TOKEN].signature_script;
    assert!(
        witness.len() > program && witness.len() < program + 64 + 2 * 112,
        "{} bytes for a {program}-byte program",
        witness.len()
    );
    assert_eq!(witness, &token_witnesses(&plan.transfers, 1)[0]);
    let by_hand = Raw::honest(&kit, &plan);
    assert_eq!(by_hand.owner_signed(&kit, scene.chain.key(0)).outputs, tx.outputs);

    // What Bob received is an ordinary token output: his key moves it on.
    let bob = TokenCoin::from_output(&tx, FIRST_FREE as u32 + 2, TokenState::key_held(&BOB, 300));
    let (sent, entries) =
        key_transfer(&kit, &bob, &BOB, &[TokenOutput::of(TokenState::key_held(&ALICE, 300))], 0x75);
    sent.assert_accepted(&entries);

    // What the account kept moves again under its next key. The account came back as it was, and
    // its controller one key on.
    let (next_account, next_signer) = plan.successors(&tx).unwrap();
    assert_eq!((next_account.id, next_account.account), (account, scene.account.account));
    assert_eq!((next_signer.id, next_signer.state.guard), (scene.signer.id, scene.chain.after(0)));
    let coin = Coin::from_output(&tx, FIRST_FREE as u32 + 1).unwrap();
    let outputs = vec![change(&kit, account, 5 * KAS - 2 * TOKEN_FEE)];
    let mut next = spend(&next_account, &next_signer, scene.chain.after(1), vec![coin], outputs);
    let kept_tokens = TokenCoin::from_output(&tx, FIRST_FREE as u32 + 3, kept);
    next.transfers = vec![Transfer {
        inputs: vec![kept_tokens],
        outputs: vec![TokenOutput::of(TokenState::key_held(&ALICE, 200))],
    }];
    let tx = next.prove(&kit, &signature(&kit, &next, scene.chain.key(1))).unwrap();
    tx.assert_accepted(&next.entries());
}

#[test]
fn tokens_held_by_covenant_id_move_beside_the_account() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let held = scene.by_id(&kit, 0x74, 500);
    assert_eq!(
        (held.state.owner_scheme, held.state.owner),
        (TokenState::OWNER_COVENANT_ID, scene.id().as_bytes())
    );

    // The token asks for an input of the account's lineage. The account output is one, it asks for
    // its controller, and the controller asks for a signature.
    let kept = scene.covenant(200);
    let plan = scene.moving(
        &kit,
        Transfer {
            inputs: vec![held.clone()],
            outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 300)), TokenOutput::of(kept)],
        },
    );
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    tx.assert_accepted(&plan.entries());
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (4, 5));

    // Such a token needs no coin beside it. With no KAS in the spend at all, the fee comes out of
    // the sompi the token output itself carries.
    let mut bare = scene.spending(vec![], vec![]);
    let mut all = TokenOutput::of(TokenState::key_held(&BOB, 500));
    all.value -= TOKEN_FEE;
    bare.transfers = vec![Transfer { inputs: vec![held], outputs: vec![all] }];
    let tx = bare.prove(&kit, &signature(&kit, &bare, scene.chain.key(0))).unwrap();
    tx.assert_accepted(&bare.entries());
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (3, 3));
    assert_eq!(Measurement::take(&tx, &bare.entries()).unwrap().fee_sompi, TOKEN_FEE);
}

#[test]
fn tokens_at_the_address_need_a_coin_there_and_any_deposit_will_do() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let account = scene.id();
    let held = scene.at_address(&kit, 0x74, 300);
    let all_to_bob = Transfer {
        inputs: vec![held.clone()],
        outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 300))],
    };

    // The token asks for an input locked to the address's script. A coin of the account is one, the
    // coin asks for the account, the account asks for its controller, and the controller asks for a
    // signature.
    let plan = scene.moving(&kit, all_to_bob.clone());
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    tx.assert_accepted(&plan.entries());

    // An account that holds tokens at its address and no KAS has nothing to point at. The library
    // says so.
    let mut bare = scene.spending(vec![], vec![]);
    bare.transfers = vec![all_to_bob.clone()];
    refused(&kit, &bare, "need one of its KAS coins");

    // A coin from elsewhere does not help. The owner signs the bare spend by hand, with an ordinary
    // coin beside it that pays the fee. Whichever input the token's witness points at, none is
    // locked to the address: not the account, not its controller, not the token itself, not the
    // ordinary coin.
    let (token_at, coin_at) = (FIRST_FREE, FIRST_FREE + 1);
    for pointed in 0..4u8 {
        let mut layout = Raw::honest(&kit, &Spend { transfers: vec![], ..bare.clone() });
        layout.extras.push(Extra {
            coin: held.coin.clone(),
            unlock: token_witness(&held.state, Some(&all_to_bob.outputs), &[pointed]),
        });
        layout.extras.push(Extra::ordinary(Coin::ordinary(0xa1, 10 * KAS)));
        layout.outputs.extend(token_outputs(
            &kit,
            &all_to_bob.outputs,
            token_at,
            scene.minter.token_id,
        ));
        layout
            .outputs
            .push(TransactionOutput::new(10 * KAS - TOKEN_FEE, ScriptPublicKey::ordinary()));
        let tx = layout.owner_signed(&kit, scene.chain.key(0));
        let entries = layout.entries();
        assert_eq!(entries.len(), 4);
        // The owner signed all of it and the ordinary coin is a key lock, so the account, its
        // controller and the coin pass. The token refuses.
        for index in [AT_ACCOUNT, AT_OTS, coin_at] {
            tx.run(&entries, index).unwrap();
        }
        assert_rejected(&tx, &entries, token_at);
    }

    // What helps is any KAS at the address, from anybody. Here a stranger pays 1 KAS to it, in an
    // ordinary payment that needs nothing from the account. The owner then signs a spend that moves
    // the tokens beside that KAS and takes the fee out of it.
    let (paid, spent) = kit.deposit_tx(account, 0x75, KAS);
    paid.assert_accepted(&[spent]);
    let dust = Coin::from_output(&paid, 0).unwrap();
    let mut plan = scene.spending(vec![dust], vec![change(&kit, account, KAS - TOKEN_FEE)]);
    plan.transfers = vec![all_to_bob.clone()];
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    let entries = plan.entries();
    tx.assert_accepted(&entries);
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (4, 4));
    // The fee is all that the stranger's KAS gave up.
    assert_eq!(Measurement::take(&tx, &entries).unwrap().fee_sompi, TOKEN_FEE);

    // A sender can see to it in the transfer itself: one transaction that pays the tokens and a
    // little KAS to the same address. What arrives then moves with no help from anybody.
    let alice = scene.minter.mint(&kit, 0x77, TokenState::key_held(&ALICE, 40));
    let at_address = scene.address(&kit, 40);
    let (sent, entries) = key_transfer_with(
        &kit,
        &alice,
        &ALICE,
        &[TokenOutput::of(at_address)],
        0x78,
        &[change(&kit, account, 2 * KAS)],
    );
    sent.assert_accepted(&entries);
    let (tokens, kas) =
        (TokenCoin::from_output(&sent, 0, at_address), Coin::from_output(&sent, 1).unwrap());
    let mut plan = scene.spending(vec![kas], vec![change(&kit, account, 2 * KAS - TOKEN_FEE)]);
    plan.transfers = vec![Transfer {
        inputs: vec![tokens],
        outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 40))],
    }];
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    tx.assert_accepted(&plan.entries());

    // Tokens held by covenant ID, the default form, need not even that: the account itself is what
    // they ask for. A spend with no coin moves them, and the sompi the token output carries pays
    // the fee.
    let by_id = scene.by_id(&kit, 0x76, 300);
    let mut all = TokenOutput::of(TokenState::key_held(&BOB, 300));
    all.value -= TOKEN_FEE;
    let mut plan = scene.spending(vec![], vec![]);
    plan.transfers = vec![Transfer { inputs: vec![by_id], outputs: vec![all] }];
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    tx.assert_accepted(&plan.entries());
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (3, 3));
}

#[test]
fn several_token_outputs_merge_under_one_signature() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let first = scene.at_address(&kit, 0x74, 300);
    let second = scene.by_id(&kit, 0x75, 200);
    let third = scene.at_address(&kit, 0x76, 100);

    // The first input leads and the token's rules run there. The others only show that their owner
    // agrees, each in the way its scheme asks.
    let merge = Transfer {
        inputs: vec![first, second, third],
        outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 600))],
    };
    let plan = scene.moving(&kit, merge);
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    tx.assert_accepted(&plan.entries());
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (6, 4));
    assert_eq!(
        tx.outputs[PAID].covenant,
        Some(CovenantBinding::new(TOKEN as u16, scene.minter.token_id))
    );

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
        Transfer {
            inputs: vec![gold],
            outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 500))],
        },
        Transfer {
            inputs: vec![silver],
            outputs: vec![TokenOutput::of(TokenState::key_held(&ALICE, 70))],
        },
    ];
    let back = change(&kit, account, 10 * KAS - TOKEN_FEE);
    let mut plan = scene.spending(vec![scene.coin.clone()], vec![back]);
    plan.transfers = transfers;
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    tx.assert_accepted(&plan.entries());
    // Each token's outputs are admitted by its own leader.
    assert_eq!(
        tx.outputs[PAID].covenant,
        Some(CovenantBinding::new(TOKEN as u16, scene.minter.token_id))
    );
    assert_eq!(
        tx.outputs[PAID + 1].covenant,
        Some(CovenantBinding::new(TOKEN as u16 + 1, other.token_id))
    );

    // One token cannot be split over two transfers: its rules run once.
    let half = scene.by_id(&kit, 0x75, 10);
    let mut twice = plan.clone();
    twice.transfers[1] = Transfer {
        inputs: vec![half],
        outputs: vec![TokenOutput::of(TokenState::key_held(&ALICE, 10))],
    };
    refused(&kit, &twice, "one transfer per token");
}

// ---------------------------------------------------------------------------
// What the signature covers
// ---------------------------------------------------------------------------

/// An honest spend that sends 300 of the account's 500 tokens to Bob and keeps the rest at the
/// address, with its transaction. The inputs are the account, its controller, the coin and the
/// token. The outputs are the two successors, the coin's change and the two token outputs.
fn payment(kit: &Kit<'_>, scene: &mut Scene) -> (Spend, Transaction) {
    let held = scene.at_address(kit, 0x74, 500);
    let kept = scene.address(kit, 200);
    let plan = scene.moving(
        kit,
        Transfer {
            inputs: vec![held],
            outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 300)), TokenOutput::of(kept)],
        },
    );
    let tx = signed(kit, &plan, scene.chain.key(0));
    tx.assert_accepted(&plan.entries());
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

    // The same spend with another recipient for the same amount, with Bob's key read under another
    // owner scheme, with the amounts swapped, or with the recipient's output opened to borrowing.
    // The token accepts each of them: the total is the same. The owner's signature is for none of
    // them.
    let alternatives = [
        (TokenOutput::of(TokenState::key_held(&THIEF, 300)), kept),
        (
            TokenOutput::of(TokenState {
                owner_scheme: TokenState::OWNER_P2PKH_SCHNORR,
                ..recipient.state
            }),
            kept,
        ),
        (
            TokenOutput::of(TokenState::key_held(&BOB, 200)),
            TokenOutput::of(TokenState { amount: 300, ..kept.state }),
        ),
        (
            TokenOutput::of(TokenState {
                borrow_scheme: TokenState::BORROW_AMOUNT_THRESHOLD,
                ..recipient.state
            }),
            kept,
        ),
        (
            TokenOutput::of(TokenState {
                borrow_scheme: TokenState::BORROW_AMOUNT_THRESHOLD,
                borrow_guard: [7; 32],
                ..recipient.state
            }),
            kept,
        ),
        (recipient, TokenOutput::of(scene.covenant(200))),
    ];
    for (recipient, kept) in alternatives {
        let mut other = plan.clone();
        other.transfers[0].outputs = vec![recipient, kept];
        // Signed for, it is a valid spend.
        let mut forged = signed(&kit, &other, scene.chain.key(0));
        forged.assert_accepted(&entries);
        // Under the witness the owner released for the first spend, the controller refuses it, and
        // only the controller.
        forged.inputs[AT_OTS].signature_script = tx.inputs[AT_OTS].signature_script.clone();
        forged.finalize();
        for index in [AT_ACCOUNT, ADDRESS, TOKEN] {
            forged.run(&entries, index).unwrap();
        }
        assert!(matches!(forged.run(&entries, AT_OTS), Err(TxScriptError::VerifyError)));
    }

    // The sompi a token output carries. The token does not look at an output's value. The signature
    // does: one sompi less in Bob's output, left to the fee or moved to the account's own token
    // output.
    for moved_to in [None, Some(PAID + 1)] {
        let mut skimmed = tx.clone();
        skimmed.outputs[PAID].value -= 1;
        if let Some(index) = moved_to {
            skimmed.outputs[index].value += 1;
        }
        skimmed.finalize();
        for index in [AT_ACCOUNT, ADDRESS, TOKEN] {
            skimmed.run(&entries, index).unwrap();
        }
        assert!(matches!(skimmed.run(&entries, AT_OTS), Err(TxScriptError::VerifyError)));
    }

    // The covenant an output belongs to. An output that keeps its script and loses its binding is
    // no token output at all: a coin at a script hash. The token objects too, for its own reasons.
    // The controller objects because the covenant ID is part of every signed output.
    let mut unbound = tx.clone();
    unbound.outputs[PAID].covenant = None;
    unbound.finalize();
    assert!(matches!(unbound.run(&entries, AT_OTS), Err(TxScriptError::VerifyError)));
    assert_rejected(&unbound, &entries, TOKEN);
}

#[test]
fn which_token_input_admits_the_outputs_is_signed_and_the_tokens_rule() {
    // A signature covers the covenant binding of every output: the engine's signing hash holds the
    // covenant ID and the input that admits the output. The token's rules run in the input that
    // leads a transfer, and that input counts the outputs it admits itself. So two things refuse a
    // binding rewritten to name another token input.
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let first = scene.at_address(&kit, 0x74, 300);
    let second = scene.at_address(&kit, 0x75, 200);
    let plan = scene.moving(
        &kit,
        Transfer {
            inputs: vec![first, second],
            outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 500))],
        },
    );
    let tx = signed(&kit, &plan, scene.chain.key(0));
    let entries = plan.entries();
    tx.assert_accepted(&entries);
    assert_eq!(
        tx.outputs[PAID].covenant,
        Some(CovenantBinding::new(TOKEN as u16, scene.minter.token_id))
    );

    // Somebody rewrites the binding to name the second token input.
    let mut rebound = tx.clone();
    rebound.outputs[PAID].covenant =
        Some(CovenantBinding::new(TOKEN as u16 + 1, scene.minter.token_id));
    rebound.finalize();
    // The controller's signing hash has changed, so it refuses.
    assert_ne!(sighash(&rebound, &entries, AT_OTS), sighash(&tx, &entries, AT_OTS));
    assert!(matches!(rebound.run(&entries, AT_OTS), Err(TxScriptError::VerifyError)));
    // The leader finds no output of its own and refuses.
    assert_rejected(&rebound, &entries, TOKEN);
}

/// The account's 500 tokens as somebody else would add them to a transaction: the token input, with
/// a witness that sends all of them to a key of that somebody's, and the output that takes them.
/// `leader` is the index the token input will have. Held by the account's ID, the tokens need
/// nothing more in the witness. Held at the address, the witness points at the coin at input 2.
fn loot(
    kit: &Kit<'_>,
    scene: &mut Scene,
    tag: u8,
    leader: usize,
    at_address: bool,
) -> (Extra, Vec<TransactionOutput>) {
    let (held, owner): (TokenCoin, &[u8]) = if at_address {
        (scene.at_address(kit, tag, 500), &[ADDRESS as u8])
    } else {
        (scene.by_id(kit, tag, 500), &[])
    };
    let taken = [TokenOutput::of(TokenState::key_held(&THIEF, 500))];
    let token =
        Extra { coin: held.coin.clone(), unlock: token_witness(&held.state, Some(&taken), owner) };
    (token, token_outputs(kit, &taken, leader, scene.minter.token_id))
}

#[test]
fn no_token_rides_along_unsigned() {
    let kit = token_kit();

    // The token and its output as a transaction of their own would be refused only for want of the
    // account among the inputs, or of a coin at its address. Beside a spend of the account they
    // have both. So what follows is decided by the controller.
    //
    // The owner signed a KAS payment and nothing else. Somebody adds the account's token and an
    // output to themselves.
    for at_address in [false, true] {
        let mut scene = Scene::new(&kit);
        let own = scene.spending(vec![scene.coin.clone()], vec![pay(10 * KAS - FEE)]);
        let mut layout = Raw::honest(&kit, &own);
        let signature = scene.chain.key(0).sign(&layout.message());
        layout.build(&kit, &signature).assert_accepted(&layout.entries());
        let (token, taken) = loot(&kit, &mut scene, 0x74, TOKEN, at_address);
        layout.extras.push(token);
        layout.outputs.extend(taken);
        let carried = layout.build(&kit, &signature);
        let entries = layout.entries();
        assert_eq!((entries.len(), carried.outputs.len()), (4, 4));
        // The account sees its controller, the coin sees its account and the token sees what it
        // asks for. The controller is the one that refuses: its signature covers neither the token
        // input nor the token output.
        for index in [AT_ACCOUNT, ADDRESS, TOKEN] {
            carried.run(&entries, index).unwrap();
        }
        assert!(matches!(carried.run(&entries, AT_OTS), Err(TxScriptError::VerifyError)));
    }

    // An output is refused as well when an input the owner signed admits it. Here the owner signed
    // a token transfer, and somebody adds a second token output under the signed leader, paid out
    // of the fee. It holds no tokens, so the token's amounts still add up. The token's witness
    // holds no secret and no signature covers it, so that somebody rewrites it to name both
    // outputs.
    let mut scene = Scene::new(&kit);
    let held = scene.by_id(&kit, 0x75, 500);
    let paid = TokenOutput::of(TokenState::key_held(&BOB, 500));
    let own = scene.moving(&kit, Transfer { inputs: vec![held.clone()], outputs: vec![paid] });
    let layout = Raw::honest(&kit, &own);
    let signature = scene.chain.key(0).sign(&layout.message());
    layout.build(&kit, &signature).assert_accepted(&layout.entries());
    let mut extra = TokenOutput::of(TokenState::key_held(&THIEF, 0));
    extra.value = TOKEN_FEE / 2;
    let mut more = layout.clone();
    more.extras[TOKEN - FIRST_FREE].unlock = token_witness(&held.state, Some(&[paid, extra]), &[]);
    more.outputs.extend(token_outputs(&kit, &[extra], TOKEN, scene.minter.token_id));
    let tx = more.build(&kit, &signature);
    let entries = more.entries();
    assert_eq!((entries.len(), tx.outputs.len()), (4, 5));
    // The token is content with that. The controller is not: it signed four outputs.
    for index in [AT_ACCOUNT, ADDRESS, TOKEN] {
        tx.run(&entries, index).unwrap();
    }
    assert!(matches!(tx.run(&entries, AT_OTS), Err(TxScriptError::VerifyError)));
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

    // The chain's last key installs the head of a fresh chain, in an ordinary spend. No token is in
    // that transaction and none changes: each names the account, by its ID or by its address, and
    // neither of those depends on the keys that sign for it.
    let fresh = Chain::new(0x40, 3);
    let back = change(&kit, account, 10 * KAS - FEE);
    let rekey =
        spend(&scene.account, &scene.signer, fresh.head(), vec![scene.coin.clone()], vec![back]);
    let tx = rekey.prove(&kit, &signature(&kit, &rekey, scene.chain.key(0))).unwrap();
    let (same_account, signer) = rekey.successors(&tx).unwrap();
    assert_eq!((same_account.id, same_account.account), (account, scene.account.account));
    assert_eq!(signer.state.guard, fresh.head());
    let coin = Coin::from_output(&tx, FIRST_FREE as u32).unwrap();

    // The fresh chain's first key moves both.
    let merge = Transfer {
        inputs: vec![at_address, by_id],
        outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 700))],
    };
    let back = change(&kit, account, coin.utxo.amount - TOKEN_FEE + TokenOutput::SOMPI);
    let mut transfer =
        spend(&same_account, &signer, fresh.after(0), vec![coin.clone()], vec![back]);
    transfer.transfers = vec![merge];
    let tx = transfer.prove(&kit, &signature(&kit, &transfer, fresh.key(0))).unwrap();
    tx.assert_accepted(&transfer.entries());
    assert_eq!(tx.inputs.len(), 5);

    // A controller the account does not name does not move its tokens. The library refuses to sign
    // for it.
    let other_chain = Chain::new(0x60, 3);
    let other = open_ots(&kit, 0x78, other_chain.head());
    let foreign = Spend {
        signer: other.clone(),
        next: OtsState { guard: other_chain.after(0) },
        ..transfer.clone()
    };
    assert!(foreign.check(&kit).is_err());
    assert!(foreign.message(&kit).is_err());
    // Signed all the same, by hand, with a key of that controller's chain, the same transfer has
    // everything but the account's consent: that controller, the coin and both tokens are content,
    // and the account does not follow that controller.
    let layout = Raw::honest(&kit, &foreign);
    let tx = layout.owner_signed(&kit, other_chain.key(0));
    let entries = layout.entries();
    assert_eq!(entries.len(), 5);
    for index in [AT_OTS, ADDRESS, TOKEN, TOKEN + 1] {
        tx.run(&entries, index).unwrap();
    }
    assert_rejected(&tx, &entries, AT_ACCOUNT);

    // The key that does sign for the account can hand it to that controller. An account that names
    // a one-time-signature sigscheme directly belongs to its key chain altogether: the signature
    // covers the account's successor, and nothing else has a say. So a spend can take the account,
    // and the tokens that name it, to another controller. An account behind a recovery policy
    // (`kaa-examples-policy-recovery`) is different: there no spend moves it. Here the transfer
    // above also hands the account to the other controller, and keeps 200 of the tokens for the
    // account.
    let kept = scene.covenant(200);
    let mut handed = Spend { next_controller: Some(other.id), ..transfer.clone() };
    handed.transfers[0].outputs =
        vec![TokenOutput::of(TokenState::key_held(&BOB, 500)), TokenOutput::of(kept)];
    handed.outputs = vec![change(&kit, account, coin.utxo.amount - TOKEN_FEE)];
    let tx = handed.prove(&kit, &signature(&kit, &handed, fresh.key(0))).unwrap();
    tx.assert_accepted(&handed.entries());
    let (moved, left_behind) = handed.successors(&tx).unwrap();
    assert_eq!((moved.id, moved.account.controller), (account, other.id));

    // The tokens it kept name the account ID, and the ID is what it was. Who signs for them has
    // changed. The chain that signed the move has keys left and no account any more: the library
    // refuses to sign with it, and the account refuses the transaction that is built anyway.
    let kept = TokenCoin::from_output(&tx, PAID as u32 + 1, kept);
    let mut all = TokenOutput::of(TokenState::key_held(&BOB, 200));
    all.value -= TOKEN_FEE;
    let mut late = spend(&moved, &left_behind, fresh.after(1), vec![], vec![]);
    late.transfers = vec![Transfer { inputs: vec![kept], outputs: vec![all] }];
    assert_eq!(
        late.check(&kit).unwrap_err().to_string(),
        "the account does not name this controller"
    );
    assert!(late.message(&kit).is_err());
    let layout = Raw::honest(&kit, &late);
    let tx = layout.owner_signed(&kit, fresh.key(1));
    let entries = layout.entries();
    // The account, the controller it no longer names, and the token.
    assert_eq!(entries.len(), 3);
    for index in [AT_OTS, FIRST_FREE] {
        tx.run(&entries, index).unwrap();
    }
    assert_rejected(&tx, &entries, AT_ACCOUNT);

    // The controller the account names now signs for them.
    let plan = Spend { signer: other, next: OtsState { guard: other_chain.after(0) }, ..late };
    let tx = plan.prove(&kit, &signature(&kit, &plan, other_chain.key(0))).unwrap();
    tx.assert_accepted(&plan.entries());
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
        (
            vec![TokenOutput::of(TokenState::key_held(&BOB, 501))],
            "spends 500 tokens and creates 501",
        ),
        (
            vec![TokenOutput::of(TokenState {
                owner_scheme: 0x05,
                ..TokenState::key_held(&BOB, 500)
            })],
            "owner scheme",
        ),
        (
            vec![TokenOutput::of(TokenState {
                borrow_scheme: 0x04,
                ..TokenState::key_held(&BOB, 500)
            })],
            "borrow scheme",
        ),
        (
            vec![TokenOutput::of(TokenState {
                extension_commitment: [1; 32],
                ..TokenState::key_held(&BOB, 500)
            })],
            "extension commitment",
        ),
        (
            vec![
                TokenOutput::of(TokenState::key_held(&BOB, 200)),
                TokenOutput::of(TokenState::key_held(&BOB, 100)),
                TokenOutput::of(TokenState::key_held(&BOB, 100)),
                TokenOutput::of(TokenState::key_held(&BOB, 100)),
            ],
            "between 1 and 3 outputs",
        ),
    ] {
        let plan = scene.moving(&kit, Transfer { inputs: vec![held.clone()], outputs });
        refused(&kit, &plan, reason);
    }
    // Tokens of somebody else, and an output that is no token at all.
    let foreign = scene.minter.mint(&kit, 0x75, TokenState::key_held(&ALICE, 500));
    let plan = scene.moving(
        &kit,
        Transfer {
            inputs: vec![foreign],
            outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 500))],
        },
    );
    refused(&kit, &plan, "not held by this account");
    let mut fake = held.clone();
    fake.state.amount = 5_000;
    let plan = scene.moving(
        &kit,
        Transfer {
            inputs: vec![fake],
            outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 5_000))],
        },
    );
    refused(&kit, &plan, "not an output of a token program");
    // Tokens that name the account's controller. It is not the account, and the library does not
    // take such tokens for the account's.
    let theirs =
        scene.minter.mint(&kit, 0x79, TokenState::held_by(scene.signer.id, 500, Token::EXTENSION));
    let plan = scene.moving(
        &kit,
        Transfer {
            inputs: vec![theirs],
            outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 500))],
        },
    );
    refused(&kit, &plan, "not held by this account");

    // Where the library is wrong about a token, the token's script still decides, and a key that
    // signs once is not spent on the attempt. Here a wallet believes the token moves four outputs
    // at once.
    let mut lenient = Token::rebuild(tempfile::tempdir().unwrap().path());
    lenient.max_outputs = 4;
    let lenient_kit = scripts().kit_holding(&[], &[&lenient]).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut wallet = Wallet::create(&directory.path().join("account.wallet"), 3).unwrap();
    let (account, signer) = open_account(&lenient_kit, 0x81, wallet.head());
    let coin = lenient_kit.deposit(account.id, 0x82, 10 * KAS);
    let held = scene.minter.mint(
        &lenient_kit,
        0x84,
        TokenState::held_at(&lenient_kit, account.id, 400, Token::EXTENSION).unwrap(),
    );
    let previous = wallet.previous(signer.state.guard, None).unwrap();
    let back = change(&lenient_kit, account.id, 7 * KAS - TOKEN_FEE);
    let mut plan = spend(&account, &signer, previous, vec![coin], vec![back]);
    plan.transfers = vec![Transfer {
        inputs: vec![held],
        outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 100)); 4],
    }];
    plan.check(&lenient_kit).unwrap();
    // The token is input 3, after the coin.
    let error = wallet.authorize(&lenient_kit, &plan).err().unwrap().to_string();
    assert!(error.contains(&format!("input {TOKEN} script failed")), "{error}");
    assert!(!wallet.status(Some(signer.state.guard)).unwrap().bound);
}

// ---------------------------------------------------------------------------
// Borrowed receive
// ---------------------------------------------------------------------------

/// `state`, open to anyone who adds at least one token to it.
fn borrowable(state: TokenState) -> TokenState {
    TokenState { borrow_scheme: TokenState::BORROW_AMOUNT_THRESHOLD, ..state }
}

/// Alice adds `added` of her tokens to the output `open` without asking its owner. The output leads
/// the transfer on the borrowed path, and Alice signs for her own. Returns the transaction, what it
/// spent, and the output that replaces `open`.
fn top_up(
    kit: &Kit<'_>,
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
    let lead = EntryCall::new("transfer").args(args![next.clone(), vec![Transfer::PATH_BORROW]]);
    let follow = EntryCall::new("transfer_delegator")
        .args_with(|tx, index| args![tx.signature_by(index, &ALICE)]);
    let funding = Coin::ordinary(tag, KAS + FEE);
    let binding = CovenantBinding::new(0, token_id);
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
    let tx = kit.build(&context).unwrap();
    let entries = vec![open.coin.utxo.clone(), alice.coin.utxo.clone(), funding.utxo];
    let topped = TokenCoin::from_output(&tx, 0, after[0]);
    (tx, entries, topped)
}

#[test]
fn a_top_up_voids_a_signature_over_an_open_token_output() {
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let ours = scene.lineages();

    for (tag, state) in
        [(0x74, borrowable(scene.covenant(200))), (0x84, borrowable(scene.address(&kit, 200)))]
    {
        let open = scene.minter.mint(&kit, tag, state);
        let alice = scene.minter.mint(&kit, tag + 1, TokenState::key_held(&ALICE, 100));

        // The library refuses to spend a one-time key on such an output.
        let plan = scene.moving(
            &kit,
            Transfer {
                inputs: vec![open.clone()],
                outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 200))],
            },
        );
        refused(&kit, &plan, "open to borrowed receive");

        // No script does. Signed by hand, the transfer is a valid transaction: this is a rule for
        // the signer, not for the chain.
        let layout = Raw::honest(&kit, &plan);
        let signature = scene.chain.key(0).sign(&layout.message());
        let signed = layout.build(&kit, &signature);
        signed.assert_accepted(&layout.entries());

        // Before it confirms, Alice adds 11 tokens to the open output. Neither the account nor its
        // controller is in her transaction.
        let (topped_up, entries, topped) =
            top_up(&kit, scene.minter.token_id, &open, &alice, 11, tag + 2);
        topped_up.assert_accepted(&entries);
        assert!(untouched(&entries, &ours));
        // Both transactions spend the same output, so only one confirms. If it is Alice's, the
        // owner's is dead.
        assert_eq!(topped_up.inputs[0].previous_outpoint, signed.inputs[TOKEN].previous_outpoint);
        assert_ne!(topped.coin.outpoint, open.coin.outpoint);
        assert_eq!((topped.state.amount, topped.state.owner), (211, open.state.owner));

        // The account still holds the tokens, in the output that replaced the open one. The
        // signature the owner released does not move it: a signature names the outputs it spends.
        // Not with the outputs it signed, where the token objects to the missing 11, and not with
        // all 211 paid to Bob, where the token is content.
        for outputs in [
            plan.transfers[0].outputs.clone(),
            vec![TokenOutput::of(TokenState::key_held(&BOB, 211))],
        ] {
            let exact = outputs[0].state.amount == 211;
            let again = scene.moving(&kit, Transfer { inputs: vec![topped.clone()], outputs });
            let layout = Raw::honest(&kit, &again);
            let tx = layout.build(&kit, &signature);
            let entries = layout.entries();
            for index in [AT_ACCOUNT, ADDRESS] {
                tx.run(&entries, index).unwrap();
            }
            assert_eq!(tx.run(&entries, TOKEN).is_ok(), exact);
            assert!(matches!(tx.run(&entries, AT_OTS), Err(TxScriptError::VerifyError)));
            // Only a second signature by the same key would do, and a one-time key gives one.
            if exact {
                (layout.owner_signed(&kit, scene.chain.key(0))).assert_accepted(&entries);
            }
        }
    }

    // Nor does such an account leave its own tokens open.
    let closed = scene.at_address(&kit, 0x94, 300);
    for kept in [borrowable(scene.address(&kit, 300)), borrowable(scene.covenant(300))] {
        let plan = scene.moving(
            &kit,
            Transfer { inputs: vec![closed.clone()], outputs: vec![TokenOutput::of(kept)] },
        );
        refused(&kit, &plan, "open to borrowed receive");
    }
    // Paying somebody else into an open output is their business.
    let plan = scene.moving(
        &kit,
        Transfer {
            inputs: vec![closed],
            outputs: vec![TokenOutput::of(borrowable(TokenState::key_held(&BOB, 300)))],
        },
    );
    plan.check(&kit).unwrap();
    let tx = plan.prove(&kit, &signature(&kit, &plan, scene.chain.key(0))).unwrap();
    tx.assert_accepted(&plan.entries());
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
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    let mut minter = Minter::launch(&kit, 0x73);
    let at_address = TokenState::held_at(&kit, account.id, 500, Token::EXTENSION).unwrap();
    let held = minter.mint(&kit, 0x74, at_address);

    let guard = signer.state.guard;
    let previous = wallet.previous(guard, None).unwrap();
    let kept = TokenState { amount: 200, ..at_address };
    let outputs = vec![pay(4 * KAS), change(&kit, account.id, 5 * KAS - TOKEN_FEE)];
    let mut plan = spend(&account, &signer, previous, vec![coin], outputs);
    plan.transfers = vec![Transfer {
        inputs: vec![held],
        outputs: vec![TokenOutput::of(TokenState::key_held(&BOB, 300)), TokenOutput::of(kept)],
    }];

    // One key, one message: KAS and tokens together.
    let authorized = wallet.authorize(&kit, &plan).unwrap();
    authorized.transaction.assert_accepted(&plan.entries());
    assert_eq!((authorized.transaction.inputs.len(), authorized.transaction.outputs.len()), (4, 6));
    assert!(wallet.status(Some(guard)).unwrap().bound);

    // Asked again, also after the file was closed and opened, the journal returns the same
    // signature and the same transaction.
    let again = wallet.authorize(&kit, &plan).unwrap();
    assert!(again.signature == authorized.signature);
    assert_eq!(again.transaction, authorized.transaction);
    drop(wallet);
    let mut wallet = Wallet::open(&path).unwrap();
    assert!(wallet.authorize(&kit, &plan).unwrap().signature == authorized.signature);

    // The stored spend holds the transfers too.
    let stored: Spend = serde_json::from_slice(&wallet.pending(guard).unwrap().unwrap()).unwrap();
    assert_eq!(stored, plan);
    assert_eq!(stored.transfers[0].outputs[0].state, TokenState::key_held(&BOB, 300));

    // The same key signs no other destination for the tokens, whatever happens to the KAS.
    let mut other = plan.clone();
    other.transfers[0].outputs[0].state = TokenState::key_held(&THIEF, 300);
    other.check(&kit).unwrap();
    let error = wallet.authorize(&kit, &other).err().unwrap().to_string();
    assert!(error.contains("slot already bound to a different"), "{error}");
}

// ---------------------------------------------------------------------------
// The bounds
// ---------------------------------------------------------------------------

/// A spend of `count` deposits of 5 KAS and three token outputs of the account, to `payees`
/// ordinary outputs and `created` token outputs.
fn sized(kit: &Kit<'_>, scene: &mut Scene, count: usize, payees: usize, created: usize) -> Spend {
    let coins: Vec<Coin> =
        (0..count).map(|index| kit.deposit(scene.id(), 0xb0 + index as u8, 5 * KAS)).collect();
    let tokens = vec![
        scene.at_address(kit, 0x74, 300),
        scene.by_id(kit, 0x75, 200),
        scene.at_address(kit, 0x76, 100),
    ];
    // Three token outputs come in. What the transfer frees goes to the payees.
    let total = 5 * KAS * count as u64 + (3 - created as u64) * TokenOutput::SOMPI - KAS;
    let each = total / payees as u64;
    let mut outputs = vec![pay(each); payees];
    outputs[0].value += total - each * payees as u64;
    let paid = (0..created)
        .map(|index| {
            TokenOutput::of(TokenState::key_held(
                &BOB,
                if index == 0 { 600 - 100 * (created as u64 - 1) } else { 100 },
            ))
        })
        .collect();
    let mut plan = scene.spending(coins, outputs);
    plan.transfers = vec![Transfer { inputs: tokens, outputs: paid }];
    plan
}

#[test]
fn a_spend_with_tokens_has_no_bound() {
    // The script reads no input or output by index but its own successor's, so a spend has no bound
    // on either beyond the mass limits. The account, its controller, 12 coins and 3 token inputs:
    // 17 inputs. The two successors, 4 payees and 3 token outputs: 9 outputs.
    let kit = token_kit();
    let mut scene = Scene::new(&kit);
    let large = sized(&kit, &mut scene, 12, 4, 3);
    let tx = large.assemble(&kit, &signature(&kit, &large, scene.chain.key(0))).unwrap();
    let measured = Measurement::take(&tx, &large.entries()).unwrap();
    assert_eq!((measured.inputs, measured.outputs), (17, 9));
    let leader = FIRST_FREE + large.coins.len();
    println!(
        "12 coins and 3 token inputs to 4 payees and 3 token outputs: {} tx bytes, controller {} script units, token leader {}, the inputs that follow it {} and {}, relay floor {} sompi",
        measured.estimated_tx_bytes,
        measured.script_units[AT_OTS],
        measured.script_units[leader],
        measured.script_units[leader + 1],
        measured.script_units[leader + 2],
        measured.relay_fee_floor_sompi
    );

    // A signature over the spend without its last token input does not let that input ride: the
    // signing hash covers every input.
    let layout = Raw::honest(&kit, &large);
    let mut short = layout.clone();
    let last = short.extras.pop().unwrap();
    let partial = scene.chain.key(0).sign(&short.message());
    short.extras.push(last);
    assert_rejected(&short.build(&kit, &partial), &short.entries(), AT_OTS);
    // Nor does one without the last token output let it follow.
    let mut short = layout.clone();
    let last = short.outputs.pop().unwrap();
    let partial = scene.chain.key(0).sign(&short.message());
    short.outputs.push(last);
    assert_rejected(&short.build(&kit, &partial), &short.entries(), AT_OTS);
}
