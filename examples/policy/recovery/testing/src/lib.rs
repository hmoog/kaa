//! kaa-examples-policy-recovery-testing: what the tests of the recovery policy share. No library
//! depends on it: a crate lists it under its dev-dependencies only.
//!
//! Every key and UTXO here is a public test value. Never use one with real funds.
//!
//! The recovery policy's library holds no signature scheme. Wherever a recovery policy takes a
//! spend controller or a recovery controller, the tests that use only this crate name an output of
//! the fixture in `contracts/open.ag`, which checks nothing. Anybody can then build every
//! transaction, and whatever still holds is enforced by the recovery policy's script alone. Never
//! name an output of that fixture in a real account. The tests that put a signature scheme in the
//! slots bring their own.
//!
//! Transactions are built by hand, with the witnesses the library hands out, so that a test can
//! build what a wallet would not. Every controller's witness starts with the reference to its
//! caller ([`caller_at`]). A helper that takes no caller reference writes the one of the scenes
//! below: the account at input 0 and the recovery policy at input 1, each only spent. Every input
//! runs in Rusty Kaspa's script engine with covenant rules on. That is local execution, not
//! acceptance by a node.

use std::{path::Path, sync::OnceLock};

use argent_runtime::{Artifact, ArtifactValue, InputSigScript, state};
use kaa_core_account::{Account, AccountOperation::Keep, CallerRef};
use kaa_devkit_argent::{ArtifactExt, Controller, Kit};
use kaa_devkit_wallet::{Coin, Live, TransactionExt, Word};
use kaa_examples_policy_recovery_contract::{Error, Recoverable, Recovery};
/// What every crate's tests share: the engine runner, test keys and coins, deposits, and the
/// reference token.
pub use kaa_testing::*;
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput},
};

// ---------------------------------------------------------------------------
// Compiled
// ---------------------------------------------------------------------------

/// The script of the recovery policy.
pub fn scripts() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        Recoverable::CONTRACTS.compile(tempfile::tempdir().unwrap().path()).unwrap()
    })
}

/// The fixture, compiled as an app of its own.
pub fn open_fixture() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts/open.ag");
        argent::build_file(source, directory.path().join("open")).unwrap()
    })
}

/// The script in a kit that also knows the fixture.
pub fn kit() -> Kit<'static> {
    Kit::new(&[scripts(), open_fixture()]).unwrap()
}

// ---------------------------------------------------------------------------
// The fixture that checks nothing
// ---------------------------------------------------------------------------

/// The live output of the fixture: it agrees to every transaction.
#[derive(Clone, Debug)]
pub struct Fixture {
    /// Its covenant ID.
    pub id: Hash,
    /// The output it stands in.
    pub coin: Coin,
    /// The state it holds, which only tells two fixtures apart.
    pub tag: Word,
}

impl Fixture {
    /// Fund a fixture output and return it verified.
    pub fn open(kit: &Kit<'_>, tag: u8) -> Self {
        Self::funded_by(kit, tag, &Coin::funding(tag, 1, RESERVE + FEE))
    }

    /// Another output of the same script, with the same tag and the same value, funded by another
    /// coin. It is another lineage: nothing but its covenant ID tells it from `self`.
    pub fn twin(&self, kit: &Kit<'_>) -> Self {
        let twin = Self::funded_by(kit, self.tag[0], &Coin::funding(self.tag[0], 6, RESERVE + FEE));
        assert_eq!(twin.coin.utxo.script_public_key, self.coin.utxo.script_public_key);
        assert_ne!(twin.id, self.id);
        twin
    }

    /// As an input beside the recovery policy at input 1, which asks it about a spend.
    pub fn input(&self) -> Extra {
        self.input_asked(caller_at(AT_CONTROLLER, false))
    }

    /// As an input beside the caller that `caller_ref` names. The witness holds nothing else: the
    /// fixture answers every caller.
    pub fn input_asked(&self, caller_ref: CallerRef) -> Extra {
        let args = [ArtifactValue::Bytes(caller_ref.number().to_vec())];
        let signature_script = open_fixture()
            .entry_signature_script(OPEN_CONTRACT, state! { tag: self.tag }, "spend", &args)
            .unwrap();
        Extra { coin: self.coin.clone(), signature_script }
    }

    /// Its successor, admitted by input `input`.
    pub fn output(&self, input: usize) -> TransactionOutput {
        self.coin.back(self.coin.utxo.script_public_key.clone(), self.id, input)
    }

    /// The fixture after a transaction that returns it as output `index`.
    pub fn successor(&self, tx: &Transaction, index: usize) -> Self {
        let coin = Coin::from_output(tx, index as u32).unwrap();
        assert_eq!(coin.utxo.covenant_id, Some(self.id));
        Self { id: self.id, coin, tag: self.tag }
    }

    /// A fixture output holding 32 bytes of `tag`, funded by `coin` and verified.
    fn funded_by(kit: &Kit<'_>, tag: u8, coin: &Coin) -> Self {
        let word = [tag; 32];
        let script = kit.script_public_key_for_actor(OPEN, state! { tag: word }).unwrap();
        let tx =
            kit.genesis(coin, InputSigScript::ordinary(), script.clone(), RESERVE, &[]).unwrap();
        let (id, coin) = tx.verify_singleton_genesis(&script).unwrap();
        Self { id, coin, tag: word }
    }
}

// ---------------------------------------------------------------------------
// Openings
// ---------------------------------------------------------------------------

/// Fund a recovery policy that names `spend` and `recovery`, and return it verified.
pub fn open_recoverable(
    kit: &Kit<'_>,
    tag: u8,
    spend: Hash,
    recovery: Recovery,
) -> Live<Recoverable> {
    kit.open(tag, 2, Recoverable { spend, recovery })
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
pub fn open_recoverable_unchecked(
    kit: &Kit<'_>,
    tag: u8,
    state: Recoverable,
) -> (Transaction, Live<Recoverable>) {
    let opening = kit
        .genesis(
            &Coin::funding(tag, 2, RESERVE + FEE),
            InputSigScript::ordinary(),
            kit.script_public_key_for_actor(Recoverable::ACTOR, state.values()).unwrap(),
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

/// A recovery policy as an input of a transaction built by hand.
pub trait ExtraExt {
    /// A recovery policy on its spend path, beside the account at input 0, which is only spent.
    fn spending(kit: &Kit<'_>, controller: &Live<Recoverable>) -> Extra {
        Self::spending_asked(kit, controller, caller_at(AT_ACCOUNT, false))
    }

    /// A recovery policy on its spend path, beside the caller that `caller_ref` names. The witness
    /// holds nothing else.
    fn spending_asked(
        kit: &Kit<'_>,
        controller: &Live<Recoverable>,
        caller_ref: CallerRef,
    ) -> Extra {
        Extra {
            signature_script: controller.state.spend_signature_script(kit, &caller_ref).unwrap(),
            coin: controller.coin.clone(),
        }
    }

    /// A recovery policy on its recovery path, beside the account at input 0, which is only spent.
    /// The witness holds the two names of `next`.
    fn recovering(kit: &Kit<'_>, controller: &Live<Recoverable>, next: &Recoverable) -> Extra {
        Self::recovering_asked(kit, controller, next, caller_at(AT_ACCOUNT, false))
    }

    /// A recovery policy on its recovery path, beside the caller that `caller_ref` names.
    fn recovering_asked(
        kit: &Kit<'_>,
        controller: &Live<Recoverable>,
        next: &Recoverable,
        caller_ref: CallerRef,
    ) -> Extra {
        Extra {
            signature_script: controller
                .state
                .recovery_signature_script(kit, &caller_ref, next)
                .unwrap(),
            coin: controller.coin.clone(),
        }
    }
}

impl ExtraExt for Extra {}

/// A payment of the whole of `coin`, less the fee, to whoever builds it. The account is input 0,
/// `controller` takes its spend path at input 1, `beside` stands at input 2 if there is one, asked
/// about a spend by input 1, and the coin is the last input. Each of the first three comes back at
/// the output of its index, and the payment is the last output.
pub fn payment(
    kit: &Kit<'_>,
    account: &Live<Account>,
    controller: &Live<Recoverable>,
    beside: Option<&Fixture>,
    coin: &Coin,
) -> Layout {
    let mut pairs = vec![
        (
            Extra::account(account, Keep),
            account.successor_output(&account.state, AT_ACCOUNT).unwrap(),
        ),
        (Extra::spending(kit, controller), controller.back(kit, &controller.state, AT_CONTROLLER)),
    ];
    if let Some(beside) = beside {
        pairs.push((beside.input(), beside.output(AT_NAMED)));
    }
    pairs.push((Extra::address(account.id, coin.clone()), pay(coin.utxo.amount - FEE)));
    Layout::paired(pairs)
}

/// The same payment by an account that names a fixture output directly: the account is input 0,
/// `controller` is input 1, and the coin is the last input. No recovery policy is in the
/// transaction.
pub fn direct_payment(account: &Live<Account>, controller: &Fixture, coin: &Coin) -> Layout {
    Layout::paired(vec![
        (
            Extra::account(account, Keep),
            account.successor_output(&account.state, AT_ACCOUNT).unwrap(),
        ),
        (controller.input_asked(caller_at(AT_ACCOUNT, false)), controller.output(AT_CONTROLLER)),
        (Extra::address(account.id, coin.clone()), pay(coin.utxo.amount - FEE)),
    ])
}

/// A coin of whoever builds a transaction, and its change: what pays the fee where no coin does.
pub fn payer() -> (Extra, TransactionOutput) {
    (Extra::ordinary(Coin::ordinary(0xee, KAS)), pay(KAS - FEE))
}

// ---------------------------------------------------------------------------
// One account behind one recovery policy
// ---------------------------------------------------------------------------

/// An account that names a recovery policy, which names one fixture output for spending and another
/// for recovery. A third fixture output is named by nobody. The account holds one coin of 10 KAS.
pub struct Scene {
    /// The script in a kit that also knows the fixture.
    pub kit: Kit<'static>,
    /// The account.
    pub account: Live<Account>,
    /// The recovery policy the account names.
    pub controller: Live<Recoverable>,
    /// The output the controller names for spending.
    pub spender: Fixture,
    /// The output the controller names for recovery.
    pub recoverer: Fixture,
    /// An output nobody names.
    pub unnamed: Fixture,
    /// The coin at the account's address.
    pub coin: Coin,
}

/// The scene.
pub fn scene() -> Scene {
    let kit = kit();
    let (spender, recoverer, unnamed) =
        (Fixture::open(&kit, 0x21), Fixture::open(&kit, 0x22), Fixture::open(&kit, 0x23));
    let controller = open_recoverable(&kit, 0x31, spender.id, Recovery::Controller(recoverer.id));
    let account = kit.open_account(0x41, controller.id);
    let coin = kit.deposit(account.id, 0x51, 10 * KAS);
    Scene { kit, account, controller, spender, recoverer, unnamed, coin }
}

impl Scene {
    /// The account as input 0, coming back as it is.
    pub fn account_in(&self) -> Extra {
        Extra::account(&self.account, Keep)
    }

    /// The account's successor as it was.
    pub fn account_out(&self) -> TransactionOutput {
        self.account.successor_output(&self.account.state, AT_ACCOUNT).unwrap()
    }

    /// The coin at the account's address as an input.
    pub fn coin_in(&self) -> Extra {
        Extra::address(self.account.id, self.coin.clone())
    }

    /// The controller's successor as it was, admitted by input 1.
    pub fn controller_out(&self) -> TransactionOutput {
        self.controller.back(&self.kit, &self.controller.state, AT_CONTROLLER)
    }

    /// [`payment`] by this account, with its controller and its coin.
    pub fn payment(&self, beside: Option<&Fixture>) -> Layout {
        payment(&self.kit, &self.account, &self.controller, beside, &self.coin)
    }

    /// A recovery that leaves the account alone. A coin of whoever builds it is input 0 and pays
    /// the fee, the controller takes its recovery path at input 1 and comes back holding `next`,
    /// and `beside` stands at input 2 if there is one, asked by input 1: about a change if `next`
    /// is not what the controller holds, and about a spend otherwise. Neither the account nor the
    /// spend controller is in the transaction.
    pub fn recovery(&self, next: &Recoverable, beside: Option<&Fixture>) -> Layout {
        let caller_ref = caller_at(AT_CONTROLLER, *next != self.controller.state);
        let mut pairs = vec![
            payer(),
            (
                Extra::recovering(&self.kit, &self.controller, next),
                self.controller.back(&self.kit, next, AT_CONTROLLER),
            ),
        ];
        if let Some(beside) = beside {
            pairs.push((beside.input_asked(caller_ref), beside.output(AT_NAMED)));
        }
        Layout::paired(pairs)
    }

    /// The names a recovery installs in most tests: `spend` in the spend slot, and the recovery
    /// controller the scene started with.
    pub fn renamed(&self, spend: Hash) -> Recoverable {
        Recoverable { spend, ..self.controller.state }
    }
}

/// Where the scenes below put the account, as an input and as an output. No script fixes a place: a
/// controller is found by its covenant ID, and a successor by its binding.
pub const AT_ACCOUNT: usize = 0;
/// Where the scenes below put the recovery policy the account names.
pub const AT_CONTROLLER: usize = 1;
/// Where the scenes below put the controller that a path asks.
pub const AT_NAMED: usize = 2;

/// The fixture that checks nothing, qualified by its app.
pub const OPEN: &str = "kaa_open_fixture::Open";
/// The fixture's contract, as its artifact names it.
const OPEN_CONTRACT: &str = "Open";
