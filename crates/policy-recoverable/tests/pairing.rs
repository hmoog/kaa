//! The account and the controller it names stand together: attempts to
//! break it.
//!
//! The account stands at any input, puts its successor at the output of
//! its own index and asks for the controller it names at the input right
//! after it. On its spend path a recoverable policy requires that the input
//! right before it comes back with the script it had. So the input that a
//! recoverable policy holds in place is the account that names it, whenever
//! that account is in the transaction: the account must stand right before
//! its controller, and a controller is one output, so at most one account
//! names it there.
//!
//! The tests below lay out the inputs of a payment and of the repairs of a
//! three-level chain in every order, run every input, and compare which
//! inputs refuse with what the two rules say. They also show what the
//! rules do not do: a lower level on its spend path does not hold the
//! account, so a repair through a lower level moves the account in the
//! same transaction. One key chain that two recoverable policies name for
//! spending spends from both accounts in one transaction, and one that a
//! second controller names for recovery moves the second account in a
//! payment of the first. The signing library builds either only when the
//! caller names both accounts.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant
//! rules on. It is not acceptance by a node. Every key is a public test
//! value.

mod common;
mod keys;

use common::*;
use kaa_account::{Account, AccountState, Beside, Coin, Policy};
use kaa_policy_recoverable::{Kit, Recoverable, RecoverableState};
use kaa_sigscheme_ots::Spend;
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};
use keys::{Keys, Kits, agreeing, paid_out, repaired};

// ---------------------------------------------------------------------------
// Every order, and what the rules say about it
// ---------------------------------------------------------------------------

/// What an input of a sweep is, as far as the two rules care.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// The account, coming back naming another controller if `moved`.
    Account { moved: bool },
    /// The controller the account names: on its spend path, coming back
    /// as it was, or on its recovery path, coming back changed.
    First { spending: bool },
    /// A lower level on its spend path, coming back as it was.
    Agreeing,
    /// A lower level on its recovery path, coming back changed.
    Repaired,
    /// An input that comes back with the script it had and asks for
    /// nothing the transaction lacks: a fixture, a coin and its change,
    /// a coin and its change at the account's address.
    Same,
    /// An input that comes back with another script and asks for nothing
    /// the transaction lacks: a key chain's controller, whose guard moves
    /// on, or a coin paid out.
    Changed,
}

impl Kind {
    /// Whether the output at this input's index holds the input's script.
    fn comes_back_as_it_was(self) -> bool {
        match self {
            Kind::Account { moved } => !moved,
            Kind::First { spending } => spending,
            Kind::Agreeing | Kind::Same => true,
            Kind::Repaired | Kind::Changed => false,
        }
    }

    /// Whether this is a recoverable policy on its spend path.
    fn spending(self) -> bool {
        matches!(self, Kind::First { spending: true } | Kind::Agreeing)
    }
}

/// The inputs of a transaction laid out in `order` that refuse it, by the
/// two rules: the account refuses unless the controller it names stands
/// right after it, and a recoverable policy on its spend path refuses
/// unless it stands at input 0 or the input right before it comes back
/// as it was. Every other input passes.
fn predicted(order: &[Kind]) -> Vec<usize> {
    let refuses = |at: usize, kind: Kind| match kind {
        Kind::Account { .. } => !matches!(order.get(at + 1), Some(Kind::First { .. })),
        kind if kind.spending() => at > 0 && !order[at - 1].comes_back_as_it_was(),
        _ => false,
    };
    order.iter().enumerate().filter(|(at, kind)| refuses(*at, **kind)).map(|(at, _)| at).collect()
}

/// The inputs whose own scripts refuse `tx`. Each refusal must be a
/// failed rule of that script, not a malformed transaction.
fn refusing(tx: &Transaction, entries: &[UtxoEntry]) -> Vec<usize> {
    assert_well_bound(tx, entries);
    let refusing: Vec<usize> = (0..entries.len()).filter(|index| run(tx, entries, *index).is_err()).collect();
    for index in &refusing {
        assert_rejected(tx, entries, *index);
    }
    refusing
}

/// Every order of `n` things.
fn orders(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    let mut all = vec![];
    for shorter in orders(n - 1) {
        for at in 0..=shorter.len() {
            let mut order = shorter.clone();
            order.insert(at, n - 1);
            all.push(order);
        }
    }
    all
}

/// What a sweep found: how many orders every input passes.
#[derive(Debug, Default, PartialEq, Eq)]
struct Tally {
    orders: usize,
    accepted: usize,
}

/// Lay out the parts of `kinds` in every order, the account as it was and
/// moved. `part(which, at, moved)` is part `which` at input `at`, with its
/// successor at output `at`. `sign` writes whatever witness needs the
/// finished transaction, given where each part stands. Every input runs,
/// and the inputs that refuse must be the ones [`predicted`] names.
/// Returns the tally with the account as it was and with the account
/// moved.
fn sweep(
    kinds: &[Kind],
    part: impl Fn(usize, usize, bool) -> (Extra, TransactionOutput),
    sign: impl Fn(&mut Transaction, &[UtxoEntry], &[usize]),
) -> [Tally; 2] {
    let mut tallies = [Tally::default(), Tally::default()];
    for (moved, tally) in [false, true].into_iter().zip(tallies.iter_mut()) {
        for order in orders(kinds.len()) {
            let mut place = vec![0; kinds.len()];
            for (at, which) in order.iter().enumerate() {
                place[*which] = at;
            }
            let (mut tx, entries) =
                Layout::paired(order.iter().enumerate().map(|(at, which)| part(*which, at, moved)).collect()).build();
            sign(&mut tx, &entries, &place);
            let laid: Vec<Kind> = order
                .iter()
                .map(|which| match kinds[*which] {
                    Kind::Account { .. } => Kind::Account { moved },
                    kind => kind,
                })
                .collect();
            let refused = refusing(&tx, &entries);
            assert_eq!(refused, predicted(&laid), "inputs in the order {laid:?}");
            tally.orders += 1;
            tally.accepted += usize::from(refused.is_empty());
        }
    }
    tallies
}

/// The account's input, and its successor at output `at`: as it is, or
/// naming `elsewhere`.
fn account_at(kit: &Kit<'_>, account: &Account, elsewhere: Hash, at: usize, moved: bool) -> (Extra, TransactionOutput) {
    let state = if moved { AccountState::naming(elsewhere) } else { account.state };
    (Extra::account(kit, account, state.controller), back(&account.coin, Account::script(kit, &state).unwrap(), account.id, at))
}

/// The coin at the account's address, and its value less the fee back at
/// the account's address.
fn coin_back(kit: &Kit<'_>, account: &Account, coin: &Coin) -> (Extra, TransactionOutput) {
    let change = TransactionOutput::new(coin.utxo.amount - FEE, kit.address_script(account.id).unwrap());
    (Extra::address(kit, account.id, coin.clone()), change)
}

// ---------------------------------------------------------------------------
// Three levels with a key chain at each
// ---------------------------------------------------------------------------

/// One level of a chain: a key chain, and the recoverable policy that names
/// it for spending and the level below for recovery.
struct Level {
    keys: Keys,
    controller: Recoverable,
}

/// An account behind three levels with a key chain at each. The last
/// level names the placeholder for recovery. The account holds one coin of
/// 10 KAS. `theirs` is a key chain nobody names: where a thief would move
/// the account.
struct Chained {
    kits: Kits,
    first: Level,
    second: Level,
    third: Level,
    account: Account,
    coin: Coin,
    theirs: Keys,
}

fn chained(tag: u8) -> Chained {
    let kits = keys::kits();
    let level = |tag: u8, below: Hash| {
        let keys = Keys::open(&kits, tag);
        let controller = keys::recoverable(&kits, tag, keys.id(), below);
        Level { keys, controller }
    };
    let placeholder = open_placeholder(&kits.rec, tag);
    let third = level(tag + 0x20, placeholder.id);
    let second = level(tag + 0x10, third.controller.id);
    let first = level(tag, second.controller.id);
    let account = open_account_naming(&kits.rec, tag, first.controller.id);
    let coin = deposit(&kits.rec, account.id, tag, 10 * KAS);
    let theirs = Keys::open(&kits, tag + 0x30);
    Chained { kits, first, second, third, account, coin, theirs }
}

impl Chained {
    /// `level` on its spend path at input `at`.
    fn agreeing(&self, level: &Level, at: usize) -> (Extra, TransactionOutput) {
        let kit = &self.kits.rec;
        (Extra::spending(kit, &level.controller), recoverable_output(kit, &level.controller, &level.controller.state, at))
    }

    /// `level` on its recovery path at input `at`, coming back naming
    /// `theirs` for spending and its old recovery controller.
    fn taken(&self, level: &Level, at: usize) -> (Extra, TransactionOutput) {
        let kit = &self.kits.rec;
        let next = RecoverableState { spend: self.theirs.id(), ..level.controller.state };
        (Extra::recovering(kit, &level.controller, &next), recoverable_output(kit, &level.controller, &next, at))
    }

    fn account_at(&self, at: usize, moved: bool) -> (Extra, TransactionOutput) {
        account_at(&self.kits.rec, &self.account, self.theirs.id(), at, moved)
    }
}

#[test]
fn wherever_the_inputs_of_a_payment_stand_the_key_chain_that_spends_does_not_move_the_account() {
    // The account, the first level on its spend path, its key chain, a
    // coin that pays the fee and comes back as change to its own script,
    // and the coin paid out in full. 120 orders, with the account as it was
    // and moved to a key chain of the thief's. The key chain signs exactly
    // each transaction, for the account where it stands. In every order the
    // account and the controller do not stand together, or they do and the
    // controller holds the account in place.
    let scene = chained(0x10);
    let kits = &scene.kits;
    let kinds = [Kind::Account { moved: false }, Kind::First { spending: true }, Kind::Changed, Kind::Same, Kind::Changed];
    let part = |which: usize, at: usize, moved: bool| match which {
        0 => scene.account_at(at, moved),
        1 => scene.agreeing(&scene.first, at),
        2 => scene.first.keys.by_hand(kits, at),
        3 => payer(),
        _ => (Extra::address(&kits.rec, scene.account.id, scene.coin.clone()), pay(10 * KAS - FEE)),
    };
    let sign = |tx: &mut Transaction, entries: &[UtxoEntry], place: &[usize]| {
        scene.first.keys.sign_exactly(kits, tx, entries, place[2], place[0]);
    };
    let [kept, moved] = sweep(&kinds, part, sign);
    // The account and the controller as one block among four: 24 orders.
    assert_eq!(kept, Tally { orders: 120, accepted: 24 });
    assert_eq!(moved, Tally { orders: 120, accepted: 0 });
}

#[test]
fn wherever_the_inputs_of_a_repair_by_the_second_level_stand_the_two_rules_decide() {
    // The account, the first level on its recovery path coming back
    // naming the thief's key chain for spending, the second level on its
    // spend path, its key chain, and the coin with its change back at the
    // account's address. 120 orders, with the account as it was and moved,
    // each signed exactly by the second level's key chain.
    //
    // The second level never holds the account: the account stands right
    // before the first level. So the account moves in the same
    // transaction, in every order in which it passes as it was. The
    // second level passes at input 0 and right behind the coin's change or
    // the account as it was. It refuses behind the first level, the key
    // chain and the moved account, whose scripts change.
    let scene = chained(0x20);
    let kits = &scene.kits;
    let kinds = [Kind::Account { moved: false }, Kind::First { spending: false }, Kind::Agreeing, Kind::Changed, Kind::Same];
    let part = |which: usize, at: usize, moved: bool| match which {
        0 => scene.account_at(at, moved),
        1 => scene.taken(&scene.first, at),
        2 => scene.agreeing(&scene.second, at),
        3 => scene.second.keys.by_hand(kits, at),
        _ => coin_back(&kits.rec, &scene.account, &scene.coin),
    };
    let sign = |tx: &mut Transaction, entries: &[UtxoEntry], place: &[usize]| {
        scene.second.keys.sign_exactly(kits, tx, entries, place[3], place[0]);
    };
    let [kept, moved] = sweep(&kinds, part, sign);
    assert_eq!(kept, moved);
    assert_eq!(moved, Tally { orders: 120, accepted: 12 });
}

#[test]
fn wherever_the_inputs_of_a_repair_by_the_third_level_stand_the_two_rules_decide() {
    // The account, the first and the second level on their recovery
    // paths, each coming back naming the thief's key chain for spending,
    // the third level on its spend path, its key chain, and the coin with
    // its change back at the account's address. 720 orders, with the
    // account as it was and moved, each signed exactly by the third level's
    // key chain. The account moves in one transaction here too.
    let scene = chained(0x30);
    let kits = &scene.kits;
    let kinds =
        [Kind::Account { moved: false }, Kind::First { spending: false }, Kind::Repaired, Kind::Agreeing, Kind::Changed, Kind::Same];
    let part = |which: usize, at: usize, moved: bool| match which {
        0 => scene.account_at(at, moved),
        1 => scene.taken(&scene.first, at),
        2 => scene.taken(&scene.second, at),
        3 => scene.agreeing(&scene.third, at),
        4 => scene.third.keys.by_hand(kits, at),
        _ => coin_back(&kits.rec, &scene.account, &scene.coin),
    };
    let sign = |tx: &mut Transaction, entries: &[UtxoEntry], place: &[usize]| {
        scene.third.keys.sign_exactly(kits, tx, entries, place[4], place[0]);
    };
    let [kept, moved] = sweep(&kinds, part, sign);
    assert_eq!(kept, moved);
    assert_eq!(moved, Tally { orders: 720, accepted: 48 });
}

#[test]
fn a_level_on_its_spend_path_keeps_itself_wherever_it_stands() {
    // A level needs nothing from the level below it. On its recovery path
    // it is meant to change, and on its spend path it keeps itself by its
    // own rules. Here the first level takes its spend path and comes back
    // holding the thief's key chain for spending, beside the second level
    // on its spend path and both key chains, which sign exactly. At every
    // place the first level refuses, and only for itself.
    let scene = chained(0x40);
    let kits = &scene.kits;
    let kit = &kits.rec;
    let changed = RecoverableState { spend: scene.theirs.id(), ..scene.first.controller.state };
    for at in 0..4 {
        let mut pairs =
            vec![scene.agreeing(&scene.second, 0), scene.first.keys.by_hand(kits, 1), scene.second.keys.by_hand(kits, 2), payer()];
        pairs.insert(
            at,
            (Extra::spending(kit, &scene.first.controller), recoverable_output(kit, &scene.first.controller, &changed, at)),
        );
        // Each part's successor stands at the output of its new index.
        let mut layout = Layout::paired(pairs);
        for (index, output) in layout.outputs.iter_mut().enumerate() {
            if let Some(covenant) = output.covenant.as_mut() {
                covenant.authorizing_input = index as u16;
            }
        }
        let (mut tx, entries) = layout.build();
        let place = |id: Hash| entries.iter().position(|entry| entry.covenant_id == Some(id)).unwrap();
        let at_first_keys = place(scene.first.keys.id());
        let at_second_keys = place(scene.second.keys.id());
        scene.first.keys.sign_exactly(kits, &mut tx, &entries, at_first_keys, place(scene.first.controller.id));
        scene.second.keys.sign_exactly(kits, &mut tx, &entries, at_second_keys, place(scene.first.controller.id));
        let mut expected = vec![at];
        // Right after the first level, the second level holds it too.
        let second = place(scene.second.controller.id);
        if second == at + 1 {
            expected.push(second);
        }
        assert_eq!(refusing(&tx, &entries), expected, "the first level at input {at}");
    }
}

// ---------------------------------------------------------------------------
// One key chain behind two recoverable policies
// ---------------------------------------------------------------------------

/// `account` handed to a signing library as a policy, coming back holding
/// `next`: what a caller who does not name the account would do to put
/// it in a transaction.
fn as_policy(kit: &Kit<'_>, account: &Account, next: &AccountState) -> Policy {
    Policy {
        id: account.id,
        coin: account.coin.clone(),
        unlock: Account::unlock(kit, &account.state, next.controller).unwrap(),
        script: Account::script(kit, next).unwrap(),
        holds_input_before: false,
        asks_for: None,
        names: vec![],
    }
}

/// The refusal of `plan`'s signing library, as text.
fn refusal(kits: &Kits, plan: &Spend) -> String {
    plan.message(&kits.ots).unwrap_err().to_string()
}

#[test]
fn one_key_chain_named_by_two_controllers_spends_from_both_accounts_in_one_transaction() {
    // Two accounts, each behind a recoverable policy of its own, and both
    // controllers name one key chain for spending. Each account stands
    // right before its own controller, and each controller holds its own
    // account in place. The key chain signs once, for the first account,
    // and the signature covers the whole transaction. Both coins leave.
    let kits = keys::kits();
    let spending = Keys::open(&kits, 0x50);
    let rescue = Keys::open(&kits, 0x58);
    let first_controller = keys::recoverable(&kits, 0x50, spending.id(), rescue.id());
    let second_controller = keys::recoverable(&kits, 0x51, spending.id(), rescue.id());
    let first = open_account_naming(&kits.rec, 0x50, first_controller.id);
    let second = open_account_naming(&kits.rec, 0x51, second_controller.id);
    let first_coin = deposit(&kits.rec, first.id, 0x50, 10 * KAS);
    let second_coin = deposit(&kits.rec, second.id, 0x51, 10 * KAS);
    let kit = &kits.rec;
    let agreeing = |controller: &Recoverable, at: usize| {
        (Extra::spending(kit, controller), recoverable_output(kit, controller, &controller.state, at))
    };
    let both = |second_state: &AccountState| {
        Layout::paired(vec![
            account_at(kit, &first, first.id, 0, false),
            agreeing(&first_controller, 1),
            (
                Extra::account(kit, &second, second_state.controller),
                back(&second.coin, Account::script(kit, second_state).unwrap(), second.id, 2),
            ),
            agreeing(&second_controller, 3),
            spending.by_hand(&kits, 4),
            (Extra::address(kit, first.id, first_coin.clone()), pay(10 * KAS - FEE)),
            (Extra::address(kit, second.id, second_coin.clone()), pay(10 * KAS - FEE)),
        ])
        .build()
    };
    let (mut tx, entries) = both(&second.state);
    spending.sign_exactly(&kits, &mut tx, &entries, 4, 0);
    assert_accepted(&tx, &entries);

    // The second account does not move under that signature: its own
    // controller holds it.
    let (mut tx, entries) = both(&AccountState::naming(rescue.id()));
    spending.sign_exactly(&kits, &mut tx, &entries, 4, 0);
    assert_refused_by(&tx, &entries, &[3]);

    // The signing library builds it only when the caller names both
    // accounts. Asked to pay from the first account through both
    // controllers, it refuses: the second controller is on no way from an
    // account of the spend to the key chain. The second account handed
    // over as a policy is an account the spend does not name.
    let first_path = vec![keys::agreeing(&kits, &first_controller), keys::agreeing(&kits, &second_controller)];
    let plan = spending.plan(&first, first_path, vec![first_coin], vec![paid_out(20 * KAS - FEE)]);
    assert_eq!(refusal(&kits, &plan), "the policy at input 2 is on no account's way to the signing controller");
    let smuggled =
        Spend { path: vec![plan.path[0].clone(), as_policy(kit, &second, &second.state), plan.path[1].clone()], ..plan.clone() };
    assert_eq!(refusal(&kits, &smuggled), "input 2 is an account, and the spend does not name it");
    // Named, the second account stands right before its own controller,
    // as above, and both coins leave under one signature.
    let named = Spend { beside: vec![Beside::new(second.clone()).coins(vec![second_coin])], ..plan };
    assert_eq!(
        (named.account_index(), named.policy_indexes(), named.beside_indexes(), named.signer_index()),
        (0, vec![1, 3], vec![2], 4)
    );
    let (tx, entries) = spending.signed(&kits, &named);
    assert_accepted(&tx, &entries);
    assert_eq!(named.beside_successors(&tx).unwrap()[0].state, second.state);
}

#[test]
fn a_key_chain_named_for_recovery_by_a_second_controller_moves_the_second_account_in_a_payment_of_the_first() {
    // One key chain is named for spending by the first account's
    // controller and for recovery by the second account's. One signature
    // pays from the first account and moves the second account to a key
    // chain of the signer's choosing, in the same transaction: each
    // account stands right before its own controller, the first
    // controller holds the first account, and the second controller, on
    // its recovery path, holds nothing. That is what a key chain named
    // for recovery is: a master key for every controller that names it.
    let kits = keys::kits();
    let kit = &kits.rec;
    let shared = Keys::open(&kits, 0x60);
    let (rescue, other, theirs) = (Keys::open(&kits, 0x61), Keys::open(&kits, 0x62), Keys::open(&kits, 0x63));
    let first_controller = keys::recoverable(&kits, 0x60, shared.id(), rescue.id());
    let second_controller = keys::recoverable(&kits, 0x61, other.id(), shared.id());
    let first = open_account_naming(kit, 0x60, first_controller.id);
    let second = open_account_naming(kit, 0x61, second_controller.id);
    let coin = deposit(kit, first.id, 0x60, 10 * KAS);
    let (mut tx, entries) = Layout::paired(vec![
        account_at(kit, &first, first.id, 0, false),
        (Extra::spending(kit, &first_controller), recoverable_output(kit, &first_controller, &first_controller.state, 1)),
        account_at(kit, &second, theirs.id(), 2, true),
        (
            Extra::recovering(kit, &second_controller, &second_controller.state),
            recoverable_output(kit, &second_controller, &second_controller.state, 3),
        ),
        shared.by_hand(&kits, 4),
        (Extra::address(kit, first.id, coin.clone()), pay(10 * KAS - FEE)),
    ])
    .build();
    shared.sign_exactly(&kits, &mut tx, &entries, 4, 0);
    assert_accepted(&tx, &entries);
    let moved = second.successor(&AccountState::naming(theirs.id()), &tx, 2).unwrap();
    assert_eq!(moved.state.controller, theirs.id().as_bytes());

    // The signing library builds it only when the caller names both
    // accounts. Without the second account, the second controller on its
    // recovery path is on no way from an account of the spend to the key
    // chain. The second account handed over as a policy, coming back naming
    // the signer's choice, is an account the spend does not name.
    let first_path = vec![agreeing(&kits, &first_controller), repaired(&kits, &second_controller, &second_controller.state)];
    let plan = shared.plan(&first, first_path, vec![coin], vec![paid_out(10 * KAS - FEE)]);
    assert_eq!(refusal(&kits, &plan), "the policy at input 2 is on no account's way to the signing controller");
    let taken = AccountState::naming(theirs.id());
    let smuggled = Spend {
        path: vec![plan.path[0].clone(), as_policy(kit, &second, &taken), plan.path[1].clone()],
        repair: true,
        ..plan.clone()
    };
    let at = smuggled.policy_indexes()[1];
    assert_eq!(refusal(&kits, &smuggled), format!("input {at} is an account, and the spend does not name it"));
    // Named, with the controller it names afterwards, the second account
    // stands right before its own controller, as above, and moves.
    let named = Spend { beside: vec![Beside::new(second.clone()).next_controller(Some(theirs.id()))], ..plan };
    assert_eq!(
        (named.account_index(), named.policy_indexes(), named.beside_indexes(), named.signer_index()),
        (0, vec![1, 3], vec![2], 4)
    );
    let (tx, entries) = shared.signed(&kits, &named);
    assert_accepted(&tx, &entries);
    assert_eq!(named.beside_successors(&tx).unwrap()[0].state, taken);
}

#[test]
fn a_further_account_is_signed_for_only_as_the_spend_names_it() {
    // Shows: what the signing library asks of an account named beside
    // the spend's own. It stands in the spend once, it names a policy of
    // the path, no other account of the spend names that policy, and its
    // coins are its own.
    let kits = keys::kits();
    let kit = &kits.rec;
    let spending = Keys::open(&kits, 0x70);
    let rescue = Keys::open(&kits, 0x71);
    let first_controller = keys::recoverable(&kits, 0x70, spending.id(), rescue.id());
    let second_controller = keys::recoverable(&kits, 0x71, spending.id(), rescue.id());
    let first = open_account_naming(kit, 0x70, first_controller.id);
    let second = open_account_naming(kit, 0x71, second_controller.id);
    let coin = deposit(kit, first.id, 0x70, 10 * KAS);
    let path = vec![agreeing(&kits, &first_controller), agreeing(&kits, &second_controller)];
    let plan = spending.plan(&first, path, vec![coin.clone()], vec![paid_out(10 * KAS - FEE)]);
    let with = |beside: Vec<Beside>| Spend { beside, ..plan.clone() };

    // The spend's own account again, and the second account twice.
    assert_eq!(refusal(&kits, &with(vec![Beside::new(first.clone())])), "an account stands in the spend once");
    let twice = vec![Beside::new(second.clone()), Beside::new(second.clone())];
    assert_eq!(refusal(&kits, &with(twice)), "an account stands in the spend once");
    // An account that names no policy of the path.
    let elsewhere = open_account_naming(kit, 0x72, rescue.id());
    assert_eq!(refusal(&kits, &with(vec![Beside::new(elsewhere)])), "a further account names no policy of the path");
    // An account that names the policy the spend's own account names.
    let sharing = open_account_naming(kit, 0x73, first_controller.id);
    assert_eq!(refusal(&kits, &with(vec![Beside::new(sharing)])), "two accounts in one transaction name one controller");
    // The spend's own account coming back naming the second, which would
    // then ask for an account where only a controller can stand.
    let naming = Spend { next_controller: Some(second.id), ..with(vec![Beside::new(second.clone())]) };
    assert_eq!(refusal(&kits, &naming), "an account comes back naming an account of the spend");
    // A coin of the spend's own account, handed over as the second's.
    let theirs = Beside::new(second.clone()).coins(vec![coin]);
    assert!(refusal(&kits, &with(vec![theirs])).contains("is not an unbound coin at this account's address"));
    // Named as it is, the second account is signed for.
    with(vec![Beside::new(second)]).message(&kits.ots).unwrap();
}
