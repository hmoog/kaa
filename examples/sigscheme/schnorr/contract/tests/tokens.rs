//! KCC-20 tokens held by an account that names a Schnorr sigscheme directly.
//!
//! The token is the KCC-20 reference implementation's program, compiled from its source by
//! kaa-testing and taken only because the result is the published program byte for byte. The spend
//! builder this library shares with the one-time-signature library lays the token inputs after the
//! coins and the token outputs after the other outputs, and the controller's one signature covers
//! them like every other input and output. `examples/sigscheme/ots/contract/tests/tokens.rs` tries
//! the ways around that signature. This file shows that the Schnorr library builds the same spends.
//!
//! Every transaction runs in Rusty Kaspa's script engine, the token's own script included. Nothing
//! is submitted anywhere. Every key is a public test value.

use kaa_devkit_argent::{
    Kit, Spend,
    kcc20::{Token, TokenCoin, TokenOutput, TokenState, Transfer},
};
use kaa_devkit_wallet::Coin;
use kaa_examples_sigscheme_schnorr_testing::*;
use kaspa_consensus_core::tx::CovenantBinding;

/// The kit of a wallet that also knows the token program.
fn token_kit() -> Kit<'static> {
    Kit::holding(&[scripts()], &[Token::reference()]).unwrap()
}

#[test]
fn one_signature_moves_kas_and_tokens() {
    // Shows: tokens minted to the account, one lot at its address and one by its covenant ID, move
    // in one spend the Schnorr sigscheme signs, beside a payment in KAS. The account, the
    // controller, the coin and the two token inputs; the two successors, the payee, the change and
    // two token outputs, which the first token input admits to the token's lineage. Every input
    // passes, the token's own included. What the account kept moves again in the next spend under
    // the same key.
    let kit = token_kit();
    let owner = key(0x81);
    let controller = open_controller(&kit, 0x81, public(0x81));
    let account = kit.open_account(0x82, controller.id);
    let coin = kit.deposit(account.id, 0x83, DEPOSIT);
    let mut minter = Minter::launch(&kit, 0x84);
    let at_address =
        minter.mint(&kit, 0x85, TokenState::held_at(account.id, 500, Token::EXTENSION).unwrap());
    let by_id = minter.mint(&kit, 0x86, TokenState::held_by(account.id, 200, Token::EXTENSION));

    let kept = TokenState::held_by(account.id, 100, Token::EXTENSION);
    let change = DEPOSIT - 4 * KAS - TOKEN_FEE;
    let outputs = vec![pay(4 * KAS), kit.change(account.id, change)];
    let transfer = Transfer {
        inputs: vec![at_address, by_id],
        outputs: vec![
            TokenOutput::of(TokenState::key_held(&[0xb2; 32], 600)),
            TokenOutput::of(kept),
        ],
    };
    let plan = Plan::new(Spend::new(&account, &controller, controller.state))
        .coins(vec![coin])
        .outputs(outputs)
        .transfers(vec![transfer]);
    let tx = plan.assemble_relayable(&kit, &plan.sign(&kit, &owner).unwrap()).unwrap();
    tx.assert_accepted(&plan.entries());
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (5, 6));
    for index in [4, 5] {
        assert_eq!(tx.outputs[index].covenant, Some(CovenantBinding::new(3, minter.token_id)));
    }

    let (account, controller) = plan.successors(&tx).unwrap();
    let coin = Coin::from_output(&tx, 3).unwrap();
    let kept = TokenCoin { coin: Coin::from_output(&tx, 5).unwrap(), state: kept };
    let outputs = vec![kit.change(account.id, change - TOKEN_FEE)];
    let transfer = Transfer {
        inputs: vec![kept],
        outputs: vec![TokenOutput::of(TokenState::key_held(&[0xb2; 32], 100))],
    };
    let next = Plan::new(Spend::new(&account, &controller, controller.state))
        .coins(vec![coin])
        .outputs(outputs)
        .transfers(vec![transfer]);
    let tx = next.assemble_relayable(&kit, &next.sign(&kit, &owner).unwrap()).unwrap();
    tx.assert_accepted(&next.entries());
}
