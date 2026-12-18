//! kaa-examples-policy-recovery-testing: what the tests of the recovery policy share. No library
//! depends on it: a crate lists it under its dev-dependencies only.
//!
//! Every key and UTXO here is a public test value. Never use one with real funds.
//!
//! The recovery policy's library holds no signature scheme. Wherever a recovery policy takes a
//! spend controller or a recovery controller, the tests that use only this crate name an open
//! controller of kaa-testing ([`OpenController`]), which checks nothing. Anybody can then build
//! every transaction, and whatever still holds is enforced by the recovery policy's script alone.
//! Never name an open controller in a real account. The tests that put a signature scheme in the
//! slots bring their own.
//!
//! Transactions are built by hand, with the witnesses the library hands out, so that a test can
//! build what a wallet would not. Every controller's witness starts with the reference to its
//! caller ([`caller_at`]). A helper that takes no caller reference writes the one of the scenes
//! below: the account at input 0 and the recovery policy at input 1, each only spent. Every input
//! runs in Rusty Kaspa's script engine with covenant rules on. That is local execution, not
//! acceptance by a node.

use std::sync::OnceLock;

use argent_runtime::{Artifact, InputSigScript};
use kaa_core_account::{Account, AccountOperation::Keep, CallerRef};
use kaa_devkit_argent::{Controller, Kit};
use kaa_devkit_wallet::{Coin, Live, TransactionExt};
use kaa_examples_policy_recovery_contract::{Error, Recovery, RecoveryPolicy};
use kaa_testing::open::{OpenController, controller_output};
/// What every crate's tests share: the engine runner, test keys and coins, deposits, and the
/// reference token.
pub use kaa_testing::*;
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput},
};

// ---------------------------------------------------------------------------
// The script
// ---------------------------------------------------------------------------

/// The script of the recovery policy, as its crate ships it.
pub fn scripts() -> &'static Artifact {
    static SHIPPED: OnceLock<Artifact> = OnceLock::new();
    SHIPPED.get_or_init(|| RecoveryPolicy::artifact().unwrap())
}

/// The script in a kit that also knows the open controller.
pub fn kit() -> Kit<'static> {
    Kit::new(&[scripts(), OpenController::app()]).unwrap()
}

// ---------------------------------------------------------------------------
// Openings
// ---------------------------------------------------------------------------

/// Fund a recovery policy that names `spend` and `recovery`, and return it verified.
pub fn open_policy(
    kit: &Kit<'_>,
    tag: u8,
    spend: Hash,
    recovery: Recovery,
) -> Live<RecoveryPolicy> {
    kit.open(tag, 2, RecoveryPolicy { spend, recovery })
}

/// What the recovery policy's library refused a call with. Panics if the call was accepted, and if
/// another library refused it.
#[track_caller]
pub fn own_refusal<T>(result: kaa_devkit_argent::Result<T>) -> Error {
    match result {
        Err(error) => match error.controller_ref() {
            Some(own) => *own,
            None => panic!("refused, and not by the recovery policy's library: {error}"),
        },
        Ok(_) => panic!("accepted, where the recovery policy's library was to refuse"),
    }
}

/// Fund a recovery policy holding `state` past the library's checks of its names, as the script
/// takes it, and return the opening with the controller. For a controller the library refuses to
/// open, to show what the script does with it. The opening is checked against the script the
/// library derives.
pub fn open_policy_unchecked(
    kit: &Kit<'_>,
    tag: u8,
    state: RecoveryPolicy,
) -> (Transaction, Live<RecoveryPolicy>) {
    let opening = kit
        .genesis(
            &Coin::funding(tag, 2, RESERVE + FEE),
            InputSigScript::ordinary(),
            kit.script_public_key_for_actor(RecoveryPolicy::ACTOR, state.values()).unwrap(),
            RESERVE,
            &[],
        )
        .unwrap();
    let (id, coin) =
        opening.verify_singleton_genesis(&state.script_public_key(kit).unwrap()).unwrap();
    (opening, Live { id, coin, state })
}

// ---------------------------------------------------------------------------
// Transactions by hand
// ---------------------------------------------------------------------------

/// A recovery policy, and the open controller it asks, as inputs of a transaction built by hand.
pub trait InputExt {
    /// The open controller `controller` beside the recovery policy at input 1, which asks it about
    /// a spend.
    fn named(controller: &Live<OpenController>) -> Input {
        Input::controller_asked(controller, caller_at(AT_CONTROLLER, false))
    }

    /// A recovery policy on its spend path, beside the account at input 0, which is only spent.
    fn spending(kit: &Kit<'_>, controller: &Live<RecoveryPolicy>) -> Input {
        Self::spending_asked(kit, controller, caller_at(AT_ACCOUNT, false))
    }

    /// A recovery policy on its spend path, beside the caller that `caller_ref` names. The witness
    /// holds nothing else.
    fn spending_asked(
        kit: &Kit<'_>,
        controller: &Live<RecoveryPolicy>,
        caller_ref: CallerRef,
    ) -> Input {
        Input {
            signature_script: controller.state.spend_signature_script(kit, &caller_ref).unwrap(),
            coin: controller.coin.clone(),
        }
    }

    /// A recovery policy on its recovery path, beside the account at input 0, which is only spent.
    /// The witness holds the two names of `next`.
    fn recovering(
        kit: &Kit<'_>,
        controller: &Live<RecoveryPolicy>,
        next: &RecoveryPolicy,
    ) -> Input {
        Self::recovering_asked(kit, controller, next, caller_at(AT_ACCOUNT, false))
    }

    /// A recovery policy on its recovery path, beside the caller that `caller_ref` names.
    fn recovering_asked(
        kit: &Kit<'_>,
        controller: &Live<RecoveryPolicy>,
        next: &RecoveryPolicy,
        caller_ref: CallerRef,
    ) -> Input {
        Input {
            signature_script: controller
                .state
                .recovery_signature_script(kit, &caller_ref, next)
                .unwrap(),
            coin: controller.coin.clone(),
        }
    }
}

impl InputExt for Input {}

/// A payment of the whole of `coin`, less the fee, to whoever builds it. The account is input 0,
/// `controller` takes its spend path at input 1, `beside` stands at input 2 if there is one, asked
/// about a spend by input 1, and the coin is the last input. Each of the first three comes back at
/// the output of its index, and the payment is the last output.
pub fn payment(
    kit: &Kit<'_>,
    account: &Live<Account>,
    controller: &Live<RecoveryPolicy>,
    beside: Option<&Live<OpenController>>,
    coin: &Coin,
) -> Layout {
    let mut pairs = vec![
        (
            Input::account(account, Keep),
            account.successor_output(&account.state, AT_ACCOUNT).unwrap(),
        ),
        (Input::spending(kit, controller), controller.back(kit, &controller.state, AT_CONTROLLER)),
    ];
    if let Some(beside) = beside {
        pairs.push((Input::named(beside), controller_output(kit, beside, AT_NAMED)));
    }
    pairs.push((Input::address(account.id, coin.clone()), pay(coin.utxo.amount - FEE)));
    Layout::paired(pairs)
}

/// The same payment by an account that names an open controller directly: the account is input 0,
/// `controller` is input 1, and the coin is the last input. No recovery policy is in the
/// transaction.
pub fn direct_payment(
    kit: &Kit<'_>,
    account: &Live<Account>,
    controller: &Live<OpenController>,
    coin: &Coin,
) -> Layout {
    Layout::paired(vec![
        (
            Input::account(account, Keep),
            account.successor_output(&account.state, AT_ACCOUNT).unwrap(),
        ),
        (Input::controller(controller), controller_output(kit, controller, AT_CONTROLLER)),
        (Input::address(account.id, coin.clone()), pay(coin.utxo.amount - FEE)),
    ])
}

/// A coin of whoever builds a transaction, and its change: what pays the fee where no coin does.
pub fn payer() -> (Input, TransactionOutput) {
    (Input::ordinary(Coin::ordinary(0xee, KAS)), pay(KAS - FEE))
}

// ---------------------------------------------------------------------------
// One account behind one recovery policy
// ---------------------------------------------------------------------------

/// An account that names a recovery policy, which names one open controller for spending and
/// another for recovery. A third open controller is named by nobody. The account holds one coin of
/// 10 KAS.
pub struct Scene {
    /// The script in a kit that also knows the open controller.
    pub kit: Kit<'static>,
    /// The account.
    pub account: Live<Account>,
    /// The recovery policy the account names.
    pub controller: Live<RecoveryPolicy>,
    /// The open controller the recovery policy names for spending.
    pub spender: Live<OpenController>,
    /// The open controller the recovery policy names for recovery.
    pub recoverer: Live<OpenController>,
    /// An open controller nobody names.
    pub unnamed: Live<OpenController>,
    /// The coin at the account's address.
    pub coin: Coin,
}

/// The scene.
pub fn scene() -> Scene {
    let kit = kit();
    let (spender, recoverer, unnamed) = (
        OpenController::open(&kit, 0x21),
        OpenController::open(&kit, 0x22),
        OpenController::open(&kit, 0x23),
    );
    let controller = open_policy(&kit, 0x31, spender.id, Recovery::Controller(recoverer.id));
    let account = kit.open_account(0x41, controller.id);
    let coin = kit.deposit(account.id, 0x51, 10 * KAS);
    Scene { kit, account, controller, spender, recoverer, unnamed, coin }
}

impl Scene {
    /// The account as input 0, coming back as it is.
    pub fn account_in(&self) -> Input {
        Input::account(&self.account, Keep)
    }

    /// The account's successor as it was.
    pub fn account_out(&self) -> TransactionOutput {
        self.account.successor_output(&self.account.state, AT_ACCOUNT).unwrap()
    }

    /// The coin at the account's address as an input.
    pub fn coin_in(&self) -> Input {
        Input::address(self.account.id, self.coin.clone())
    }

    /// The controller's successor as it was, admitted by input 1.
    pub fn controller_out(&self) -> TransactionOutput {
        self.controller.back(&self.kit, &self.controller.state, AT_CONTROLLER)
    }

    /// [`payment`] by this account, with its controller and its coin.
    pub fn payment(&self, beside: Option<&Live<OpenController>>) -> Layout {
        payment(&self.kit, &self.account, &self.controller, beside, &self.coin)
    }

    /// A recovery that leaves the account alone. A coin of whoever builds it is input 0 and pays
    /// the fee, the controller takes its recovery path at input 1 and comes back holding `next`,
    /// and `beside` stands at input 2 if there is one, asked by input 1: about a change if `next`
    /// is not what the controller holds, and about a spend otherwise. Neither the account nor the
    /// spend controller is in the transaction.
    pub fn recovery(&self, next: &RecoveryPolicy, beside: Option<&Live<OpenController>>) -> Layout {
        let caller_ref = caller_at(AT_CONTROLLER, *next != self.controller.state);
        let mut pairs = vec![
            payer(),
            (
                Input::recovering(&self.kit, &self.controller, next),
                self.controller.back(&self.kit, next, AT_CONTROLLER),
            ),
        ];
        if let Some(beside) = beside {
            pairs.push((
                Input::controller_asked(beside, caller_ref),
                controller_output(&self.kit, beside, AT_NAMED),
            ));
        }
        Layout::paired(pairs)
    }

    /// The names a recovery installs in most tests: `spend` in the spend slot, and the recovery
    /// controller the scene started with.
    pub fn renamed(&self, spend: Hash) -> RecoveryPolicy {
        RecoveryPolicy { spend, ..self.controller.state }
    }
}

/// Where the scenes put the controller that a path of the recovery policy at [`AT_CONTROLLER`]
/// asks. No script fixes a place: a controller is found by its covenant ID, and a successor by its
/// binding.
pub const AT_NAMED: usize = 2;

/// The Argent sources of the recovery policy.
pub const CONTRACTS: Contracts = Contracts {
    folder: concat!(env!("CARGO_MANIFEST_DIR"), "/../contract"),
    sources: &["policy.ag"],
};
