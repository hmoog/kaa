//! Shared by the tests that put a real signature scheme in the slots.
//!
//! The scheme is kaa-examples-sigscheme-ots: a controller that holds a chain of one-time keys and
//! is spent by a signature over the whole transaction. It is a sigscheme. It names nobody and knows
//! nothing of this crate, and this crate's library knows nothing of it. It is a dev-dependency
//! here: the tests compose the two, each through its own library, and that is all the wiring there
//! is.
//!
//! Every key and seed here is a public test value.
#![allow(dead_code)]

use std::sync::OnceLock;

use argent_runtime::InputSigScript;
use kaa_core_account::Request;
use kaa_devkit_argent::{Compiled, Controller, Kit};
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh, Policy, Result, TransactionExt, Word};
use kaa_examples_policy_recovery::{Recoverable, RecoverableState, Recovery};
use kaa_examples_sigscheme_ots::{
    self as ots, Authorized, Ots, OtsState, Signature, SigningKey, Spend, SpendMessage, Wallet,
};
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry},
};

use crate::common::*;

/// A transaction made of one spend that a one-time-signature sigscheme signs.
pub type Plan = kaa_testing::Plan<Ots>;

/// The journal over a [`Plan`]: the plan's transaction as a context whose spend signs through the
/// journal.
pub trait WalletTestExt {
    /// [`Wallet::authorize`] for the plan's transaction.
    fn authorize_plan(&self, kit: &Kit<'_>, plan: &Plan) -> Result<Authorized>;
}

impl WalletTestExt for Wallet {
    fn authorize_plan(&self, kit: &Kit<'_>, plan: &Plan) -> Result<Authorized> {
        self.authorize(kit, &plan.context(kit, self.signer())?)
    }
}

pub fn ots_scripts() -> &'static Compiled {
    static BUILT: OnceLock<Compiled> = OnceLock::new();
    BUILT.get_or_init(|| ots::Ots::CONTRACTS.compile(tempfile::tempdir().unwrap().path()).unwrap())
}

/// One kit of each library over the same apps: the framework's two, the recovery policy and the
/// one-time-signature sigscheme. Each library takes its own kit. A script is the same bytes through
/// either.
pub struct Kits {
    pub rec: Kit<'static>,
    pub ots: Kit<'static>,
}

pub fn kits() -> Kits {
    Kits {
        rec: scripts().kit(&[&ots_scripts().artifact]).unwrap(),
        ots: ots_scripts().kit(&[&scripts().artifact]).unwrap(),
    }
}

/// A chain of one-time keys built from fixed seeds. Key 0 signs first, and the last key is
/// terminal: its guard commits to a zero predecessor.
pub struct Chain {
    pub seeds: Vec<Word>,
    pub guards: Vec<Word>,
}

impl Chain {
    pub fn new(tag: u8, length: u8) -> Self {
        let seeds: Vec<Word> = (0..length).map(|i| [tag.wrapping_add(i); 32]).collect();
        let mut guards = vec![[0; 32]; seeds.len()];
        let mut previous = [0; 32];
        for (index, seed) in seeds.iter().enumerate().rev() {
            previous = SigningKey::link(previous, SigningKey::from_seed(*seed).public_key());
            guards[index] = previous;
        }
        Self { seeds, guards }
    }

    pub fn head(&self) -> Word {
        self.guards[0]
    }

    pub fn key(&self, index: usize) -> SigningKey {
        SigningKey::from_seed(self.seeds[index])
    }

    /// The guard a spend with key `index` falls back to.
    pub fn after(&self, index: usize) -> Word {
        self.guards[index + 1]
    }
}

/// Fund a one-time-signature sigscheme holding `guard` and return it verified.
pub fn open_signer(kits: &Kits, tag: u8, guard: Word) -> Ots {
    let state = OtsState { guard };
    let tx = Ots::genesis(
        &kits.ots,
        &Coin::funding(tag, 1, RESERVE + FEE),
        InputSigScript::ordinary(),
        &state,
        RESERVE,
        &[],
    )
    .unwrap();
    Ots::verify_genesis(&tx, &kits.ots, &state).unwrap()
}

/// A key chain and the one-time-signature sigscheme that holds its next guard.
pub struct Keys {
    pub chain: Chain,
    pub signer: Ots,
    /// How many keys of the chain have signed.
    pub used: usize,
}

impl Keys {
    /// Fund a controller for a chain of three keys and return it verified.
    pub fn open(kits: &Kits, tag: u8) -> Self {
        let chain = Chain::new(tag, 3);
        Self { signer: open_signer(kits, tag, chain.head()), chain, used: 0 }
    }

    /// These keys after `plan`, which their next key signed, confirmed in `tx`: one key on.
    pub fn after(self, plan: &Plan, tx: &Transaction) -> Self {
        let (_, signer) = plan.successors(tx).unwrap();
        Self { signer, used: self.used + 1, ..self }
    }

    fn key(&self) -> SigningKey {
        self.chain.key(self.used)
    }

    /// The covenant ID a recovery policy names for these keys.
    pub fn id(&self) -> Hash {
        self.signer.id
    }

    /// A transaction of `account` that the next key of this chain signs: the controllers of `path`
    /// stand between the account and this chain's controller, and the account comes back as it is.
    pub fn plan(
        &self,
        account: &AccountCoin,
        path: Vec<Policy>,
        coins: Vec<Coin>,
        outputs: Vec<TransactionOutput>,
    ) -> Plan {
        Plan {
            spend: Spend {
                account: account.clone(),
                path,
                signer: self.signer.clone(),
                next_controller: None,
                close: false,
                next: OtsState { guard: self.chain.after(self.used) },
                coins,
                transfers: vec![],
            },
            outputs,
            lock_time: 0,
            output_order: vec![],
        }
    }

    /// `plan` signed by the next key and assembled by the signing library, with the spent entries.
    /// The library runs every input when it assembles, so this is for a transaction that passes.
    pub fn signed(&self, kits: &Kits, plan: &Plan) -> (Transaction, Vec<UtxoEntry>) {
        (plan.assemble(&kits.ots, &self.signature(kits, plan)).unwrap(), plan.entries())
    }

    /// The next key's signature over `plan`.
    pub fn signature(&self, kits: &Kits, plan: &Plan) -> Signature {
        self.key().sign(&plan.message(&kits.ots).unwrap().bytes().unwrap())
    }

    /// `plan` signed by the next key and built by hand, with nothing run. For a transaction that an
    /// input refuses: the library does not assemble one, and a test says which input it is. The
    /// message is [`unchecked`]'s, so this signs a plan the library refuses to sign as well, to
    /// show what the scripts do with it.
    pub fn signed_unrun(&self, kits: &Kits, plan: &Plan) -> (Transaction, Vec<UtxoEntry>) {
        let message = unchecked(kits, plan);
        let (tx, entries) =
            self.built_with(kits, plan, &self.key().sign(&message.bytes().unwrap()));
        // The signature is over exactly this transaction.
        assert_eq!(tx.signing_hash(&entries, plan.signer_index()).unwrap(), message.sighash);
        (tx, entries)
    }

    /// `plan` built by hand, input for input and output for output what the signing library would
    /// build, with `signature` in the witness of this chain's controller whatever it was made for.
    /// Beside it the witness carries this transaction's own signing hash as `m` and the helper
    /// signature over it. Every controller carries the request of the input before it, as the
    /// library writes it: about a change if the account is changed or a policy before it is.
    /// Nothing is run.
    pub fn built_with(
        &self,
        kits: &Kits,
        plan: &Plan,
        signature: &Signature,
    ) -> (Transaction, Vec<UtxoEntry>) {
        assert!(
            plan.transfers.is_empty() && plan.lock_time == 0,
            "built by hand without tokens and without a lock time"
        );
        let kit = &kits.ots;
        let next = plan.next_account().unwrap();
        // Each input where the signing library puts it, with the request of the input before it.
        let mut changed = next.controller != plan.account.account.controller;
        let mut inputs = vec![None; plan.signer_index()];
        inputs[plan.account_index()] = Some(Extra::account(&plan.account, next.controller));
        let mut caller = plan.account_index();
        for (policy, at) in plan.path.iter().zip(plan.policy_indexes()) {
            let unlock = policy.signature_script(&asked(caller, changed)).unwrap();
            inputs[at] = Some(Extra { coin: policy.coin.clone(), unlock });
            changed |= policy.changed;
            caller = at;
        }
        let request = asked(caller, changed);
        let mut inputs: Vec<Extra> = inputs.into_iter().map(Option::unwrap).collect();
        inputs.push(Extra { coin: plan.signer.coin.clone(), unlock: vec![] });
        inputs.extend(
            plan.coins.iter().map(|coin| Extra::address(&kits.rec, plan.account.id, coin.clone())),
        );
        let (mut tx, entries) = raw(&inputs, &plan.unsigned(kit).unwrap().outputs);
        assert_eq!(entries, plan.entries());
        let at = plan.signer_index();
        let m = tx.signing_hash(&entries, at).unwrap();
        tx.inputs[at].signature_script = Ots::unlock(
            kit,
            &plan.signer.state,
            &request,
            plan.account_index(),
            plan.next.guard,
            signature,
            m,
        )
        .unwrap();
        tx.finalize();
        (tx, entries)
    }

    /// Sign exactly `tx` with the next key, as a careless or coerced holder of the chain might, for
    /// the account at input `account`, and write the witness of this chain's controller at input
    /// `index`, which starts with `request`: the one of the input that names this controller. For
    /// a transaction the signing library would not assemble.
    pub fn sign_exactly(
        &self,
        kits: &Kits,
        tx: &mut Transaction,
        entries: &[UtxoEntry],
        index: usize,
        account: usize,
        request: Request,
    ) {
        let kit = &kits.ots;
        let previous = self.chain.after(self.used);
        let m = tx.signing_hash(entries, index).unwrap();
        let message = SpendMessage {
            controller_id: self.signer.id.as_bytes(),
            // Whatever stands at that input takes the account's place.
            account_id: entries[account].covenant_id.unwrap_or_default().as_bytes(),
            guard: self.signer.state.guard,
            previous,
            sighash: m,
        };
        let signature = self.key().sign(&message.bytes().unwrap());
        tx.inputs[index].signature_script =
            Ots::unlock(kit, &self.signer.state, &request, account, previous, &signature, m)
                .unwrap();
        tx.finalize();
    }

    /// This chain's controller as an input with no witness yet, and its successor one key on at
    /// output `index`: the parts of a transaction built by hand, for [`Keys::sign_exactly`].
    pub fn by_hand(&self, kits: &Kits, index: usize) -> (Extra, TransactionOutput) {
        let script =
            Ots::script(&kits.ots, &OtsState { guard: self.chain.after(self.used) }).unwrap();
        (
            Extra { coin: self.signer.coin.clone(), unlock: vec![] },
            self.signer.coin.back(script, self.signer.id, index),
        )
    }
}

/// `value` at the account's receive address.
pub fn to_the_account(kits: &Kits, account: &AccountCoin, value: u64) -> TransactionOutput {
    TransactionOutput::new(
        value,
        kits.rec.framework.address(account.id).unwrap().script_public_key(),
    )
}

/// `value` to whoever built the transaction.
pub fn paid_out(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ScriptPublicKey::ordinary())
}

/// A recovery policy that names `spend` and `recovery`, opened and verified.
pub fn recoverable(kits: &Kits, tag: u8, spend: Hash, recovery: Recovery) -> Recoverable {
    open_recoverable(&kits.rec, tag, spend, recovery)
}

/// The message of `plan` as [`Spend::message`] makes it, without the library's checks: the fields
/// it signs and the signing hash of the transaction the library lays out. For a plan the library
/// refuses, to show that the scripts refuse it too.
pub fn unchecked(kits: &Kits, plan: &Plan) -> SpendMessage {
    SpendMessage {
        controller_id: plan.signer.id.as_bytes(),
        account_id: plan.account.id.as_bytes(),
        guard: plan.signer.state.guard,
        previous: plan.next.guard,
        sighash: plan
            .unsigned(&kits.ots)
            .unwrap()
            .signing_hash(&plan.entries(), plan.signer_index())
            .unwrap(),
    }
}

/// `controller` as a policy on its spend path.
pub fn agreeing(kits: &Kits, controller: &Recoverable) -> Policy {
    controller.spend_policy(&kits.rec).unwrap()
}

/// `controller` as a policy on its recovery path, coming back naming `next`.
pub fn repaired(kits: &Kits, controller: &Recoverable, next: &RecoverableState) -> Policy {
    controller.recovery_policy(&kits.rec, next).unwrap()
}

/// `controller` as a policy on its recovery path, coming back as it is: it passes what it is asked
/// on to its recovery controller.
pub fn passing(kits: &Kits, controller: &Recoverable) -> Policy {
    repaired(kits, controller, &controller.state)
}
