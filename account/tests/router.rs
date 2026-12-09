//! A controller that delegates: the same rule an account has, one level down.
//!
//! An account asks for its controller as an input of the transaction. The
//! router in `tests/contracts/router.ag` is a controller that does the
//! same again: it names a *spend* controller and a *recovery* controller,
//! and each of its two paths asks for one of them. It holds no key and
//! verifies nothing.
//!
//! **The two controllers it names are of the open type here, which checks
//! nothing.** So anybody builds every transaction below, and what the
//! tests show is what the router itself enforces. What a real spend or a
//! real recovery may do is the business of the controller that is pulled
//! in, as it is for any account type.
//!
//! The router is a test fixture. It shows that types compose without a
//! change to the framework's two scripts. Inputs run in Rusty Kaspa's
//! script engine with covenant rules on. Nothing is submitted anywhere.

mod common;

use std::{collections::BTreeMap, path::Path, sync::OnceLock};

use argent_runtime::{Artifact, ArtifactValue, state};
use common::*;
use kaa_account::{Account, AccountState, Coin, Kit, framework::entry_witness, genesis::verify_singleton_genesis};
use kaspa_consensus_core::{
    Hash,
    mass::transaction_estimated_serialized_size,
    tx::{CovenantBinding, ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry},
};

const ROUTER: &str = "kaa_router_fixture::Router";
const ROUTER_CONTRACT: &str = "Router";
const AT_ROUTER: usize = 1;

fn router_type() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/contracts/router.ag");
        argent::build_file(source, directory.path().join("router")).unwrap()
    })
}

fn routed_kit() -> Kit<'static> {
    framework().kit(&[open_type(), router_type()]).unwrap()
}

/// What a router holds: the two controllers it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Names {
    spend: Hash,
    recovery: Hash,
}

impl Names {
    fn state(&self) -> BTreeMap<String, ArtifactValue> {
        state! { spend: self.spend.as_bytes(), recovery: self.recovery.as_bytes() }
    }

    fn script(&self, kit: &Kit<'_>) -> ScriptPublicKey {
        kit.actor_script(ROUTER, self.state()).unwrap()
    }
}

/// The live output of one router.
#[derive(Clone, Debug)]
struct Router {
    id: Hash,
    coin: Coin,
    names: Names,
}

impl Router {
    fn open(kit: &Kit<'_>, tag: u8, names: Names) -> Self {
        let tx = kit.launch(&funding(tag, 1, RESERVE + FEE), ordinary_unlock(), ROUTER, names.state(), RESERVE, &[]).unwrap();
        let (id, coin) = verify_singleton_genesis(&tx, &names.script(kit), "router").unwrap();
        Self { id, coin, names }
    }

    /// The everyday path. The witness holds nothing.
    fn spend(&self) -> Extra {
        let unlock = entry_witness(router_type(), ROUTER_CONTRACT, self.names.state(), "spend", &[]).unwrap();
        Extra { coin: self.coin.clone(), unlock }
    }

    /// The recovery path. The witness holds the two names to install.
    fn recover(&self, next: Names) -> Extra {
        let args = [ArtifactValue::Bytes(next.spend.as_bytes().to_vec()), ArtifactValue::Bytes(next.recovery.as_bytes().to_vec())];
        let unlock = entry_witness(router_type(), ROUTER_CONTRACT, self.names.state(), "recover", &args).unwrap();
        Extra { coin: self.coin.clone(), unlock }
    }

    /// The router's successor as output 1, holding `names`.
    fn output(&self, kit: &Kit<'_>, names: Names) -> TransactionOutput {
        TransactionOutput::with_covenant(self.coin.utxo.amount, names.script(kit), Some(CovenantBinding::new(1, self.id)))
    }

    fn successor(&self, tx: &Transaction, names: Names) -> Self {
        let coin = Coin::from_output(tx, 1).unwrap();
        assert_eq!(coin.utxo.covenant_id, Some(self.id));
        Self { id: self.id, coin, names }
    }
}

/// An account that names a router, which names a spend controller and a
/// recovery controller. A third controller is ready to be installed.
struct Scene {
    kit: Kit<'static>,
    account: Account,
    router: Router,
    spender: Controller,
    recoverer: Controller,
    fresh: Controller,
    deposit: Coin,
}

fn scene() -> Scene {
    let kit = routed_kit();
    let (spender, recoverer, fresh) = (open_controller(&kit, 0x21), open_controller(&kit, 0x22), open_controller(&kit, 0x23));
    let router = Router::open(&kit, 0x31, Names { spend: spender.id, recovery: recoverer.id });
    let account = open_account_naming(&kit, 0x41, router.id);
    let deposit = deposit(&kit, account.id, 0x51, 10 * KAS);
    Scene { kit, account, router, spender, recoverer, fresh, deposit }
}

fn payment() -> TransactionOutput {
    TransactionOutput::new(10 * KAS - FEE, ordinary_script())
}

/// The successor of an open controller pulled in at input `input`.
fn pulled(kit: &Kit<'_>, controller: &Controller, input: u16) -> TransactionOutput {
    controller_output(kit, controller, input)
}

impl Scene {
    fn account_in(&self) -> Extra {
        Extra::account(&self.kit, &self.account, self.account.state.controller)
    }

    fn account_out(&self) -> TransactionOutput {
        account_output(&self.kit, &self.account, &self.account.state, self.account.coin.utxo.amount, 0)
    }

    fn asset(&self) -> Extra {
        Extra::asset(&self.kit, self.account.id, self.deposit.clone())
    }

    /// A payment on the spend path, with `with` pulled in at input 2.
    fn pays_with(&self, router: &Router, with: &Controller) -> (Transaction, Vec<UtxoEntry>) {
        raw(
            &[self.account_in(), router.spend(), Extra::controller(with), self.asset()],
            &[self.account_out(), router.output(&self.kit, router.names), pulled(&self.kit, with, 2), payment()],
        )
    }

    /// The recovery path, with `with` pulled in at input 2 and `next`
    /// installed. It moves nothing: a coin of whoever builds it pays the fee.
    fn recovers_with(&self, with: &Controller, next: Names) -> (Transaction, Vec<UtxoEntry>) {
        raw(
            &[self.account_in(), self.router.recover(next), Extra::controller(with), Extra::ordinary(ordinary_coin(0x61, KAS))],
            &[
                self.account_out(),
                self.router.output(&self.kit, next),
                pulled(&self.kit, with, 2),
                TransactionOutput::new(KAS - FEE, ordinary_script()),
            ],
        )
    }
}

#[test]
fn a_spend_pulls_in_the_spend_controller() {
    let scene = scene();
    let (tx, entries) = scene.pays_with(&scene.router, &scene.spender);
    assert_accepted(&tx, &entries);
    // The router and the account come back as they were.
    assert_eq!(tx.outputs[1].script_public_key, scene.router.coin.utxo.script_public_key);
    assert_eq!(tx.outputs[0].script_public_key, scene.account.coin.utxo.script_public_key);
}

#[test]
fn the_spend_path_takes_no_other_controller() {
    let scene = scene();
    // Nobody pulled in.
    let (tx, entries) = raw(
        &[scene.account_in(), scene.router.spend(), scene.asset()],
        &[scene.account_out(), scene.router.output(&scene.kit, scene.router.names), payment()],
    );
    assert_passes(&tx, &entries, 0);
    assert_rejected(&tx, &entries, AT_ROUTER);
    // The recovery controller, or a controller the router does not name.
    for other in [&scene.recoverer, &scene.fresh] {
        let (tx, entries) = scene.pays_with(&scene.router, other);
        assert_passes(&tx, &entries, 2);
        assert_rejected(&tx, &entries, AT_ROUTER);
    }
}

#[test]
fn the_spend_path_changes_neither_the_router_nor_the_account() {
    let scene = scene();
    let (honest, entries) = scene.pays_with(&scene.router, &scene.spender);
    assert_accepted(&honest, &entries);

    // The router comes back naming another spend controller, or another
    // recovery controller. Whoever holds the spend key would be rid of
    // the recovery.
    for names in [Names { spend: scene.fresh.id, ..scene.router.names }, Names { recovery: scene.fresh.id, ..scene.router.names }] {
        let mut tx = honest.clone();
        tx.outputs[1] = scene.router.output(&scene.kit, names);
        tx.finalize();
        assert_rejected(&tx, &entries, AT_ROUTER);
    }

    // The account comes back naming another controller. The account
    // itself allows that: its controller decides. This router refuses it
    // on the spend path.
    let elsewhere = AccountState::naming(scene.fresh.id);
    let (tx, entries) = raw(
        &[
            Extra::account(&scene.kit, &scene.account, scene.fresh.id.as_bytes()),
            scene.router.spend(),
            Extra::controller(&scene.spender),
            scene.asset(),
        ],
        &[
            account_output(&scene.kit, &scene.account, &elsewhere, scene.account.coin.utxo.amount, 0),
            scene.router.output(&scene.kit, scene.router.names),
            pulled(&scene.kit, &scene.spender, 2),
            payment(),
        ],
    );
    assert_passes(&tx, &entries, 0);
    assert_rejected(&tx, &entries, AT_ROUTER);

    // Nor does the router pay the fee out of its reserve.
    let mut tx = honest.clone();
    tx.outputs[1].value -= 1;
    tx.finalize();
    assert_rejected(&tx, &entries, AT_ROUTER);
}

#[test]
fn recovery_pulls_in_the_recovery_controller_and_replaces_the_spend_controller() {
    let scene = scene();
    let next = Names { spend: scene.fresh.id, ..scene.router.names };
    let (tx, entries) = scene.recovers_with(&scene.recoverer, next);
    assert_accepted(&tx, &entries);
    let renewed = scene.router.successor(&tx, next);
    let account = Account { coin: Coin::from_output(&tx, 0).unwrap(), ..scene.account.clone() };
    let after = Scene { router: renewed.clone(), account, ..scene };

    // The controller that was replaced no longer spends, and the new one
    // does. The account and its address never changed.
    let (tx, entries) = after.pays_with(&renewed, &after.spender);
    assert_rejected(&tx, &entries, AT_ROUTER);
    let (tx, entries) = after.pays_with(&renewed, &after.fresh);
    assert_accepted(&tx, &entries);
}

#[test]
fn the_recovery_path_may_move_the_account_away_from_the_router() {
    // The router pins the account on the spend path only. On the recovery
    // path the account may come back naming any controller, this router no
    // longer. So the recovery controller is a master key twice over: it
    // installs a spend controller, and it can take the account elsewhere.
    // That is also how an account would leave a router for a newer one.
    let scene = scene();
    let elsewhere = AccountState::naming(scene.fresh.id);
    let (tx, entries) = raw(
        &[
            Extra::account(&scene.kit, &scene.account, scene.fresh.id.as_bytes()),
            scene.router.recover(scene.router.names),
            Extra::controller(&scene.recoverer),
            Extra::ordinary(ordinary_coin(0x61, KAS)),
        ],
        &[
            account_output(&scene.kit, &scene.account, &elsewhere, scene.account.coin.utxo.amount, 0),
            scene.router.output(&scene.kit, scene.router.names),
            pulled(&scene.kit, &scene.recoverer, 2),
            TransactionOutput::new(KAS - FEE, ordinary_script()),
        ],
    );
    assert_accepted(&tx, &entries);
}

#[test]
fn recovery_needs_no_account_in_the_transaction() {
    // The router asks for its own place and for the recovery controller.
    // A recovery that leaves the account alone does not spend it, so the
    // controller that is replaced is not in the transaction either, and
    // its script is not revealed.
    let scene = scene();
    let next = Names { spend: scene.fresh.id, ..scene.router.names };
    let (tx, entries) = raw(
        &[Extra::ordinary(ordinary_coin(0x61, KAS)), scene.router.recover(next), Extra::controller(&scene.recoverer)],
        &[
            TransactionOutput::new(KAS - FEE, ordinary_script()),
            scene.router.output(&scene.kit, next),
            pulled(&scene.kit, &scene.recoverer, 2),
        ],
    );
    assert_accepted(&tx, &entries);
    println!("a recovery without the account: {} bytes", transaction_estimated_serialized_size(&tx));
}

#[test]
fn the_recovery_path_takes_no_other_controller() {
    let scene = scene();
    let next = Names { spend: scene.fresh.id, ..scene.router.names };
    // The spend controller, or one the router does not name.
    for other in [&scene.spender, &scene.fresh] {
        let (tx, entries) = scene.recovers_with(other, next);
        assert_rejected(&tx, &entries, AT_ROUTER);
    }
    // What is installed is what the witness says.
    let (honest, entries) = scene.recovers_with(&scene.recoverer, next);
    let mut tx = honest.clone();
    tx.outputs[1] = scene.router.output(&scene.kit, Names { spend: scene.spender.id, ..next });
    tx.finalize();
    assert_rejected(&tx, &entries, AT_ROUTER);
}

#[test]
fn installing_zero_closes_a_path_of_the_router_like_any_dead_name() {
    // The router does not judge the names a recovery installs. Zero is
    // what an ordinary coin carries for a covenant ID, but `co_spent` does
    // not count an ordinary coin as an input of covenant zero. So zero is
    // a dead name like one that no output carries: the path that names it
    // never opens again, and the other path still does.
    let nowhere = Hash::from_bytes([0x99; 32]);
    for dead in [Hash::default(), nowhere] {
        for (spend_dead, recovery_dead) in [(true, false), (false, true), (true, true)] {
            let scene = scene();
            let names = Names {
                spend: if spend_dead { dead } else { scene.router.names.spend },
                recovery: if recovery_dead { dead } else { scene.router.names.recovery },
            };
            let (tx, entries) = scene.recovers_with(&scene.recoverer, names);
            assert_accepted(&tx, &entries);
            let renewed = scene.router.successor(&tx, names);
            let account = Account { coin: Coin::from_output(&tx, 0).unwrap(), ..scene.account.clone() };
            let after = Scene { router: renewed.clone(), account, ..scene };

            // An ordinary coin where the named controller would stand.
            let coin = || Extra::ordinary(ordinary_coin(0x62, KAS));
            let change = || TransactionOutput::new(KAS, ordinary_script());

            // The spend path, beside each controller and beside an
            // ordinary coin.
            let (with_coin, coin_entries) = raw(
                &[after.account_in(), renewed.spend(), coin(), after.asset()],
                &[after.account_out(), renewed.output(&after.kit, names), change(), payment()],
            );
            assert_rejected(&with_coin, &coin_entries, AT_ROUTER);
            for other in [&after.recoverer, &after.fresh] {
                let (tx, entries) = after.pays_with(&renewed, other);
                assert_rejected(&tx, &entries, AT_ROUTER);
            }
            let (tx, entries) = after.pays_with(&renewed, &after.spender);
            if spend_dead {
                assert_rejected(&tx, &entries, AT_ROUTER);
            } else {
                assert_accepted(&tx, &entries);
            }

            // The recovery path, beside each controller and beside an
            // ordinary coin.
            let (with_coin, coin_entries) = raw(
                &[after.account_in(), renewed.recover(names), coin()],
                &[after.account_out(), renewed.output(&after.kit, names), change()],
            );
            assert_rejected(&with_coin, &coin_entries, AT_ROUTER);
            for other in [&after.spender, &after.fresh] {
                let (tx, entries) = after.recovers_with(other, names);
                assert_rejected(&tx, &entries, AT_ROUTER);
            }
            let (tx, entries) = after.recovers_with(&after.recoverer, names);
            if recovery_dead {
                assert_rejected(&tx, &entries, AT_ROUTER);
            } else {
                assert_accepted(&tx, &entries);
            }
        }
    }
}

#[test]
fn a_router_that_names_zero_is_open_to_nobody_and_closed_to_its_owner() {
    // A router could be opened naming zero, which is what an ordinary coin
    // carries for a covenant ID. The engine does not count ordinary coins
    // as inputs of "covenant zero", so such a router cannot be spent on
    // that path at all. Whoever writes a router's ID into an account
    // checks the router's opening first, as for any controller.
    let kit = routed_kit();
    let recoverer = open_controller(&kit, 0x22);
    let router = Router::open(&kit, 0x32, Names { spend: Hash::default(), recovery: recoverer.id });
    let account = open_account_naming(&kit, 0x42, router.id);
    let asset = deposit(&kit, account.id, 0x52, 10 * KAS);
    let (tx, entries) = raw(
        &[Extra::account(&kit, &account, account.state.controller), router.spend(), Extra::asset(&kit, account.id, asset)],
        &[account_output(&kit, &account, &account.state, account.coin.utxo.amount, 0), router.output(&kit, router.names), payment()],
    );
    assert_passes(&tx, &entries, 0);
    assert_rejected(&tx, &entries, AT_ROUTER);
}

#[test]
fn the_router_does_not_say_where_the_controller_stands() {
    // `co_spent` asks for an input of that lineage anywhere in the
    // transaction. A controller that cares where it stands pins its own
    // place, as this router does at input 1, right after an account at
    // input 0.
    let scene = scene();
    let (tx, entries) = raw(
        &[scene.account_in(), scene.router.spend(), scene.asset(), Extra::controller(&scene.spender)],
        &[scene.account_out(), scene.router.output(&scene.kit, scene.router.names), payment(), pulled(&scene.kit, &scene.spender, 3)],
    );
    assert_accepted(&tx, &entries);
}

#[test]
fn what_the_router_costs() {
    let scene = scene();
    let (routed, _) = scene.pays_with(&scene.router, &scene.spender);

    // The same payment by an account that names an open controller directly.
    let kit = &scene.kit;
    let (account, controller) = open_account(kit, 0x71);
    let asset = deposit(kit, account.id, 0x72, 10 * KAS);
    let (inputs, outputs) = honest(kit, &account, &controller, &[asset], &[payment()]);
    let (direct, _) = raw(&inputs, &outputs);

    let script = router_type().sil_abi.contracts[ROUTER_CONTRACT].compiled.bytecode.len();
    let witness = routed.inputs[AT_ROUTER].signature_script.len();
    let (with, without) = (transaction_estimated_serialized_size(&routed), transaction_estimated_serialized_size(&direct));
    println!("router script {script} bytes, its witness on the spend path {witness} bytes");
    println!("a payment through the router: {with} bytes, directly: {without} bytes, difference {}", with - without);
    let recovery = scene.recovers_with(&scene.recoverer, Names { spend: scene.fresh.id, ..scene.router.names }).0;
    println!("its witness on the recovery path {} bytes", recovery.inputs[AT_ROUTER].signature_script.len());
}
