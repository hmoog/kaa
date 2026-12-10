//! The closed policy refuses to be spent, and so whatever names it is
//! closed for good.
//!
//! A test can show refused transactions. That every transaction is
//! refused is an argument from the source, `contracts/policy.ag`: see
//! `README.md`. Where a policy names a closed policy for one of its paths,
//! that path is closed: the tests of a recovery policy that does so are in
//! kaa-policy-recovery.
//!
//! Every result is an execution in Rusty Kaspa's script engine with
//! covenant rules on. That is not acceptance by a node. Nothing is
//! submitted anywhere.

mod common;

use common::*;
use kaa_account::AccountState;
use kaa_policy_closed::{Closed, ClosedState, Controller};
use kaspa_consensus_core::Hash;

#[test]
fn the_closed_policy_is_one_output_and_refuses_to_be_spent() {
    // Shows: the closed policy's opening is checked like every other, and
    // its script refuses the only witness it has, with its successor in
    // place and without. It holds no state, so two closed policies are
    // one script under two covenant IDs.
    let kit = kit();
    let state = ClosedState {};
    let opening = Closed::genesis(&kit, &funding(0x71, 4, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
    let closed = Closed::verify_genesis(&opening, &kit, &state).unwrap();
    closed.check(&kit).unwrap();
    // An opening of another script is no opening of a closed policy.
    let (account_opening, _) = open_account_naming(&kit, 0x41, closed.id);
    assert!(Closed::verify_genesis(&account_opening, &kit, &state).is_err());
    // Another closed policy is the same script under another covenant ID.
    let (_, other) = open_closed(&kit, 0x72);
    assert_eq!(other.coin.utxo.script_public_key, closed.coin.utxo.script_public_key);
    assert_ne!(other.id, closed.id);

    // It comes back as it was, and a coin of whoever builds this pays the
    // fee. Every rule the compiler writes for a successor is met. The
    // closed policy refuses.
    let (tx, entries) = paired(vec![payer(), (Extra::closed(&kit, &closed), closed_output(&closed, 1))]);
    assert_refused_by(&tx, &entries, &[1]);

    // It is no better at leaving: alone, to an ordinary output.
    let (tx, entries) = raw(&[Extra::closed(&kit, &closed)], &[pay(RESERVE - FEE)]);
    assert_rejected(&tx, &entries, 0);
}

#[test]
fn an_account_that_names_the_closed_policy_never_moves_again() {
    // Shows: an account that names a closed policy as its controller is
    // spent only beside it, and the closed policy refuses there. A payment
    // of the coin at the account's address and a move of the account to
    // another controller each pass every input but the closed policy.
    // Without the closed policy right after it, the account refuses.
    let kit = kit();
    let (_, closed) = open_closed(&kit, 0x71);
    let (_, account) = open_account_naming(&kit, 0x41, closed.id);
    closed.check_named_by(&kit, &account).unwrap();
    let coin = deposit(&kit, account.id, 0x51, 10 * KAS);

    let elsewhere = AccountState::naming(Hash::from_bytes([0x5a; 32]));
    for next in [account.state, elsewhere] {
        let (tx, entries) = paired(vec![
            (Extra::account(&kit, &account, next.controller), account_output(&kit, &account, &next, 0)),
            (Extra::closed(&kit, &closed), closed_output(&closed, 1)),
            (Extra::address(&kit, account.id, coin.clone()), pay(coin.utxo.amount - FEE)),
        ]);
        assert_refused_by(&tx, &entries, &[1]);
    }

    // Without the closed policy the account has nothing right after it
    // but the coin, and refuses.
    let (tx, entries) = paired(vec![
        (Extra::account(&kit, &account, elsewhere.controller), account_output(&kit, &account, &elsewhere, 0)),
        (Extra::address(&kit, account.id, coin.clone()), pay(coin.utxo.amount - FEE)),
    ]);
    assert_refused_by(&tx, &entries, &[0]);
}

#[test]
fn a_closed_policy_is_stored_and_read_back_as_it_was() {
    // Shows: the empty state goes through serde like any other. A closed
    // policy is stored and read back as it was, its state is stored as an
    // empty object, and a state with a field, such as the tag an earlier
    // version of the closed policy held, is refused.
    let (_, closed) = open_closed(&kit(), 0x71);
    let stored = serde_json::to_string(&closed).unwrap();
    assert_eq!(serde_json::from_str::<Closed>(&stored).unwrap(), closed);
    assert_eq!(serde_json::to_string(&closed.state).unwrap(), "{}");
    assert_eq!(serde_json::from_str::<ClosedState>("{}").unwrap(), ClosedState {});
    let tagged = format!("{{\"tag\":{:?}}}", [0x71u8; 32]);
    assert!(serde_json::from_str::<ClosedState>(&tagged).is_err());
}
