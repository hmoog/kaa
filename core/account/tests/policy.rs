//! A policy: the rule an account has, one level down.
//!
//! An account asks its controller: the controller is an input of the transaction, and its witness
//! starts with the reference to the account. The policy in `tests/contracts/policy.ag` does the
//! same again: it names a spend controller and a recovery controller, and each of its two paths
//! asks one of them. It holds no key and verifies nothing.
//!
//! **The two controllers it names are open controllers here, which check nothing.** So anybody
//! builds every transaction below, and what the tests show is what the policy itself enforces. What
//! a real spend or a real recovery may do is decided by the controller it asks.
//!
//! The policy is a test fixture. It shows that policies compose with the framework's two scripts as
//! they are. Inputs run in Rusty Kaspa's script engine with covenant rules on. Nothing is submitted
//! anywhere.

mod common;

use std::{collections::BTreeMap, path::Path, sync::OnceLock};

use argent_runtime::{Artifact, ArtifactValue, InputSigScript, state};
use common::*;
use kaa_core_account::{
    Account,
    AccountOperation::{ChangeController, Keep},
    CallerRef,
};
use kaa_devkit_argent::{ArtifactExt, Kit};
use kaa_devkit_wallet::{AccountExt, Coin, Live, TransactionExt};
use kaspa_consensus_core::{
    Hash,
    mass::transaction_estimated_serialized_size,
    tx::{CovenantBinding, ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry},
};

fn policy_app() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/contracts/policy.ag");
        argent::build_file(source, directory.path().join("policy")).unwrap()
    })
}

fn policy_kit() -> Kit<'static> {
    Kit::new(&[OpenController::app(), policy_app()]).unwrap()
}

/// What a policy holds: the two controllers it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Names {
    spend: Hash,
    recovery: Hash,
}

impl Names {
    fn state(&self) -> BTreeMap<String, ArtifactValue> {
        state! { spend: self.spend.as_bytes(), recovery: self.recovery.as_bytes() }
    }

    fn script_public_key(&self, kit: &Kit<'_>) -> ScriptPublicKey {
        kit.script_public_key_for_actor(POLICY, self.state()).unwrap()
    }
}

/// The live output of one policy.
#[derive(Clone, Debug)]
struct TestPolicy {
    id: Hash,
    coin: Coin,
    names: Names,
}

impl TestPolicy {
    fn open(kit: &Kit<'_>, tag: u8, names: Names) -> Self {
        let tx = kit
            .genesis(
                &Coin::funding(tag, 1, RESERVE + FEE),
                InputSigScript::ordinary(),
                names.script_public_key(kit),
                RESERVE,
                &[],
            )
            .unwrap();
        let (id, coin) =
            tx.verify_singleton_genesis(&names.script_public_key(kit), "policy").unwrap();
        Self { id, coin, names }
    }

    /// The everyday path beside an account at input 0 that is only spent.
    fn spend(&self) -> Extra {
        self.spend_asked(caller_at(0, false))
    }

    /// The everyday path. The witness holds the reference to the policy's caller and nothing else.
    fn spend_asked(&self, caller_ref: CallerRef) -> Extra {
        let args = [ArtifactValue::Bytes(caller_ref.number().to_vec())];
        let signature_script = policy_app()
            .entry_signature_script(POLICY_CONTRACT, self.names.state(), "spend", &args)
            .unwrap();
        Extra { coin: self.coin.clone(), signature_script }
    }

    /// The recovery path beside an account at input 0 that is only spent.
    fn recover(&self, next: Names) -> Extra {
        self.recover_asked(next, caller_at(0, false))
    }

    /// The recovery path. The witness holds the reference to the policy's caller and the two names
    /// to install.
    fn recover_asked(&self, next: Names, caller_ref: CallerRef) -> Extra {
        let args = [
            ArtifactValue::Bytes(caller_ref.number().to_vec()),
            ArtifactValue::Bytes(next.spend.as_bytes().to_vec()),
            ArtifactValue::Bytes(next.recovery.as_bytes().to_vec()),
        ];
        let signature_script = policy_app()
            .entry_signature_script(POLICY_CONTRACT, self.names.state(), "recover", &args)
            .unwrap();
        Extra { coin: self.coin.clone(), signature_script }
    }

    /// The policy's successor as output 1, holding `names`.
    fn output(&self, kit: &Kit<'_>, names: Names) -> TransactionOutput {
        self.output_at(kit, names, 1)
    }

    /// The policy's successor holding `names`, bound to input `input`.
    fn output_at(&self, kit: &Kit<'_>, names: Names, input: u16) -> TransactionOutput {
        TransactionOutput::with_covenant(
            self.coin.utxo.amount,
            names.script_public_key(kit),
            Some(CovenantBinding::new(input, self.id)),
        )
    }

    fn successor(&self, tx: &Transaction, names: Names) -> Self {
        let coin = Coin::from_output(tx, 1).unwrap();
        assert_eq!(coin.utxo.covenant_id, Some(self.id));
        Self { id: self.id, coin, names }
    }
}

/// An account that names a policy, which names a spend controller and a recovery controller. A
/// third controller is ready to be installed.
struct Scene {
    kit: Kit<'static>,
    account: Live<Account>,
    policy: TestPolicy,
    spender: OpenController,
    recoverer: OpenController,
    fresh: OpenController,
    deposit: Coin,
}

fn scene() -> Scene {
    let kit = policy_kit();
    let (spender, recoverer, fresh) = (
        OpenController::open(&kit, 0x21),
        OpenController::open(&kit, 0x22),
        OpenController::open(&kit, 0x23),
    );
    let policy = TestPolicy::open(&kit, 0x31, Names { spend: spender.id, recovery: recoverer.id });
    let account = kit.open_account(0x41, policy.id);
    let deposit = kit.deposit(account.id, 0x51, 10 * KAS);
    Scene { kit, account, policy, spender, recoverer, fresh, deposit }
}

fn payment() -> TransactionOutput {
    TransactionOutput::new(10 * KAS - FEE, ScriptPublicKey::ordinary())
}

/// The successor of an open controller pulled in at input `input`.
fn pulled(kit: &Kit<'_>, controller: &OpenController, input: u16) -> TransactionOutput {
    controller_output(kit, controller, input)
}

/// `controller` asked by the policy at input 1: on the spend path for a caller that is only spent,
/// on the recovery path about a change.
fn asked_by_policy(controller: &OpenController, changed: bool) -> Extra {
    Extra::controller_asked(controller, caller_at(1, changed))
}

impl Scene {
    fn account_in(&self) -> Extra {
        Extra::account(&self.account, Keep)
    }

    fn account_out(&self) -> TransactionOutput {
        account_output(&self.account, &self.account.state, self.account.coin.utxo.amount, 0)
    }

    fn coin(&self) -> Extra {
        Extra::address(self.account.id, self.deposit.clone())
    }

    /// A payment on the spend path, with `with` pulled in at input 2.
    fn pays_with(
        &self,
        policy: &TestPolicy,
        with: &OpenController,
    ) -> (Transaction, Vec<UtxoEntry>) {
        raw(
            &[self.account_in(), policy.spend(), asked_by_policy(with, false), self.coin()],
            &[
                self.account_out(),
                policy.output(&self.kit, policy.names),
                pulled(&self.kit, with, 2),
                payment(),
            ],
        )
    }

    /// The recovery path, with `with` pulled in at input 2 and `next` installed. It moves nothing:
    /// a coin of whoever builds it pays the fee.
    fn recovers_with(&self, with: &OpenController, next: Names) -> (Transaction, Vec<UtxoEntry>) {
        raw(
            &[
                self.account_in(),
                self.policy.recover(next),
                asked_by_policy(with, true),
                Extra::ordinary(Coin::ordinary(0x61, KAS)),
            ],
            &[
                self.account_out(),
                self.policy.output(&self.kit, next),
                pulled(&self.kit, with, 2),
                TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary()),
            ],
        )
    }
}

#[test]
fn a_spend_pulls_in_the_spend_controller() {
    let scene = scene();
    let (tx, entries) = scene.pays_with(&scene.policy, &scene.spender);
    tx.assert_accepted(&entries);
    // The policy and the account come back as they were.
    assert_eq!(tx.outputs[1].script_public_key, scene.policy.coin.utxo.script_public_key);
    assert_eq!(tx.outputs[0].script_public_key, scene.account.coin.utxo.script_public_key);
}

#[test]
fn the_spend_path_takes_no_other_controller() {
    let scene = scene();
    // Nobody pulled in.
    let (tx, entries) = raw(
        &[scene.account_in(), scene.policy.spend(), scene.coin()],
        &[scene.account_out(), scene.policy.output(&scene.kit, scene.policy.names), payment()],
    );
    tx.assert_passes(&entries, 0);
    assert_rejected(&tx, &entries, AT_POLICY);
    // The recovery controller, or a controller the policy does not name.
    for other in [&scene.recoverer, &scene.fresh] {
        let (tx, entries) = scene.pays_with(&scene.policy, other);
        tx.assert_passes(&entries, 2);
        assert_rejected(&tx, &entries, AT_POLICY);
    }
    // The spend controller with another caller reference than the one to the policy: one that names
    // another input, the account's or its own, or one that says changed.
    for caller_ref in [caller_at(0, false), caller_at(2, false), caller_at(1, true)] {
        let (tx, entries) = raw(
            &[
                scene.account_in(),
                scene.policy.spend(),
                Extra::controller_asked(&scene.spender, caller_ref),
                scene.coin(),
            ],
            &[
                scene.account_out(),
                scene.policy.output(&scene.kit, scene.policy.names),
                pulled(&scene.kit, &scene.spender, 2),
                payment(),
            ],
        );
        tx.assert_passes(&entries, 0);
        tx.assert_passes(&entries, 2);
        assert_rejected(&tx, &entries, AT_POLICY);
    }
}

#[test]
fn the_spend_path_changes_neither_the_policy_nor_the_account() {
    let scene = scene();
    let (honest, entries) = scene.pays_with(&scene.policy, &scene.spender);
    honest.assert_accepted(&entries);

    // The policy comes back naming another spend controller, or another recovery controller.
    // Whoever holds the spend controller would be rid of the recovery.
    for names in [
        Names { spend: scene.fresh.id, ..scene.policy.names },
        Names { recovery: scene.fresh.id, ..scene.policy.names },
    ] {
        let mut tx = honest.clone();
        tx.outputs[1] = scene.policy.output(&scene.kit, names);
        tx.finalize();
        assert_rejected(&tx, &entries, AT_POLICY);
    }

    // The account comes back naming another controller. The account itself allows that: its
    // controller decides, and the reference to the account tells it. This policy refuses a caller
    // that is changed on the spend path. With a reference that says the account stays as it is, the
    // policy passes and the account refuses: that reference is not the one to it.
    let elsewhere = Account::try_new(scene.fresh.id).unwrap();
    for (caller_ref, refuses) in [(caller_at(0, true), AT_POLICY), (caller_at(0, false), 0)] {
        let (tx, entries) = raw(
            &[
                Extra::account(&scene.account, ChangeController(scene.fresh.id)),
                scene.policy.spend_asked(caller_ref),
                asked_by_policy(&scene.spender, false),
                scene.coin(),
            ],
            &[
                account_output(&scene.account, &elsewhere, scene.account.coin.utxo.amount, 0),
                scene.policy.output(&scene.kit, scene.policy.names),
                pulled(&scene.kit, &scene.spender, 2),
                payment(),
            ],
        );
        for index in 0..tx.inputs.len() {
            if index == refuses {
                assert_rejected(&tx, &entries, index);
            } else {
                tx.assert_passes(&entries, index);
            }
        }
    }

    // Nor does the policy pay the fee out of its reserve.
    let mut tx = honest.clone();
    tx.outputs[1].value -= 1;
    tx.finalize();
    assert_rejected(&tx, &entries, AT_POLICY);
}

#[test]
fn recovery_pulls_in_the_recovery_controller_and_replaces_the_spend_controller() {
    let scene = scene();
    let next = Names { spend: scene.fresh.id, ..scene.policy.names };
    let (tx, entries) = scene.recovers_with(&scene.recoverer, next);
    tx.assert_accepted(&entries);
    let renewed = scene.policy.successor(&tx, next);
    let account = Live { coin: Coin::from_output(&tx, 0).unwrap(), ..scene.account.clone() };
    let after = Scene { policy: renewed.clone(), account, ..scene };

    // The controller that was replaced no longer spends, and the new one does. The account and its
    // address never changed.
    let (tx, entries) = after.pays_with(&renewed, &after.spender);
    assert_rejected(&tx, &entries, AT_POLICY);
    let (tx, entries) = after.pays_with(&renewed, &after.fresh);
    tx.assert_accepted(&entries);
}

#[test]
fn the_recovery_path_may_move_the_account_away_from_the_policy() {
    // The policy holds the account on the spend path only. On the recovery path it takes a caller
    // that is changed, and the account may come back naming any controller, also one that is not
    // this policy. So the recovery controller is a master key twice over: it installs a spend
    // controller, and it can take the account elsewhere. That is also how an account moves to
    // another policy.
    let scene = scene();
    let elsewhere = Account::try_new(scene.fresh.id).unwrap();
    let (tx, entries) = raw(
        &[
            Extra::account(&scene.account, ChangeController(scene.fresh.id)),
            scene.policy.recover_asked(scene.policy.names, caller_at(0, true)),
            asked_by_policy(&scene.recoverer, true),
            Extra::ordinary(Coin::ordinary(0x61, KAS)),
        ],
        &[
            account_output(&scene.account, &elsewhere, scene.account.coin.utxo.amount, 0),
            scene.policy.output(&scene.kit, scene.policy.names),
            pulled(&scene.kit, &scene.recoverer, 2),
            TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary()),
        ],
    );
    tx.assert_accepted(&entries);
}

#[test]
fn recovery_needs_no_account_in_the_transaction() {
    // The policy asks the recovery controller and nobody else. A recovery that leaves the account
    // alone does not spend it, so the controller that is replaced is not in the transaction either,
    // and its script is not revealed. Nobody asks the policy, and nobody reads the caller reference
    // its witness starts with.
    let scene = scene();
    let next = Names { spend: scene.fresh.id, ..scene.policy.names };
    let (tx, entries) = raw(
        &[
            Extra::ordinary(Coin::ordinary(0x61, KAS)),
            scene.policy.recover(next),
            asked_by_policy(&scene.recoverer, true),
        ],
        &[
            TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary()),
            scene.policy.output(&scene.kit, next),
            pulled(&scene.kit, &scene.recoverer, 2),
        ],
    );
    tx.assert_accepted(&entries);
    println!(
        "a recovery without the account: {} bytes",
        transaction_estimated_serialized_size(&tx)
    );
}

#[test]
fn the_recovery_path_takes_no_other_controller() {
    let scene = scene();
    let next = Names { spend: scene.fresh.id, ..scene.policy.names };
    // The spend controller, or one the policy does not name.
    for other in [&scene.spender, &scene.fresh] {
        let (tx, entries) = scene.recovers_with(other, next);
        assert_rejected(&tx, &entries, AT_POLICY);
    }
    // What is installed is what the witness says.
    let (honest, entries) = scene.recovers_with(&scene.recoverer, next);
    let mut tx = honest.clone();
    tx.outputs[1] = scene.policy.output(&scene.kit, Names { spend: scene.spender.id, ..next });
    tx.finalize();
    assert_rejected(&tx, &entries, AT_POLICY);
    // The recovery controller with another caller reference than the one to the policy: the policy
    // is changed, and asks about a change.
    for caller_ref in [caller_at(1, false), caller_at(0, true), caller_at(2, true)] {
        let mut tx = honest.clone();
        tx.inputs[2].signature_script = scene.recoverer.signature_script_asked(caller_ref);
        tx.finalize();
        tx.assert_passes(&entries, 2);
        assert_rejected(&tx, &entries, AT_POLICY);
    }
}

#[test]
fn installing_zero_closes_a_path_like_any_dead_name() {
    // The policy does not judge the names a recovery installs. An ordinary coin carries no covenant
    // ID, and `OpCovInputIdx` finds no input of covenant zero. So zero is a dead name like one that
    // no output carries: the path that names it never opens again, and the other path still does.
    let nowhere = Hash::from_bytes([0x99; 32]);
    for dead in [Hash::default(), nowhere] {
        for (spend_dead, recovery_dead) in [(true, false), (false, true), (true, true)] {
            let scene = scene();
            let names = Names {
                spend: if spend_dead { dead } else { scene.policy.names.spend },
                recovery: if recovery_dead { dead } else { scene.policy.names.recovery },
            };
            let (tx, entries) = scene.recovers_with(&scene.recoverer, names);
            tx.assert_accepted(&entries);
            let renewed = scene.policy.successor(&tx, names);
            let account =
                Live { coin: Coin::from_output(&tx, 0).unwrap(), ..scene.account.clone() };
            let after = Scene { policy: renewed.clone(), account, ..scene };

            // An ordinary coin where the named controller would stand.
            let coin = || Extra::ordinary(Coin::ordinary(0x62, KAS));
            let change = || TransactionOutput::new(KAS, ScriptPublicKey::ordinary());

            // The spend path, beside each controller and beside an ordinary coin.
            let (with_coin, coin_entries) = raw(
                &[after.account_in(), renewed.spend(), coin(), after.coin()],
                &[after.account_out(), renewed.output(&after.kit, names), change(), payment()],
            );
            assert_rejected(&with_coin, &coin_entries, AT_POLICY);
            for other in [&after.recoverer, &after.fresh] {
                let (tx, entries) = after.pays_with(&renewed, other);
                assert_rejected(&tx, &entries, AT_POLICY);
            }
            let (tx, entries) = after.pays_with(&renewed, &after.spender);
            if spend_dead {
                assert_rejected(&tx, &entries, AT_POLICY);
            } else {
                tx.assert_accepted(&entries);
            }

            // The recovery path, beside each controller and beside an ordinary coin.
            let (with_coin, coin_entries) = raw(
                &[after.account_in(), renewed.recover(names), coin()],
                &[after.account_out(), renewed.output(&after.kit, names), change()],
            );
            assert_rejected(&with_coin, &coin_entries, AT_POLICY);
            for other in [&after.spender, &after.fresh] {
                let (tx, entries) = after.recovers_with(other, names);
                assert_rejected(&tx, &entries, AT_POLICY);
            }
            let (tx, entries) = after.recovers_with(&after.recoverer, names);
            if recovery_dead {
                assert_rejected(&tx, &entries, AT_POLICY);
            } else {
                tx.assert_accepted(&entries);
            }
        }
    }
}

#[test]
fn a_policy_that_names_zero_is_open_to_nobody_and_closed_to_its_owner() {
    // A policy could be opened naming zero. The engine does not count ordinary coins as inputs of
    // "covenant zero", so such a policy cannot be spent on that path at all. Whoever writes a
    // policy's ID into an account checks the policy's opening first, as for any controller.
    let kit = policy_kit();
    let recoverer = OpenController::open(&kit, 0x22);
    let policy =
        TestPolicy::open(&kit, 0x32, Names { spend: Hash::default(), recovery: recoverer.id });
    let account = kit.open_account(0x42, policy.id);
    let coin = kit.deposit(account.id, 0x52, 10 * KAS);
    let (tx, entries) = raw(
        &[Extra::account(&account, Keep), policy.spend(), Extra::address(account.id, coin)],
        &[
            account_output(&account, &account.state, account.coin.utxo.amount, 0),
            policy.output(&kit, policy.names),
            payment(),
        ],
    );
    tx.assert_passes(&entries, 0);
    assert_rejected(&tx, &entries, AT_POLICY);
}

#[test]
fn the_policy_does_not_say_where_the_controller_stands() {
    // The policy finds the controller it names by its covenant ID, anywhere among the inputs, as
    // the account finds the policy. The reference each one receives says at which input its caller
    // stands, so nothing in the chain has a place of its own.
    let scene = scene();
    let (tx, entries) = raw(
        &[
            scene.account_in(),
            scene.policy.spend(),
            scene.coin(),
            asked_by_policy(&scene.spender, false),
        ],
        &[
            scene.account_out(),
            scene.policy.output(&scene.kit, scene.policy.names),
            payment(),
            pulled(&scene.kit, &scene.spender, 3),
        ],
    );
    tx.assert_accepted(&entries);

    // The chain in reverse: the spend controller, the policy, the account.
    let reversed = |from_policy: CallerRef, from_account: CallerRef| {
        raw(
            &[
                Extra::controller_asked(&scene.spender, from_policy),
                scene.policy.spend_asked(from_account),
                scene.account_in(),
                scene.coin(),
            ],
            &[
                pulled(&scene.kit, &scene.spender, 0),
                scene.policy.output_at(&scene.kit, scene.policy.names, 1),
                account_output(&scene.account, &scene.account.state, RESERVE, 2),
                payment(),
            ],
        )
    };
    let (tx, entries) = reversed(caller_at(1, false), caller_at(2, false));
    tx.assert_accepted(&entries);
    // The caller references of the first layout do not pass here: each names the input where its
    // caller stood there.
    let (tx, entries) = reversed(caller_at(1, false), caller_at(0, false));
    assert_rejected(&tx, &entries, 2);
    let (tx, entries) = reversed(caller_at(2, false), caller_at(2, false));
    assert_rejected(&tx, &entries, AT_POLICY);
}

#[test]
fn what_the_policy_costs() {
    let scene = scene();
    let (through_policy, _) = scene.pays_with(&scene.policy, &scene.spender);

    // The same payment by an account that names an open controller directly.
    let kit = &scene.kit;
    let (account, controller) = open_account(kit, 0x71);
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    let (inputs, outputs) = honest(kit, &account, &controller, &[coin], &[payment()]);
    let (direct, _) = raw(&inputs, &outputs);

    let script = policy_app().sil_abi.contracts[POLICY_CONTRACT].compiled.bytecode.len();
    let witness = through_policy.inputs[AT_POLICY].signature_script.len();
    let (with, without) = (
        transaction_estimated_serialized_size(&through_policy),
        transaction_estimated_serialized_size(&direct),
    );
    println!("policy script {script} bytes, its witness on the spend path {witness} bytes");
    println!(
        "a payment through the policy: {with} bytes, directly: {without} bytes, difference {}",
        with - without
    );
    assert!(with > without, "a payment through the policy is no larger than one without it");
    let recovery = scene
        .recovers_with(&scene.recoverer, Names { spend: scene.fresh.id, ..scene.policy.names })
        .0;
    println!(
        "its witness on the recovery path {} bytes",
        recovery.inputs[AT_POLICY].signature_script.len()
    );
}

const POLICY: &str = "kaa_policy_fixture::Policy";
const POLICY_CONTRACT: &str = "Policy";
const AT_POLICY: usize = 1;
