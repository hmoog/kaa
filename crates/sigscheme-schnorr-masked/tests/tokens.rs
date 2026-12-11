//! KCC-20 tokens held by an account that names a masked Schnorr
//! sigscheme directly.
//!
//! The token is the KCC-20 reference implementation's program, compiled
//! here and taken only because the result is the published program byte
//! for byte. The spend builder this library shares with the
//! one-time-signature library lays the token inputs after the coins and the
//! token outputs after the other outputs, and the controller's one
//! signature covers them like every other input and output.
//! `crates/sigscheme-ots/tests/tokens.rs` tries the ways around that
//! signature. This file shows that the masked Schnorr library builds the
//! same spends.
//!
//! Every transaction runs in Rusty Kaspa's script engine, the token's own
//! script included. Nothing is submitted anywhere. Every key is a public
//! test value.

mod common;

use std::{collections::BTreeMap, path::Path, sync::OnceLock};

use argent_runtime::{ArtifactValue, EntryCall, TxContext, args, state};
use common::*;
use kaa_devkit_argent::{
    engine::commit_storage_mass,
    kcc20::{self, Token, TokenCoin, TokenOutput, TokenState, Transfer},
};
use kaa_sigscheme_schnorr_masked::{Coin, Kit, Word};
use kaspa_consensus_core::{Hash, tx::CovenantBinding};

/// Sompi a fixture token output carries.
const TOKEN_SOMPI: u64 = KAS;
/// The extension commitment of the fixture token.
const EXTENSION: Word = [0; 32];
/// The most tokens the fixture minter issues at once.
const MINT_LIMIT: u64 = 1_000_000;
/// A token input carries the token program in its witness, about 4 KB, so
/// a spend that moves tokens pays more than the plain fixtures do.
const TOKEN_FEE: u64 = 3 * FEE;

/// The reference token, recompiled from its source and checked against
/// the program it publishes.
fn token() -> &'static Token {
    static BUILT: OnceLock<Token> = OnceLock::new();
    BUILT.get_or_init(|| {
        let reference =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/kcc20-reference");
        let out = tempfile::tempdir().unwrap();
        compile_token(
            &reference.join("fixtures/public-mint/kcc20.json"),
            &reference.join("contracts/public_mint.ag"),
            out.path(),
        )
        .unwrap()
    })
}

/// The kit of a wallet that also knows the token program.
fn token_kit() -> Kit<'static> {
    scripts().kit_holding(&[], &[token()]).unwrap()
}

/// `amount` tokens owned by `key`.
fn key_held(key: Key, amount: u64) -> TokenState {
    TokenState {
        amount,
        owner: key.public(),
        owner_scheme: kcc20::OWNER_P2PK_SCHNORR,
        borrow_scheme: kcc20::BORROW_DISABLED,
        borrow_guard: [0; 32],
        extension_commitment: EXTENSION,
    }
}

/// A token output holding `state` with the fixture's sompi.
fn to(state: TokenState) -> TokenOutput {
    TokenOutput { state, value: TOKEN_SOMPI }
}

/// A token of the reference program: its public minter and what is left
/// of the supply.
struct Minter {
    token_id: Hash,
    coin: Coin,
    remaining: u64,
}

impl Minter {
    fn app() -> &'static str {
        token().actor().split("::").next().unwrap()
    }

    fn actor() -> String {
        format!("{}::PublicMint", Self::app())
    }

    fn state(remaining: u64) -> BTreeMap<String, ArtifactValue> {
        state! { remaining: remaining as i64, mint_amount: MINT_LIMIT as i64, owner: Key(0x4d).public(), extension_commitment: EXTENSION }
    }

    /// Launch a token as the reference describes: a minter holding the
    /// whole supply as its allowance and a seed, in one genesis group.
    fn launch(kit: &Kit<'_>, tag: u8) -> Self {
        let supply = 21 * MINT_LIMIT;
        let funding = ordinary_coin(tag, 2 * KAS + FEE);
        let seed = format!("{}::TokenSeed", Self::app());
        let context = TxContext::new()
            .input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0)
            .actor_genesis_output(
                0,
                "launch::token",
                Self::actor().as_str(),
                Self::state(supply),
                KAS,
            )
            .actor_genesis_output(
                0,
                "launch::token",
                seed.as_str(),
                state! { owner: Key(0x4d).public(), extension_commitment: EXTENSION },
                KAS,
            );
        let mut tx = kit.build(&context).unwrap();
        commit_storage_mass(&mut tx, std::slice::from_ref(&funding.utxo)).unwrap();
        let coin = Coin::from_output(&tx, 0).unwrap();
        Self { token_id: coin.utxo.covenant_id.unwrap(), coin, remaining: supply }
    }

    /// Mint `state.amount` tokens into a new output holding `state`. Anyone
    /// can: the minter is public and asks nobody.
    fn mint(&mut self, kit: &Kit<'_>, tag: u8, state: TokenState) -> TokenCoin {
        let funding = ordinary_coin(tag, TOKEN_SOMPI + FEE);
        let left = self.remaining - state.amount;
        let binding = CovenantBinding::new(0, self.token_id);
        let context = TxContext::new()
            .actor_input(
                Self::actor().as_str(),
                Self::state(self.remaining),
                EntryCall::new("mint").args(args![state.artifact().unwrap()]),
                self.coin.outpoint,
                self.coin.utxo.clone(),
                0,
            )
            .input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0)
            .actor_output(Self::actor().as_str(), Self::state(left), binding, self.coin.utxo.amount)
            .actor_output(token().actor(), state.artifact().unwrap(), binding, TOKEN_SOMPI);
        let mut tx = kit.build(&context).unwrap();
        let entries = vec![self.coin.utxo.clone(), funding.utxo];
        commit_storage_mass(&mut tx, &entries).unwrap();
        assert_accepted(&tx, &entries);
        self.coin = Coin::from_output(&tx, 0).unwrap();
        self.remaining = left;
        TokenCoin { coin: Coin::from_output(&tx, 1).unwrap(), state }
    }
}

#[test]
fn one_signature_moves_kas_and_tokens() {
    // Shows: tokens minted to the account, one lot at its address and one
    // by its covenant ID, move in one spend the masked Schnorr sigscheme
    // signs, beside a payment in KAS. The account, the controller, the
    // coin and the two token inputs; the two successors, the payee, the
    // change and two token outputs, which the first token input admits to
    // the token's lineage. Every input passes, the token's own included.
    // What the account kept moves again in the next spend, signed by the
    // next key.
    let kit = token_kit();
    let controller = open_controller(&kit, 0x81, Key(0x81));
    let account = open_account_naming(&kit, 0x82, controller.id);
    let coin = deposit(&kit, account.id, 0x83, 10 * KAS);
    let mut minter = Minter::launch(&kit, 0x84);
    let at_address =
        minter.mint(&kit, 0x85, TokenState::held_at(&kit, account.id, 500, EXTENSION).unwrap());
    let by_id = minter.mint(&kit, 0x86, TokenState::held_by(account.id, 200, EXTENSION));

    let kept = TokenState::held_by(account.id, 100, EXTENSION);
    let left = 10 * KAS - 4 * KAS - TOKEN_FEE;
    let outputs = vec![pay(4 * KAS), change(&kit, account.id, left)];
    let transfer = Transfer {
        inputs: vec![at_address, by_id],
        outputs: vec![to(key_held(Key(0xb2), 600)), to(kept)],
    };
    let plan = account
        .spend(controller, Key(0x82).state())
        .coins(vec![coin])
        .outputs(outputs)
        .transfers(vec![transfer]);
    let tx = plan.prove(&kit, &plan.sign(&kit, &Key(0x81).secret()).unwrap()).unwrap();
    assert_accepted(&tx, &plan.entries());
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (5, 6));
    for index in [4, 5] {
        assert_eq!(tx.outputs[index].covenant, Some(CovenantBinding::new(3, minter.token_id)));
    }

    let (account, controller) = plan.successors(&tx).unwrap();
    let coin = Coin::from_output(&tx, 3).unwrap();
    let kept = TokenCoin { coin: Coin::from_output(&tx, 5).unwrap(), state: kept };
    let outputs = vec![change(&kit, account.id, left - TOKEN_FEE)];
    let transfer = Transfer { inputs: vec![kept], outputs: vec![to(key_held(Key(0xb2), 100))] };
    let next = account
        .spend(controller, Key(0x83).state())
        .coins(vec![coin])
        .outputs(outputs)
        .transfers(vec![transfer]);
    let tx = next.prove(&kit, &next.sign(&kit, &Key(0x82).secret()).unwrap()).unwrap();
    assert_accepted(&tx, &next.entries());
}

#[test]
fn token_outputs_stand_anywhere_in_the_order_of_their_transfer() {
    // Shows: what the token asks of where its outputs stand. Its leader,
    // the first token input, admits every output under the token's ID and
    // checks the k-th of them, in the order of the outputs, against the
    // k-th next state of its transfer. So the token outputs may stand
    // anywhere among the others, in the order of the transfer. One token
    // input of the account sends 300 tokens to a key and keeps 200: five
    // outputs, the two successors, the change and two token outputs. Of
    // their 120 orders, the 60 that keep the two token outputs in the
    // order of the transfer are signed by the library, and every input
    // passes. The library refuses the other 60 before anything is signed.
    // Signed by hand, each of those is refused by the token's leader.
    let kit = token_kit();
    let controller = open_controller(&kit, 0x91, Key(0x91));
    let account = open_account_naming(&kit, 0x92, controller.id);
    let coin = deposit(&kit, account.id, 0x93, 10 * KAS);
    let mut minter = Minter::launch(&kit, 0x94);
    let held = minter.mint(&kit, 0x95, TokenState::held_by(account.id, 500, EXTENSION));
    let next = Key(0x92).state();
    let transfer = Transfer {
        inputs: vec![held],
        outputs: vec![
            to(key_held(Key(0xb2), 300)),
            to(TokenState::held_by(account.id, 200, EXTENSION)),
        ],
    };
    let outputs = vec![change(&kit, account.id, 10 * KAS - TOKEN_FEE - TOKEN_SOMPI)];
    let plan = account
        .spend(controller.clone(), next)
        .coins(vec![coin])
        .outputs(outputs)
        .transfers(vec![transfer]);
    let (first, second) = (plan.first_free() + 1, plan.first_free() + 2);
    let leader = plan.first_free() + 1;
    let entries = plan.entries();
    let (mut kept, mut refused) = (0, 0);
    for order in orders(plan.output_count()) {
        let at = |builder: usize| order.iter().position(|place| *place == builder).unwrap();
        let ordered = plan.clone().output_order(order.clone());
        if at(first) < at(second) {
            let tx =
                ordered.prove(&kit, &ordered.sign(&kit, &Key(0x91).secret()).unwrap()).unwrap();
            assert_accepted(&tx, &entries);
            for builder in [first, second] {
                assert_eq!(
                    tx.outputs[at(builder)].covenant,
                    Some(CovenantBinding::new(leader as u16, minter.token_id))
                );
            }
            kept += 1;
        } else {
            let error = ordered.sign(&kit, &Key(0x91).secret()).unwrap_err().to_string();
            assert!(error.contains("changes the order of a token transfer's outputs"), "{error}");
            // The same transaction with the two token outputs the other
            // way round, built and signed by the library, then exchanged
            // and signed again exactly as it stands.
            let mut swapped = order.clone();
            swapped.swap(at(first), at(second));
            let other = plan.clone().output_order(swapped);
            let mut tx =
                other.prove(&kit, &other.sign(&kit, &Key(0x91).secret()).unwrap()).unwrap();
            tx.outputs.swap(at(first), at(second));
            sign_controller(
                &kit,
                &mut tx,
                &entries,
                AT_CONTROLLER,
                &controller.state,
                Key(0x91),
                &next,
            );
            assert_refused_by(&tx, &entries, &[leader]);
            refused += 1;
        }
    }
    assert_eq!((kept, refused), (60, 60));
}
