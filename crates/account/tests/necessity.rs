//! Each rule of the two scripts is there for a reason, and the tests can
//! tell.
//!
//! The scripts are written opcode by opcode in `src/account.rs` and
//! `src/address.rs`, and each rule is one block of them. Every case takes
//! one block out (`WithoutRule` of kaa-devkit-tests, which leaves `OpNop`
//! in its place), then builds the transactions that rule stops against
//! both. The real scripts must refuse them, and the weakened copy
//! must accept every input of them. The two differ in that one block, so
//! that block is what refuses.
//!
//! Every controller here is an open controller, a test fixture that checks
//! nothing. Nobody signs for an account below: whoever writes a transaction
//! holds no key but the one to their own coins. So each refusal is the
//! account's own or the address's own. Some rules are there for what a
//! controller may rely on. An open controller cannot show that, and those
//! cases say in words what the rule is for.
//!
//! Several cases end in a theft on the weakened copy: an output under the
//! account ID that anybody can spend releases every coin at the address,
//! because the address asks for nothing but an input that carries the ID.
//! The account's rules keep that ID on one output, and that output an
//! account.
//!
//! This runs the script engine locally with covenant rules on. It is not
//! acceptance by a node.

mod common;

use common::*;
use kaa_account::{Account, AccountRule, Address, AddressRule};
use kaa_devkit_argent::{AccountCoin, Coin, Kit, genesis::verify_singleton_genesis};
use kaspa_consensus_core::{
    Hash,
    hashing::covenant_id::covenant_id,
    tx::{CovenantBinding, Transaction, TransactionOutput, UtxoEntry},
};
use kaspa_txscript::{
    opcodes::codes::{Op1, OpDrop, OpNop, OpPushData1},
    pay_to_script_hash_script, pay_to_script_hash_signature_script,
};

// ---------------------------------------------------------------------------
// Weakened copies
// ---------------------------------------------------------------------------

/// A kit whose accounts lack one rule.
fn without(rule: AccountRule) -> Kit<'static> {
    kit().without_rule(rule)
}

/// A kit whose addresses lack one rule.
fn address_without(rule: AddressRule) -> Kit<'static> {
    kit().without_rule(rule)
}

/// What a case hands back: the transaction, what it spends, and the input
/// whose script has to refuse it.
type Attack = (Transaction, Vec<UtxoEntry>, usize);

/// Run `attack` against the real scripts, which must refuse it at the
/// input it names, and against the weakened copy, which must accept every
/// input. The attack builds its whole scene from the kit it is given: a
/// weakened script is another script, with other addresses.
fn admits(weak: &Kit<'static>, attack: impl Fn(&Kit<'static>) -> Attack) {
    let (tx, entries, index) = attack(&kit());
    assert_rejected(&tx, &entries, index);
    let (tx, entries, _) = attack(weak);
    assert_accepted(&tx, &entries);
}

/// The reverse finding: the weakened copy refuses `attack` as the real
/// scripts do, at the same input.
fn still_refuses(weak: &Kit<'static>, attack: impl Fn(&Kit<'static>) -> Attack) {
    let standard = kit();
    for kit in [&standard, weak] {
        let (tx, entries, index) = attack(kit);
        assert_rejected(&tx, &entries, index);
    }
}

/// An output that pays `value` to whoever wrote the transaction.
fn taken(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, other_script())
}

/// The account spent for the last time: it names zero next.
fn closing(account: &AccountCoin) -> Extra {
    Extra { unlock: account.account.close(), coin: account.coin.clone() }
}

/// A script anybody can spend: P2SH of a script that pushes true.
fn loose_script() -> kaspa_consensus_core::tx::ScriptPublicKey {
    pay_to_script_hash_script(&[Op1])
}

/// An output of `value` under the account ID, bound to input `input`, that
/// anybody can spend.
fn loose(id: Hash, value: u64, input: u16) -> TransactionOutput {
    TransactionOutput::with_covenant(value, loose_script(), Some(CovenantBinding::new(input, id)))
}

/// What anybody does with an output under the account ID that runs
/// [`loose_script`]: spends it beside a coin at the account's address,
/// with no account and no controller, and takes both.
fn stolen(
    kit: &Kit<'_>,
    id: Hash,
    tx: &Transaction,
    index: u32,
    coin: Coin,
) -> (Transaction, Vec<UtxoEntry>) {
    let loose = Coin::from_output(tx, index).unwrap();
    assert_eq!(loose.utxo.covenant_id, Some(id));
    let value = loose.utxo.amount + coin.utxo.amount;
    let unlock = pay_to_script_hash_signature_script(vec![Op1], vec![]).unwrap();
    raw(&[Extra { coin: loose, unlock }, Extra::address(kit, id, coin)], &[taken(value - FEE)])
}

// ---------------------------------------------------------------------------
// The address
// ---------------------------------------------------------------------------

#[test]
fn a_coin_at_the_address_leaves_only_beside_its_account() {
    // The coin at the address is spent alone. Its account is not in the
    // transaction, so no controller is, and none is asked.
    admits(&address_without(AddressRule::AccountIsSpent), |kit| {
        let (account, _) = open_account(kit, 0x11);
        let coin = deposit(kit, account.id, 0x12, 5 * KAS);
        let (tx, entries) = raw(&[Extra::address(kit, account.id, coin)], &[taken(5 * KAS - FEE)]);
        (tx, entries, 0)
    });
}

// ---------------------------------------------------------------------------
// The account
// ---------------------------------------------------------------------------

#[test]
fn the_account_follows_only_the_controller_it_names() {
    // The account is spent beside one of its coins and nothing else, and
    // comes back naming a controller of the writer's. The coin sees its
    // account. No controller is in the transaction, so whatever it asks
    // for, it is not asked. This check is the only thing between an
    // account and whoever writes that transaction.
    //
    // Why the controller must stand right after the account, and not just
    // anywhere among the inputs, cannot be shown with an open controller:
    // a policy reads the input right before its own as the account it
    // serves. The tests of kaa-policy-recovery show what that holds.
    admits(&without(AccountRule::ControllerFollowsAccount), |kit| {
        let (account, _) = open_account(kit, 0x21);
        let coin = deposit(kit, account.id, 0x22, 5 * KAS);
        let theirs = open_controller(kit, 0x23);
        let (tx, entries) = raw(
            &[Extra::account(&account, theirs.id), Extra::address(kit, account.id, coin)],
            &[
                account_output(&account, &kit.account(theirs.id).unwrap(), RESERVE, 0),
                taken(5 * KAS - FEE),
            ],
        );
        (tx, entries, 0)
    });
}

#[test]
fn an_account_never_comes_to_name_zero() {
    let weak = without(AccountRule::NextIsNonzero);

    // First, the account is made to name zero. With an open controller
    // anybody tries it. Behind a real one it takes one careless approval.
    // The real script reads zero as a close, and a closed account does not
    // come back.
    let zeroed = |kit: &Kit<'static>| {
        let (account, controller) = open_account(kit, 0x51);
        let (tx, entries) = raw(
            &[account_pushing(&account, naming(Hash::default())), Extra::controller(&controller)],
            &[zero_output(kit, account.id, 0), controller_output(kit, &controller, 1)],
        );
        (account, tx, entries)
    };
    admits(&weak, |kit| {
        let (_, tx, entries) = zeroed(kit);
        (tx, entries, 0)
    });

    // Then, on the weakened copy, where the first transaction passes. Zero
    // is no output, and it is worse than a dead end: zero is what the
    // covenant ID of an input outside every covenant reads as. The account
    // now follows any coin at all. No controller is in this transaction.
    let copy = weak;
    let (account, tx, _) = zeroed(&copy);
    let named_zero = Coin::from_output(&tx, 0).unwrap();
    let coin = deposit(&copy, account.id, 0x52, 5 * KAS);
    let theirs = open_controller(&copy, 0x53);
    let (tx, entries) = raw(
        &[
            zero_pushing(&copy, named_zero, naming(theirs.id)),
            Extra::ordinary(ordinary_coin(0x54, KAS)),
            Extra::address(&copy, account.id, coin),
        ],
        &[
            account_output(&account, &copy.account(theirs.id).unwrap(), RESERVE, 0),
            taken(6 * KAS - FEE),
        ],
    );
    assert_accepted(&tx, &entries);

    // What the rule does not reach, on the real scripts. It guards every
    // spend of an account and cannot guard the start: a script does not run
    // when its output is funded. Anybody can fund an account that names
    // zero, and it follows any coin from its first transaction on. Nobody
    // is robbed by that. Whoever relies on an account checks how it began,
    // and the library cannot even name this one: it refuses an account
    // that names zero.
    let kit = kit();
    assert!(kit.account(Hash::default()).is_err());
    let script = zero_output(&kit, Hash::from_bytes([1; 32]), 0).script_public_key;
    let funded = kit
        .launch_script(
            &funding(0x55, 3, RESERVE + FEE),
            ordinary_unlock(),
            script.clone(),
            RESERVE,
            &[],
        )
        .unwrap();
    let (id, coin) = verify_singleton_genesis(&funded, &script, "account").unwrap();
    let theirs = open_controller(&kit, 0x56);
    let (tx, entries) = raw(
        &[zero_pushing(&kit, coin, naming(theirs.id)), Extra::ordinary(ordinary_coin(0x57, KAS))],
        &[
            TransactionOutput::with_covenant(
                RESERVE,
                kit.account(theirs.id).unwrap().script_public_key(),
                Some(CovenantBinding::new(0, id)),
            ),
            taken(KAS - FEE),
        ],
    );
    assert_accepted(&tx, &entries);
}

#[test]
fn the_controller_named_next_is_32_bytes() {
    // The account's successor pushes the next controller with the opcode
    // its length makes, then holds the account's own code. A length of 97
    // bytes makes `OpNop`, no push, and the next controller's bytes run as
    // code. Here they push filler and drop it, then turn the account's code
    // into data, and the successor is a script anybody can spend. (Another
    // length up to 75 bytes is pushed as data and names no controller: it
    // freezes the account.) A controller would have to check every name it
    // is handed, and a policy that names its next controller from a witness
    // would hand this through. With the rule, the account comes back an
    // account, whatever its controller approves.
    let weak = without(AccountRule::NextIs32Bytes);
    let attack = |kit: &Kit<'static>| {
        let (account, controller) = open_account(kit, 0x31);
        let next = too_long();
        let script = pay_to_script_hash_script(&successor_redeem(&account, &next));
        let pushes = [&[OpPushData1, u8::try_from(next.len()).unwrap()][..], &next[..]].concat();
        let (tx, entries) = raw(
            &[account_pushing(&account, pushes), Extra::controller(&controller)],
            &[
                TransactionOutput::with_covenant(
                    RESERVE,
                    script,
                    Some(CovenantBinding::new(0, account.id)),
                ),
                controller_output(kit, &controller, 1),
            ],
        );
        (account, tx, entries)
    };
    admits(&weak, |kit| {
        let (_, tx, entries) = attack(kit);
        (tx, entries, 0)
    });

    // On the weakened copy, what the successor is: anybody spends it, with
    // an empty witness, beside a coin at the address, and takes both.
    let copy = weak;
    let (account, tx, _) = attack(&copy);
    let coin = deposit(&copy, account.id, 0x32, 5 * KAS);
    let successor = Coin::from_output(&tx, 0).unwrap();
    let unlock =
        pay_to_script_hash_signature_script(successor_redeem(&account, &too_long()), vec![])
            .unwrap();
    let (tx, entries) = raw(
        &[Extra { coin: successor, unlock }, Extra::address(&copy, account.id, coin)],
        &[taken(RESERVE + 5 * KAS - FEE)],
    );
    assert_accepted(&tx, &entries);
}

/// A next controller of 97 bytes for the account's script, whose length
/// makes `OpNop`, so that its bytes run as code: a push of filler, which it
/// drops, then the push of the account's code that follows, as data.
fn too_long() -> Vec<u8> {
    let len = usize::from(OpNop);
    let filler = len - 4;
    let code = u8::try_from(Account::default().code.len()).unwrap();
    [&[OpPushData1, u8::try_from(filler).unwrap()][..], &vec![0x77; filler], &[OpDrop, code]]
        .concat()
}

/// The successor's script when the account named `next`: `next` pushed
/// with the one byte its length makes as a number, as `OpSize` pushes it,
/// then `next` and the account's code.
fn successor_redeem(account: &AccountCoin, next: &[u8]) -> Vec<u8> {
    [&[u8::try_from(next.len()).unwrap()][..], next, &account.account.code].concat()
}

#[test]
fn the_account_comes_back_as_one_output() {
    // A second output under the account ID, beside the successor, that
    // anybody can spend. Each of the two would carry the ID, and the
    // second releases every coin at the address.
    let weak = without(AccountRule::OneSuccessor);
    let attack = |kit: &Kit<'static>| {
        let (account, controller) = open_account(kit, 0x41);
        let (inputs, mut outputs) = honest(kit, &account, &controller, &[], &[]);
        outputs.push(loose(account.id, KAS, 0));
        let mut inputs = inputs;
        inputs.push(Extra::ordinary(ordinary_coin(0x42, KAS + FEE)));
        let (tx, entries) = raw(&inputs, &outputs);
        (account, tx, entries)
    };
    admits(&weak, |kit| {
        let (_, tx, entries) = attack(kit);
        (tx, entries, 0)
    });
    let copy = &weak;
    let (account, tx, _) = attack(copy);
    let coin = deposit(copy, account.id, 0x43, 5 * KAS);
    let (tx, entries) = stolen(copy, account.id, &tx, 2, coin);
    assert_accepted(&tx, &entries);

    // No output under the ID at all is refused without the rule as well:
    // the script reads the first output the account authorizes, and there
    // is none. An account that ends this way would leave its coins where
    // they are for good. Ending is what a close is for.
    still_refuses(&weak, |kit| {
        let (account, controller) = open_account(kit, 0x44);
        let (inputs, mut outputs) = honest(kit, &account, &controller, &[], &[]);
        outputs[0].covenant = None;
        let (tx, entries) = raw(&inputs, &outputs);
        (tx, entries, 0)
    });
}

#[test]
fn the_account_keeps_its_value() {
    let weak = without(AccountRule::ValueIsKept);

    // The reserve is drained to one sompi, and whoever writes the
    // transaction takes the rest. With an open controller the reserve is
    // anybody's in any case, so this shows the rule and not a theft. What
    // it is for: the account keeps its own reserve, whatever its controller
    // signs or leaves unsigned, and whoever assembles a transaction cannot
    // shave it.
    admits(&weak, |kit| {
        let (account, controller) = open_account(kit, 0x61);
        let (inputs, mut outputs) =
            honest(kit, &account, &controller, &[], &[taken(RESERVE - 1 - FEE)]);
        outputs[0].value = 1;
        let (tx, entries) = raw(&inputs, &outputs);
        (tx, entries, 0)
    });

    // The other direction: a coin's value is folded into the account
    // output. An account's funds are its coins. The account output holds
    // the reserve it was opened with, and the rule keeps it there.
    admits(&weak, |kit| {
        let (account, controller) = open_account(kit, 0x62);
        let coin = deposit(kit, account.id, 0x63, 5 * KAS);
        let (inputs, mut outputs) =
            honest(kit, &account, &controller, std::slice::from_ref(&coin), &[]);
        outputs[0].value = RESERVE + 5 * KAS - FEE;
        let (tx, entries) = raw(&inputs, &outputs);
        (tx, entries, 0)
    });
}

#[test]
fn the_account_comes_back_as_an_account() {
    // The one output under the ID holds a script anybody can spend, not
    // the account's. On the weakened copy anybody then takes the coins at
    // the address with it.
    let weak = without(AccountRule::SuccessorNamesNext);
    let attack = |kit: &Kit<'static>| {
        let (account, controller) = open_account(kit, 0x71);
        let (inputs, mut outputs) = honest(kit, &account, &controller, &[], &[]);
        outputs[0] = loose(account.id, RESERVE, 0);
        let (tx, entries) = raw(&inputs, &outputs);
        (account, tx, entries)
    };
    admits(&weak, |kit| {
        let (_, tx, entries) = attack(kit);
        (tx, entries, 0)
    });
    let copy = weak;
    let (account, tx, _) = attack(&copy);
    let coin = deposit(&copy, account.id, 0x72, 5 * KAS);
    let (tx, entries) = stolen(&copy, account.id, &tx, 0, coin);
    assert_accepted(&tx, &entries);

    // Nor does another account's script do, one that names another
    // controller and fits every other rule: the witness says which
    // controller comes next, and the successor names exactly that one.
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x73);
    let theirs = open_controller(&kit, 0x74);
    let (inputs, mut outputs) = honest(&kit, &account, &controller, &[], &[]);
    outputs[0] = account_output(&account, &kit.account(theirs.id).unwrap(), RESERVE, 0);
    let (tx, entries) = raw(&inputs, &outputs);
    assert_rejected(&tx, &entries, 0);
}

#[test]
fn a_closed_account_does_not_come_back() {
    // The witness names zero, so the account closes, and yet an output
    // under its ID comes out of it, one that anybody can spend. On the
    // weakened copy anybody then takes the coins at the address with it.
    let weak = without(AccountRule::NoSuccessor);
    let attack = |kit: &Kit<'static>| {
        let (account, controller) = open_account(kit, 0x81);
        let (tx, entries) = raw(
            &[closing(&account), Extra::controller(&controller)],
            &[loose(account.id, RESERVE, 0), controller_output(kit, &controller, 1)],
        );
        (account, tx, entries)
    };
    admits(&weak, |kit| {
        let (_, tx, entries) = attack(kit);
        (tx, entries, 0)
    });
    let copy = weak;
    let (account, tx, _) = attack(&copy);
    let coin = deposit(&copy, account.id, 0x82, 5 * KAS);
    let (tx, entries) = stolen(&copy, account.id, &tx, 0, coin);
    assert_accepted(&tx, &entries);
}

// ---------------------------------------------------------------------------
// Closing, as shipped
// ---------------------------------------------------------------------------

#[test]
fn a_close_takes_the_account_and_its_coins_once_and_for_good() {
    // Beside its controller the account closes. Its reserve and the coin at
    // its address go wherever the transaction sends them, and no output
    // carries its ID afterwards. Zero reads as false in either form the
    // witness can push it: empty, as `close` pushes it, or as 32 zero
    // bytes, as `update_controller` pushes it when it names zero. A coin paid to the
    // address afterwards is released by nothing: no input carries the ID.
    let kit = kit();
    for close in [true, false] {
        let (account, controller) = open_account(&kit, 0x91);
        let coin = deposit(&kit, account.id, 0x92, 5 * KAS);
        let mut spent = account.account;
        let unlock = if close { spent.close() } else { spent.update_controller(Hash::default()) };
        let (tx, entries) = raw(
            &[
                Extra { unlock, coin: account.coin.clone() },
                Extra::controller(&controller),
                Extra::address(&kit, account.id, coin),
            ],
            &[controller_output(&kit, &controller, 1), taken(RESERVE + 5 * KAS - FEE)],
        );
        assert_accepted(&tx, &entries);
        assert!(!tx.outputs.iter().any(|output| {
            output.covenant.is_some_and(|binding| binding.covenant_id == account.id)
        }));
        account.check_closed(&tx, &entries, 0).unwrap();

        let late = deposit(&kit, account.id, 0x93, 5 * KAS);
        let (tx, entries) = raw(&[Extra::address(&kit, account.id, late)], &[taken(5 * KAS - FEE)]);
        assert_rejected(&tx, &entries, 0);
    }

    // Without its controller right after it, it does not close.
    let (account, _) = open_account(&kit, 0x94);
    let (tx, entries) = raw(
        &[closing(&account), Extra::ordinary(ordinary_coin(0x95, KAS))],
        &[taken(RESERVE + KAS - FEE)],
    );
    assert_rejected(&tx, &entries, 0);
}

#[test]
fn a_copy_of_the_account_outside_every_covenant_is_only_swept_by_its_controller() {
    // Anybody can pay to the account's script in an output that belongs to
    // no covenant. Such a coin is no account: no coin at the address sees
    // it. It never comes back as one either. It authorizes no output that
    // the script engine counts, and the account asks for exactly one.
    //
    // The coin gets every chance here: it is input 0, the controller it
    // names is right after it, and output 0 holds its script and its
    // value.
    let orphan = |kit: &Kit<'static>| {
        let (account, controller) = open_account(kit, 0xa1);
        let coin = Coin {
            outpoint: ordinary_coin(0xa2, 0).outpoint,
            utxo: UtxoEntry::new(
                RESERVE,
                account.coin.utxo.script_public_key.clone(),
                0,
                false,
                None,
            ),
        };
        (AccountCoin { coin, ..account }, controller)
    };
    let kit = kit();

    // Output 0 belongs to no covenant either.
    let (copy, controller) = orphan(&kit);
    let (inputs, mut outputs) = honest(&kit, &copy, &controller, &[], &[]);
    outputs[0].covenant = None;
    let (tx, entries) = raw(&inputs, &outputs);
    assert_passes(&tx, &entries, 1);
    assert_rejected(&tx, &entries, 0);

    // Output 0 starts a lineage of its own, authorized by the coin. The
    // binding is a valid one, and the controller beside it passes. The
    // engine does not count the first output of a lineage as authorized
    // the way a successor is.
    let started = covenant_id(copy.coin.outpoint, std::iter::once((0, &outputs[0])));
    outputs[0].covenant = Some(CovenantBinding::new(0, started));
    let (tx, entries) = raw(&inputs, &outputs);
    assert_passes(&tx, &entries, 1);
    assert_rejected(&tx, &entries, 0);

    // What it does pass is a close, which authorizes nothing: the
    // controller it names sweeps it, as it closes an account. Without that
    // controller right after it, nobody does.
    let (tx, entries) = raw(
        &[closing(&copy), Extra::controller(&controller)],
        &[taken(RESERVE - FEE), controller_output(&kit, &controller, 1)],
    );
    assert_accepted(&tx, &entries);
    let (tx, entries) = raw(
        &[closing(&copy), Extra::ordinary(ordinary_coin(0xa3, KAS))],
        &[taken(RESERVE + KAS - FEE)],
    );
    assert_rejected(&tx, &entries, 0);
}

#[test]
fn every_rule_is_a_block_of_its_own() {
    // Each rule taken out leaves another script: no rule is empty, and no
    // two share a byte.
    use AccountRule::*;
    let rules = [
        ControllerFollowsAccount,
        NextIsNonzero,
        NextIs32Bytes,
        NoSuccessor,
        OneSuccessor,
        ValueIsKept,
        SuccessorNamesNext,
    ];
    let id = Hash::from_bytes([0x55; 32]);
    let standard = Account::new(id);
    let mut seen = vec![standard];
    for (at, rule) in rules.into_iter().enumerate() {
        let block = rule.block();
        assert!(!block.is_empty(), "{rule:?}");
        for other in &rules[..at] {
            let taken = other.block();
            assert!(block.end <= taken.start || taken.end <= block.start, "{rule:?} and {other:?}");
        }
        let weak = standard.without_rule(rule);
        assert!(!weak.is_standard() && !seen.contains(&weak), "{rule:?}");
        seen.push(weak);
    }
    let standard = Address::new(id);
    let weak = standard.without_rule(AddressRule::AccountIsSpent);
    assert!(!weak.is_standard() && weak != standard);
}
