//! A spend: what the library builds for one, what it refuses before anything is signed, and the
//! steps a wallet takes with one.
//!
//! The sigscheme of every spend here is the open controller of kaa-testing, a test fixture whose
//! script checks nothing and whose signature is nothing. So whatever is refused here is refused by
//! the library, by the account or by the token, and never by a signature. What a signature covers
//! is shown with the sigschemes, in their crates.
//!
//! Every transaction runs in Rusty Kaspa's script engine with covenant rules on. That is local
//! execution, not acceptance by a node.

use argent_runtime::{InputSigScript, TxContext};
use kaa_core_account::{Account, Address};
use kaa_core_devkit::{
    AddressExt, Coin, Error, Live, P2sh, Spend, TransactionExt, TxContextExt,
    kcc20::{Token, TokenOutput, TokenState, Transfer},
};
use kaa_testing::{open::*, *};
use kaspa_consensus_core::{
    hashing::covenant_id::covenant_id,
    tx::{CovenantBinding, ScriptPublicKey, TransactionOutput},
};

/// A transaction made of one spend that an open controller signs.
type Plan = kaa_testing::Plan<OpenController>;

/// An account that names an open controller directly, with one coin of [`DEPOSIT`] at its address.
struct Scene {
    /// The account.
    account: Live<Account>,
    /// The open controller the account names.
    controller: Live<OpenController>,
    /// The coin at the account's address.
    coin: Coin,
}

/// The scene. `tag` picks the funding coins, so two scenes of two tags share nothing.
fn scene(tag: u8) -> Scene {
    let (account, controller) = open_account(tag);
    let coin = deposit(account.id, tag, DEPOSIT);
    Scene { account, controller, coin }
}

impl Scene {
    /// A spend of the coin at the account's address to `outputs`. The controller comes back as it
    /// is.
    fn plan(&self, outputs: Vec<TransactionOutput>) -> Plan {
        let spend = Spend::new(&self.account, &self.controller, self.controller.state);
        Plan::new(spend.coins(vec![self.coin.clone()])).outputs(outputs)
    }

    /// 6 KAS to whoever built the transaction and the rest, less the fee, back at the account's
    /// address.
    fn payment(&self) -> Plan {
        let change = change_at(self.account.id, DEPOSIT - 6 * KAS - FEE);
        self.plan(vec![pay(6 * KAS), change])
    }
}

#[test]
fn a_wallet_lays_a_spend_in_signs_it_and_takes_the_change() {
    // Shows: the three steps of a wallet. `spend` lays a spend into a context and leaves the
    // witness of its sigscheme open, `Spend::message` checks that context and gives what the key
    // signs, and `signature` puts the signature in. A context whose witness is open is not
    // assembled. `Spend::authorize` takes the same steps in one call for a transaction of the spend
    // alone, and builds nothing when its signer refuses. A spend that pays a fee takes its change:
    // after its own outputs, an output at the account's address holds what its inputs hold beyond
    // its outputs and the fee. The transaction is the one in which the caller gives that output. A
    // fee the inputs do not hold is refused, and a fee that leaves nothing adds no output.
    let scene = scene(0x3e);
    let spend = scene.plan(vec![pay(6 * KAS)]).spend.fee(FEE);

    let context = TxContext::new().spend(&spend).unwrap();
    let entries = spend.entries();
    assert_eq!(context.entries(), entries);
    assert_refused!(spend.assemble_relayable(&context), Error::Unsigned);
    spend.message(&context).unwrap();
    let tx = spend.assemble_relayable(&context.signature(&spend, &()).unwrap()).unwrap();
    tx.assert_accepted(&entries);
    assert_eq!(tx.fee(&entries).unwrap(), FEE);
    assert_eq!(tx.outputs[AT_CHANGE].value, DEPOSIT - 6 * KAS - FEE);
    assert_eq!(
        tx.outputs[AT_CHANGE].script_public_key,
        Address::try_new(scene.account.id).unwrap().script_public_key()
    );
    assert_eq!(tx.id(), scene.payment().assemble_relayable(&()).unwrap().id());
    assert_eq!(spend.authorize(|_| Ok(())).unwrap().id(), tx.id());
    assert_refused!(spend.authorize(|_| Err(Error::Unsigned)), Error::Unsigned);
    // The spend gives its change back as a coin, as it gives its successors.
    let change = Coin::from_output(&tx, AT_CHANGE as u32).unwrap();
    assert_eq!(spend.change(&tx).unwrap(), Some(change));

    let short = spend.clone().fee(DEPOSIT - 6 * KAS + 1);
    assert_refused!(short.check(), Error::InsufficientFunds);
    assert_refused!(TxContext::new().spend(&short), Error::InsufficientFunds);
    let all = spend.clone().fee(DEPOSIT - 6 * KAS);
    let context = TxContext::new().spend(&all).unwrap();
    assert_eq!(context.outputs.len(), AT_CHANGE);
    assert_eq!((all.change_output().unwrap(), all.change(&tx).unwrap()), (None, None));
    // A spend that pays no fee of its own makes no change, whatever its outputs leave.
    assert_eq!(scene.payment().change(&tx).unwrap(), None);
    // An ordinary coin beside the spend is no input of the spend: the change takes nothing of it.
    let payer = Coin::ordinary(0x3f, KAS);
    let beside = TxContext::new()
        .input(payer.outpoint, payer.utxo.clone(), InputSigScript::ordinary(), 0)
        .spend(&spend)
        .unwrap();
    let entries = beside.entries();
    spend.message(&beside).unwrap();
    let tx = spend.assemble(&beside.signature(&spend, &()).unwrap()).unwrap();
    tx.assert_accepted(&entries);
    assert_eq!(spend.change(&tx).unwrap().unwrap().utxo.amount, DEPOSIT - 6 * KAS - FEE);
    assert_eq!(tx.fee(&entries).unwrap(), FEE + KAS);
}

#[test]
fn a_spend_signs_beside_no_covenant_it_does_not_spend_and_no_coin_it_does_not_take() {
    // Shows: a signature covers the whole transaction, so the spend gives nothing to sign for a
    // transaction that holds an input of a covenant it does not spend, or a coin at the account's
    // address that it does not take: under the signature, either would move. An ordinary coin
    // beside the spend is the payer's business, and the spend gives its message for it.
    let scene = scene(0x3a);
    let spend = scene.plan(vec![]).spend;
    // The spend, then `coin`, and all of it paid out to whoever built the transaction.
    let beside = |coin: &Coin, at_address: bool| {
        let context = TxContext::new().spend(&spend).unwrap();
        let context = match at_address {
            true => context.coin(scene.account.id, coin).unwrap(),
            false => context.input(coin.outpoint, coin.utxo.clone(), InputSigScript::ordinary(), 0),
        };
        context.output(ScriptPublicKey::ordinary(), None, DEPOSIT + coin.utxo.amount - FEE)
    };

    let context = beside(&Coin::ordinary(0x3b, KAS), false);
    let entries = context.entries();
    spend.message(&context).unwrap();
    let context = context.signature(&spend, &()).unwrap();
    spend.assemble(&context).unwrap().assert_accepted(&entries);

    let untaken = deposit(scene.account.id, 0x3c, DEPOSIT);
    assert_refused!(spend.message(&beside(&untaken, true)), Error::UntakenCoin(3));
    let stranger = OpenController::open(0x3d);
    let foreign = beside(&stranger.coin, false);
    assert_refused!(spend.message(&foreign), Error::ForeignCovenant(3));
}

#[test]
fn a_spend_may_close_the_account_for_good() {
    // Shows: a spend that closes the account has no next account. The account has no successor, so
    // in the builder's order every output after the controller's stands one place earlier, and the
    // account's reserve leaves with the coin at its address, wherever the transaction sends them.
    // The controller comes back as ever. The library has no successor of the account to give, and a
    // spend that is given a next controller afterwards closes no longer.
    let scene = scene(0x19);
    let plan = scene.plan(vec![pay(RESERVE + DEPOSIT - FEE)]).close();
    assert_eq!(
        (plan.sigscheme_index(), plan.first_free(), plan.first_output(), plan.output_count()),
        (AT_CONTROLLER, FIRST_FREE, 1, 2)
    );
    let tx = plan.assemble(&()).unwrap();
    let entries = plan.entries();
    tx.assert_accepted(&entries);
    assert_eq!(tx.outputs.len(), 2);
    scene.account.check_closed(&tx, &entries, AT_ACCOUNT).unwrap();
    assert_eq!(tx.outputs[plan.output_index(plan.first_output())].value, RESERVE + DEPOSIT - FEE);
    let controller = plan.sigscheme.successor(&plan.next_state, &tx).unwrap();
    assert_eq!(controller.state, scene.controller.state);
    assert_eq!(plan.next_account().unwrap(), None);
    assert_refused!(plan.successors(&tx), Error::Closed);

    // What a closing spend leaves at the account's address stays there for good. The library gives
    // no message for an output there, and refuses a closing spend that would take its change there.
    // With everything paid out, a closing spend pays its fee and leaves no change.
    let left = change_at(scene.account.id, DEPOSIT - FEE);
    let leaving = scene.plan(vec![pay(RESERVE), left]).close();
    assert_refused!(leaving.message(), Error::UnspendableOutput);
    let mut taking = scene.plan(vec![pay(RESERVE)]).close();
    taking.fee = Some(FEE);
    assert_refused!(taking.check(), Error::ChangeKeptForClosed);
    let mut emptying = plan.clone();
    emptying.fee = Some(FEE);
    assert_eq!(emptying.change_output().unwrap(), None);
    assert_eq!(emptying.assemble(&()).unwrap().id(), tx.id());

    // The same holds for tokens: a token output that names the account, by its ID or at its
    // address, is moved by nobody once the account is closed. A closing spend that keeps one for
    // the account is refused, and one that sends every token on is built.
    let mut minter = Minter::launch(0x1a);
    let held = minter.mint(0x1b, TokenState::held_by(scene.account.id, 500, Token::EXTENSION));
    let closing = |kept: TokenState| {
        let transfer = Transfer {
            token: Token::reference(),
            inputs: vec![held.clone()],
            outputs: [TokenState::key_held(&ALICE, 300), kept].map(TokenOutput::of).to_vec(),
        };
        scene
            .plan(vec![pay(RESERVE + DEPOSIT - TOKEN_FEE - TokenOutput::SOMPI)])
            .close()
            .transfers(vec![transfer])
    };
    let by_id = TokenState::held_by(scene.account.id, 200, Token::EXTENSION);
    let at_address = TokenState::held_at(scene.account.id, 200, Token::EXTENSION).unwrap();
    for kept in [by_id, at_address] {
        assert_refused!(closing(kept).check(), Error::TokenKeptForClosed);
    }
    let sent = closing(TokenState::key_held(&BOB, 200));
    sent.assemble(&()).unwrap().assert_accepted(&sent.entries());

    let named = plan.clone().change_controller(scene.controller.id);
    named.check().unwrap();
    assert_eq!(named.next_account().unwrap(), Some(scene.account.state));
}

#[test]
fn a_covenant_the_caller_starts_carries_the_id_for_the_place_it_stands() {
    // Shows: a caller may start a covenant of its own in a spend: an output bound to the coin's
    // input under the ID the engine derives from that coin's outpoint and the output, where it
    // stands. The ID depends on that place. Moved by the order of the outputs, the output carries
    // an ID made for another place, and the library refuses the spend before anything is signed.
    // With the ID made for the place the order gives it, the transaction is built and every input
    // passes.
    let scene = scene(0x40);
    let started = |at: u32| {
        let script = ScriptPublicKey::other();
        let id = covenant_id(
            scene.coin.outpoint,
            std::iter::once((at, &TransactionOutput::new(KAS, script.clone()))),
        );
        TransactionOutput {
            value: KAS,
            script_public_key: script,
            covenant: Some(CovenantBinding::new(FIRST_FREE as u16, id)),
        }
    };
    let with = |output: TransactionOutput| {
        scene.plan(vec![pay(5 * KAS), change_at(scene.account.id, 4 * KAS - FEE), output])
    };
    // In the builder's order the new output stands at output 4.
    let laid = with(started(4));
    laid.assemble(&()).unwrap().assert_accepted(&laid.entries());

    // The same output first.
    let first = vec![4, 0, 1, 2, 3];
    let moved = with(started(4)).output_order(first.clone());
    assert_refused!(moved.message(), Error::Engine(_));
    let placed = with(started(0)).output_order(first);
    placed.assemble(&()).unwrap().assert_accepted(&placed.entries());
}

#[test]
fn token_outputs_stand_anywhere_in_the_order_of_their_transfer() {
    // Shows: what the token asks of where its outputs stand. Its leader, the first token input,
    // admits every output under the token's ID and checks the k-th of them, in the order of the
    // outputs, against the k-th next state of its transfer. So the token outputs may stand anywhere
    // among the others, in the order of the transfer. One token input of the account sends 300
    // tokens to a key and keeps 200: five outputs, the two successors, the change and two token
    // outputs. Of their 120 orders, the library builds the 60 that keep the two token outputs in
    // the order of the transfer, and every input passes. It refuses the other 60 before anything is
    // signed. Laid out by hand, each of those is refused by the token's leader.
    let (account, controller) = open_account(0x91);
    let coin = deposit(account.id, 0x93, DEPOSIT);
    let mut minter = Minter::launch(0x94);
    let held = minter.mint(0x95, TokenState::held_by(account.id, 500, Token::EXTENSION));
    let transfer = Transfer {
        token: Token::reference(),
        inputs: vec![held],
        outputs: vec![
            TokenOutput::of(TokenState::key_held(&ALICE, 300)),
            TokenOutput::of(TokenState::held_by(account.id, 200, Token::EXTENSION)),
        ],
    };
    let outputs = vec![change_at(account.id, DEPOSIT - TOKEN_FEE - TokenOutput::SOMPI)];
    let plan = Plan::new(Spend::new(&account, &controller, controller.state))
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
            let tx = ordered.assemble_relayable(&()).unwrap();
            tx.assert_accepted(&entries);
            for builder in [first, second] {
                assert_eq!(
                    tx.outputs[at(builder)].covenant,
                    Some(CovenantBinding::new(leader as u16, minter.token_id))
                );
            }
            kept += 1;
        } else {
            assert_refused!(ordered.message(), Error::TransferOrder);
            // The same transaction with the two token outputs the other way round, built by the
            // library, then exchanged.
            let mut swapped = order.clone();
            swapped.swap(at(first), at(second));
            let other = plan.clone().output_order(swapped);
            let mut tx = other.assemble_relayable(&()).unwrap();
            tx.outputs.swap(at(first), at(second));
            tx.finalize();
            tx.assert_refused_by(&entries, &[leader]);
            refused += 1;
        }
    }
    assert_eq!((kept, refused), (60, 60));
}

/// What the coin of a [`Scene`] holds.
const DEPOSIT: u64 = 10 * KAS;

/// The change of a payment, at the account's address: the second output after the two successors.
const AT_CHANGE: usize = FIRST_FREE + 1;
