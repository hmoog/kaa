//! Shared by the tests that put a real signature scheme in the slots.
//!
//! The scheme is kaa-examples-sigscheme-ots: a controller that holds a chain of one-time keys and
//! is spent by a signature over the whole transaction. It is a sigscheme: it names no other
//! controller. The tests compose the two crates, each through its own library.
//!
//! Every key and seed here is a public test value.
#![allow(dead_code)]

use std::sync::OnceLock;

use argent_runtime::{Artifact, ArtifactValue};
use kaa_core_account::{Account, AccountOperation::ChangeController, CallerRef};
use kaa_devkit_argent::{Controller, Kit, SigScheme, Spend};
use kaa_devkit_wallet::{Coin, Live, Policy, TransactionExt, Word};
use kaa_examples_policy_recovery::{Recoverable, RecoverableExt, Recovery};
use kaa_examples_sigscheme_ots::{Authorized, Ots, Signature, SigningKey, SpendMessage, Wallet};
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};

use crate::common::*;

/// A transaction made of one spend that a one-time-signature sigscheme signs.
pub type Plan = kaa_testing::Plan<Ots>;

/// The journal over a [`Plan`]: the plan's transaction as a context whose spend signs through the
/// journal.
pub trait WalletTestExt {
    /// [`Wallet::authorize`] for the plan's transaction.
    fn authorize_plan(
        &self,
        kit: &Kit<'_>,
        plan: &Plan,
    ) -> kaa_examples_sigscheme_ots::Result<Authorized>;
}

impl WalletTestExt for Wallet {
    fn authorize_plan(
        &self,
        kit: &Kit<'_>,
        plan: &Plan,
    ) -> kaa_examples_sigscheme_ots::Result<Authorized> {
        self.authorize(kit, &plan.context(kit, |message| Ok(self.sign_message(message)?))?)
    }
}

pub fn ots_scripts() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| Ots::CONTRACTS.compile(tempfile::tempdir().unwrap().path()).unwrap())
}

/// The kit both libraries take: over the recovery policy and the one-time-signature sigscheme.
pub fn signing_kit() -> Kit<'static> {
    Kit::new(&[scripts(), ots_scripts()]).unwrap()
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

/// The signature script that spends a sigscheme holding `state` with `signature` over a message
/// with `m` and the helper signature over `m`, beside the caller that `caller_ref` names, for the
/// account at input `account_input`, and leaves it holding the guard `previous`.
fn signature_script(
    kit: &Kit<'_>,
    state: &Ots,
    caller_ref: &CallerRef,
    account_input: usize,
    previous: Word,
    signature: &Signature,
    m: Word,
) -> Vec<u8> {
    let args = [
        ArtifactValue::Int(account_input as i64),
        ArtifactValue::Bytes(previous.to_vec()),
        ArtifactValue::Bytes(signature.salt.to_vec()),
        ArtifactValue::Bytes(signature.proof.clone()),
        ArtifactValue::Bytes(m.to_vec()),
        ArtifactValue::Bytes(Ots::helper_signature(&m).to_vec()),
    ];
    state.signature_script(kit, Ots::ENTRY, caller_ref, &args).unwrap()
}

/// A key chain and the one-time-signature sigscheme that holds its next guard.
pub struct Keys {
    pub chain: Chain,
    pub signer: Live<Ots>,
    /// How many keys of the chain have signed.
    pub used: usize,
}

impl Keys {
    /// Fund a controller for a chain of three keys and return it verified.
    pub fn open(kit: &Kit<'_>, tag: u8) -> Self {
        let chain = Chain::new(tag, 3);
        Self { signer: kit.open(tag, 1, Ots { guard: chain.head() }), chain, used: 0 }
    }

    /// These keys after `plan`, which their next key signed, confirmed in `tx`: one key on.
    pub fn after(self, plan: &Plan, tx: &Transaction) -> Self {
        let (_, signer) = plan.successors(tx).unwrap();
        Self { signer, used: self.used + 1, ..self }
    }

    /// The covenant ID a recovery policy names for these keys.
    pub fn id(&self) -> Hash {
        self.signer.id
    }

    /// A transaction of `account` that the next key of this chain signs: the controllers of `path`
    /// stand between the account and this chain's controller, and the account comes back as it is.
    pub fn plan(
        &self,
        account: &Live<Account>,
        path: Vec<Policy>,
        coins: Vec<Coin>,
        outputs: Vec<TransactionOutput>,
    ) -> Plan {
        let next = Ots { guard: self.chain.after(self.used) };
        Plan::new(Spend::new(account, &self.signer, next).path(path).coins(coins)).outputs(outputs)
    }

    /// `plan` signed by the next key and assembled by the signing library, with the spent entries.
    /// The library runs every input when it assembles, so this is for a transaction that passes.
    pub fn signed(&self, kit: &Kit<'_>, plan: &Plan) -> (Transaction, Vec<UtxoEntry>) {
        (plan.assemble(kit, &self.signature(kit, plan)).unwrap(), plan.entries())
    }

    /// The next key's signature over `plan`.
    pub fn signature(&self, kit: &Kit<'_>, plan: &Plan) -> Signature {
        self.key().sign(&plan.message(kit).unwrap().bytes().unwrap())
    }

    /// `plan` signed by the next key and built by hand, with nothing run. For a transaction that an
    /// input refuses: the library does not assemble one, and a test says which input it is. The
    /// message is [`unchecked`]'s, so this signs a plan the library refuses to sign as well, to
    /// show what the scripts do with it.
    pub fn signed_unrun(&self, kit: &Kit<'_>, plan: &Plan) -> (Transaction, Vec<UtxoEntry>) {
        let message = unchecked(kit, plan);
        let (tx, entries) = self.built_with(kit, plan, &self.key().sign(&message.bytes().unwrap()));
        // The signature is over exactly this transaction.
        assert_eq!(tx.signing_hash(&entries, plan.signer_index()).unwrap(), message.sighash);
        (tx, entries)
    }

    /// `plan` built by hand, input for input and output for output what the signing library would
    /// build, with `signature` in the witness of this chain's controller whatever it was made for.
    /// Beside it the witness carries this transaction's own signing hash as `m` and the helper
    /// signature over it. Every controller receives the reference to the input before it, as the
    /// library writes it: as changed if the account is changed or a policy before it is. Nothing is
    /// run.
    pub fn built_with(
        &self,
        kit: &Kit<'_>,
        plan: &Plan,
        signature: &Signature,
    ) -> (Transaction, Vec<UtxoEntry>) {
        assert!(
            plan.transfers.is_empty() && plan.lock_time == 0,
            "built by hand without tokens and without a lock time"
        );
        let next = plan.next_account().unwrap().unwrap();
        // Each input where the signing library puts it, with the reference to the input before it.
        let mut changed = next.controller != plan.account.state.controller;
        let mut inputs = vec![None; plan.signer_index()];
        inputs[plan.account_index()] =
            Some(Extra::account(&plan.account, ChangeController(next.controller)));
        let mut caller = plan.account_index();
        for (policy, at) in plan.path.iter().zip(plan.policy_indexes()) {
            let signature_script = policy.signature_script(&caller_at(caller, changed));
            inputs[at] = Some(Extra { coin: policy.coin.clone(), signature_script });
            changed |= policy.changed;
            caller = at;
        }
        let caller_ref = caller_at(caller, changed);
        let mut inputs: Vec<Extra> = inputs.into_iter().map(Option::unwrap).collect();
        inputs.push(Extra { coin: plan.signer.coin.clone(), signature_script: vec![] });
        inputs.extend(plan.coins.iter().map(|coin| Extra::address(plan.account.id, coin.clone())));
        let (mut tx, entries) = raw(&inputs, &plan.unsigned(kit).unwrap().outputs);
        assert_eq!(entries, plan.entries());
        let at = plan.signer_index();
        let m = tx.signing_hash(&entries, at).unwrap();
        tx.inputs[at].signature_script = signature_script(
            kit,
            &plan.signer.state,
            &caller_ref,
            plan.account_index(),
            plan.next_state.guard,
            signature,
            m,
        );
        tx.finalize();
        (tx, entries)
    }

    /// Sign exactly `tx` with the next key, as a careless or coerced holder of the chain might, for
    /// the account at input `account`, and write the witness of this chain's controller at input
    /// `index`, which starts with `caller_ref`: the reference to the input that names this
    /// controller. For a transaction the signing library would not assemble.
    pub fn sign_exactly(
        &self,
        kit: &Kit<'_>,
        tx: &mut Transaction,
        entries: &[UtxoEntry],
        index: usize,
        account: usize,
        caller_ref: CallerRef,
    ) {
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
        tx.inputs[index].signature_script = signature_script(
            kit,
            &self.signer.state,
            &caller_ref,
            account,
            previous,
            &signature,
            m,
        );
        tx.finalize();
    }

    /// This chain's controller as an input with no witness yet, and its successor one key on at
    /// output `index`: the parts of a transaction built by hand, for [`Keys::sign_exactly`].
    pub fn by_hand(&self, kit: &Kit<'_>, index: usize) -> (Extra, TransactionOutput) {
        let script = Ots { guard: self.chain.after(self.used) }.script_public_key(kit).unwrap();
        (
            Extra { coin: self.signer.coin.clone(), signature_script: vec![] },
            self.signer.coin.back(script, self.signer.id, index),
        )
    }

    fn key(&self) -> SigningKey {
        self.chain.key(self.used)
    }
}

/// One level of a chain: a key chain, and the recovery policy that names it for spending and the
/// level below for recovery.
pub struct Level {
    pub keys: Keys,
    pub controller: Live<Recoverable>,
}

impl Level {
    /// Fund a key chain and the recovery policy that names it and `below`, and return both
    /// verified.
    pub fn open(kit: &Kit<'_>, tag: u8, below: Recovery) -> Self {
        let keys = Keys::open(kit, tag);
        let controller = open_recoverable(kit, tag, keys.id(), below);
        Self { keys, controller }
    }

    /// The level on its recovery path, coming back naming `fresh` for spending and its recovery
    /// controller as before.
    pub fn renamed(&self, kit: &Kit<'_>, fresh: &Keys) -> (Recoverable, Policy) {
        let next = Recoverable { spend: fresh.id(), ..self.controller.state };
        (next, repaired(kit, &self.controller, &next))
    }
}

/// The message of `plan` as [`Plan::message`] makes it, without the library's checks: the fields it
/// signs and the signing hash of the transaction the library lays out. For a plan the library
/// refuses, to show that the scripts refuse it too.
pub fn unchecked(kit: &Kit<'_>, plan: &Plan) -> SpendMessage {
    SpendMessage {
        controller_id: plan.signer.id.as_bytes(),
        account_id: plan.account.id.as_bytes(),
        guard: plan.signer.state.guard,
        previous: plan.next_state.guard,
        sighash: plan
            .unsigned(kit)
            .unwrap()
            .signing_hash(&plan.entries(), plan.signer_index())
            .unwrap(),
    }
}

/// `controller` as a policy on its spend path.
pub fn agreeing(kit: &Kit<'_>, controller: &Live<Recoverable>) -> Policy {
    controller.spend_policy(kit).unwrap()
}

/// `controller` as a policy on its recovery path, coming back naming `next`.
pub fn repaired(kit: &Kit<'_>, controller: &Live<Recoverable>, next: &Recoverable) -> Policy {
    controller.recovery_policy(kit, next).unwrap()
}

/// `controller` as a policy on its recovery path, coming back as it is: it passes what it is asked
/// on to its recovery controller.
pub fn passing(kit: &Kit<'_>, controller: &Live<Recoverable>) -> Policy {
    repaired(kit, controller, &controller.state)
}
