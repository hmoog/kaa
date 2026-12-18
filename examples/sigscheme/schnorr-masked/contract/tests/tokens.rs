//! KCC-20 tokens held by an account that names a masked Schnorr sigscheme directly.
//!
//! The token is the KCC-20 reference implementation's program, compiled from its source and taken
//! only because the result is the published program byte for byte. The `Spend` this library shares
//! with the one-time-signature library lays the token inputs after the coins and the token outputs
//! after the other outputs, and the controller's one signature covers them like every other input
//! and output. `examples/sigscheme/ots/contract/tests/tokens.rs` tries the ways around that
//! signature. This file shows that the masked Schnorr library builds the same spends.
//!
//! Every transaction runs in Rusty Kaspa's script engine, the token's own script included. Nothing
//! is submitted anywhere. Every key is a public test value.

use kaa_devkit_argent::{
    Kit, Spend,
    kcc20::{Token, TokenCoin, TokenOutput, TokenState, Transfer},
};
use kaa_devkit_wallet::Coin;
use kaa_examples_sigscheme_schnorr_masked_testing::*;
use kaspa_consensus_core::tx::CovenantBinding;

/// The kit of a wallet that also knows the token program.
fn token_kit() -> Kit<'static> {
    Kit::holding(&[scripts()], &[Token::reference()]).unwrap()
}

#[test]
fn one_signature_moves_kas_and_tokens() {
    // Shows: tokens minted to the account, one lot at its address and one by its covenant ID, move
    // in one spend the masked Schnorr sigscheme signs, beside a payment in KAS. The account, the
    // controller, the coin and the two token inputs; the two successors, the payee, the change and
    // two token outputs, which the first token input admits to the token's lineage. Every input
    // passes, the token's own included. What the account kept moves again in the next spend, signed
    // by the next key.
    let kit = token_kit();
    let controller = open_controller(&kit, 0x81, Key(0x81));
    let account = kit.open_account(0x82, controller.id);
    let coin = kit.deposit(account.id, 0x83, 10 * KAS);
    let mut minter = Minter::launch(&kit, 0x84);
    let at_address =
        minter.mint(&kit, 0x85, TokenState::held_at(account.id, 500, Token::EXTENSION).unwrap());
    let by_id = minter.mint(&kit, 0x86, TokenState::held_by(account.id, 200, Token::EXTENSION));

    let kept = TokenState::held_by(account.id, 100, Token::EXTENSION);
    let left = 10 * KAS - 4 * KAS - TOKEN_FEE;
    let outputs = vec![pay(4 * KAS), kit.change(account.id, left)];
    let transfer = Transfer {
        inputs: vec![at_address, by_id],
        outputs: vec![
            TokenOutput::of(TokenState::key_held(&Key(0xb2).secret(), 600)),
            TokenOutput::of(kept),
        ],
    };
    let plan = Plan::new(Spend::new(&account, &controller, Key(0x82).state()))
        .coins(vec![coin])
        .outputs(outputs)
        .transfers(vec![transfer]);
    let tx =
        plan.assemble_relayable(&kit, &plan.sign(&kit, &Key(0x81).keypair()).unwrap()).unwrap();
    tx.assert_accepted(&plan.entries());
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (5, 6));
    for index in [4, 5] {
        assert_eq!(tx.outputs[index].covenant, Some(CovenantBinding::new(3, minter.token_id)));
    }

    let (account, controller) = plan.successors(&tx).unwrap();
    let coin = Coin::from_output(&tx, 3).unwrap();
    let kept = TokenCoin { coin: Coin::from_output(&tx, 5).unwrap(), state: kept };
    let outputs = vec![kit.change(account.id, left - TOKEN_FEE)];
    let transfer = Transfer {
        inputs: vec![kept],
        outputs: vec![TokenOutput::of(TokenState::key_held(&Key(0xb2).secret(), 100))],
    };
    let next = Plan::new(Spend::new(&account, &controller, Key(0x83).state()))
        .coins(vec![coin])
        .outputs(outputs)
        .transfers(vec![transfer]);
    let tx =
        next.assemble_relayable(&kit, &next.sign(&kit, &Key(0x82).keypair()).unwrap()).unwrap();
    tx.assert_accepted(&next.entries());
}

#[test]
fn token_outputs_stand_anywhere_in_the_order_of_their_transfer() {
    // Shows: what the token asks of where its outputs stand. Its leader, the first token input,
    // admits every output under the token's ID and checks the k-th of them, in the order of the
    // outputs, against the k-th next state of its transfer. So the token outputs may stand anywhere
    // among the others, in the order of the transfer. One token input of the account sends 300
    // tokens to a key and keeps 200: five outputs, the two successors, the change and two token
    // outputs. Of their 120 orders, the 60 that keep the two token outputs in the order of the
    // transfer are signed by the library, and every input passes. The library refuses the other 60
    // before anything is signed. Signed by hand, each of those is refused by the token's leader.
    let kit = token_kit();
    let controller = open_controller(&kit, 0x91, Key(0x91));
    let account = kit.open_account(0x92, controller.id);
    let coin = kit.deposit(account.id, 0x93, 10 * KAS);
    let mut minter = Minter::launch(&kit, 0x94);
    let held = minter.mint(&kit, 0x95, TokenState::held_by(account.id, 500, Token::EXTENSION));
    let next = Key(0x92).state();
    let transfer = Transfer {
        inputs: vec![held],
        outputs: vec![
            TokenOutput::of(TokenState::key_held(&Key(0xb2).secret(), 300)),
            TokenOutput::of(TokenState::held_by(account.id, 200, Token::EXTENSION)),
        ],
    };
    let outputs = vec![kit.change(account.id, 10 * KAS - TOKEN_FEE - TokenOutput::SOMPI)];
    let plan = Plan::new(Spend::new(&account, &controller, next))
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
            let tx = ordered
                .assemble_relayable(&kit, &ordered.sign(&kit, &Key(0x91).keypair()).unwrap())
                .unwrap();
            tx.assert_accepted(&entries);
            for builder in [first, second] {
                assert_eq!(
                    tx.outputs[at(builder)].covenant,
                    Some(CovenantBinding::new(leader as u16, minter.token_id))
                );
            }
            kept += 1;
        } else {
            assert_refused!(
                ordered.sign(&kit, &Key(0x91).keypair()),
                kaa_devkit_argent::Error::TransferOrder
            );
            // The same transaction with the two token outputs the other way round, built and signed
            // by the library, then exchanged and signed again exactly as it stands.
            let mut swapped = order.clone();
            swapped.swap(at(first), at(second));
            let other = plan.clone().output_order(swapped);
            let mut tx = other
                .assemble_relayable(&kit, &other.sign(&kit, &Key(0x91).keypair()).unwrap())
                .unwrap();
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
            tx.assert_refused_by(&entries, &[leader]);
            refused += 1;
        }
    }
    assert_eq!((kept, refused), (60, 60));
}
