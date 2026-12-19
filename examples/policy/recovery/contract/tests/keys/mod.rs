//! Shared by the tests that put a real signature scheme in the slots.
//!
//! The scheme is kaa-examples-sigscheme-ots-contract: a controller that holds a chain of one-time
//! keys and is spent by a signature over the whole transaction. It is a sigscheme: it names no
//! other controller. The tests compose the two crates, each through its own library.
//!
//! Every key and seed here is a public test value.
#![allow(dead_code)]

use kaa_core_account::{Account, AccountOperation::ChangeController, CallerRef};
use kaa_core_devkit::{Coin, Controller, Live, PolicyCall, Spend, TransactionExt, Word};
use kaa_examples_policy_recovery_contract::{Recovery, RecoveryCall, RecoveryPolicy};
use kaa_examples_policy_recovery_testing::*;
use kaa_examples_sigscheme_ots_contract::{Ots, Signature};
use kaa_examples_sigscheme_ots_testing::signature_script;
/// What the tests of the one-time-signature sigscheme share: its compiled script, a chain of
/// one-time keys, and a transaction it signs.
pub use kaa_examples_sigscheme_ots_testing::{Chain, Plan};
use kaa_examples_sigscheme_ots_wallet::SigningKey;
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};

/// A key chain and the one-time-signature sigscheme that holds its next public key.
pub struct Keys {
    pub chain: Chain,
    pub sigscheme: Live<Ots>,
    /// How many keys of the chain have signed.
    pub used: usize,
}

impl Keys {
    /// Fund a controller for a chain of three keys and return it verified.
    pub fn open(tag: u8) -> Self {
        let chain = Chain::new(tag, 3);
        Self { sigscheme: fund(tag, 1, Ots { public_key: chain.head() }), chain, used: 0 }
    }

    /// These keys after `plan`, which their next key signed, confirmed in `tx`: one key on.
    pub fn after(self, plan: &Plan, tx: &Transaction) -> Self {
        let (_, sigscheme) = plan.successors(tx).unwrap();
        Self { sigscheme, used: self.used + 1, ..self }
    }

    /// The covenant ID a recovery policy names for these keys.
    pub fn id(&self) -> Hash {
        self.sigscheme.id
    }

    /// A transaction of `account` that the next key of this chain signs: the controllers of `path`
    /// stand between the account and this chain's controller, and the account comes back as it is.
    pub fn plan(
        &self,
        account: &Live<Account>,
        path: Vec<PolicyCall>,
        coins: Vec<Coin>,
        outputs: Vec<TransactionOutput>,
    ) -> Plan {
        let next = Ots { public_key: self.chain.after(self.used) };
        Plan::new(Spend::new(account, &self.sigscheme, next).path(path).coins(coins))
            .outputs(outputs)
    }

    /// `plan` signed by the next key and assembled by the signing library, with the spent entries.
    /// The library runs every input when it assembles, so this is for a transaction that passes.
    pub fn signed(&self, plan: &Plan) -> (Transaction, Vec<UtxoEntry>) {
        (plan.assemble(&self.signature(plan)).unwrap(), plan.entries())
    }

    /// The next key's signature over `plan`.
    pub fn signature(&self, plan: &Plan) -> Signature {
        self.key().sign(&plan.message().unwrap().sighash)
    }

    /// `plan` signed by the next key and built by hand, with nothing run. For a transaction that an
    /// input refuses: the library does not assemble one, and a test says which input it is. The
    /// signed hash is [`unchecked`]'s, so this signs a plan the library refuses to sign as well, to
    /// show what the scripts do with it.
    pub fn signed_unrun(&self, plan: &Plan) -> (Transaction, Vec<UtxoEntry>) {
        self.signed_unrun_over(plan, plan.unsigned().unwrap().outputs)
    }

    /// [`Keys::signed_unrun`] with `outputs` in place of the plan's: for a transaction the signing
    /// library does not lay out, with the next key's signature over exactly that transaction.
    pub fn signed_unrun_over(
        &self,
        plan: &Plan,
        outputs: Vec<TransactionOutput>,
    ) -> (Transaction, Vec<UtxoEntry>) {
        let (unsigned, entries) = self.built_over(plan, &outputs, None);
        let m = unsigned.signing_hash(&entries, plan.sigscheme_index()).unwrap();
        let (tx, entries) = self.built_over(plan, &outputs, Some(&self.key().sign(&m)));
        // The signature is over exactly this transaction.
        assert_eq!(tx.signing_hash(&entries, plan.sigscheme_index()).unwrap(), m);
        (tx, entries)
    }

    /// `plan` built by hand, input for input and output for output what the signing library would
    /// build, with `signature` in the witness of this chain's controller whatever it was made for.
    /// Every controller receives the reference to the input before it, as the library writes it: as
    /// changed if the account is changed or a policy before it is. Nothing is run.
    pub fn built_with(&self, plan: &Plan, signature: &Signature) -> (Transaction, Vec<UtxoEntry>) {
        self.built_over(plan, &plan.unsigned().unwrap().outputs, Some(signature))
    }

    /// [`Keys::built_with`] with `outputs` in place of the plan's, and with `signature` in the
    /// witness of this chain's controller if there is one: without it that witness is empty, as in
    /// the transaction a key signs.
    fn built_over(
        &self,
        plan: &Plan,
        outputs: &[TransactionOutput],
        signature: Option<&Signature>,
    ) -> (Transaction, Vec<UtxoEntry>) {
        assert!(
            plan.transfers.is_empty() && plan.lock_time == 0,
            "built by hand without tokens and without a lock time"
        );
        let next = plan.next_account().unwrap().unwrap();
        // Each input where the signing library puts it, with the reference to the input before it.
        let mut changed = next.controller != plan.account.state.controller;
        let mut inputs = vec![None; plan.sigscheme_index()];
        inputs[plan.account_index()] =
            Some(Input::account(&plan.account, ChangeController(next.controller)));
        let mut caller = plan.account_index();
        for (policy, at) in plan.path.iter().zip(plan.policy_indexes()) {
            let signature_script = policy.signature_script(&caller_at(caller, changed));
            inputs[at] = Some(Input { coin: policy.coin().clone(), signature_script });
            changed |= policy.changed();
            caller = at;
        }
        let caller_ref = caller_at(caller, changed);
        let mut inputs: Vec<Input> = inputs.into_iter().map(Option::unwrap).collect();
        inputs.push(Input { coin: plan.sigscheme.coin.clone(), signature_script: vec![] });
        inputs.extend(plan.coins.iter().map(|coin| Input::address(plan.account.id, coin.clone())));
        let (mut tx, entries) = raw(&inputs, outputs);
        assert_eq!(entries, plan.entries());
        if let Some(signature) = signature {
            tx.inputs[plan.sigscheme_index()].signature_script = signature_script(
                &plan.sigscheme.state,
                &caller_ref,
                plan.next_state.public_key,
                signature,
            )
            .unwrap();
            tx.finalize();
        }
        (tx, entries)
    }

    /// Sign exactly `tx` with the next key, as a careless or coerced holder of the chain might, and
    /// write the witness of this chain's controller at input `index`, which starts with
    /// `caller_ref`: the reference to the input that names this controller. For a transaction the
    /// signing library would not assemble.
    pub fn sign_exactly(
        &self,
        tx: &mut Transaction,
        entries: &[UtxoEntry],
        index: usize,
        caller_ref: CallerRef,
    ) {
        let next_public_key = self.chain.after(self.used);
        let signature = self.key().sign(&tx.signing_hash(entries, index).unwrap());
        tx.inputs[index].signature_script =
            signature_script(&self.sigscheme.state, &caller_ref, next_public_key, &signature)
                .unwrap();
        tx.finalize();
    }

    /// This chain's controller as an input with no witness yet, and its successor one key on at
    /// output `index`: the parts of a transaction built by hand, for [`Keys::sign_exactly`].
    pub fn by_hand(&self, index: usize) -> (Input, TransactionOutput) {
        let script = Ots { public_key: self.chain.after(self.used) }.script_public_key().unwrap();
        (
            Input { coin: self.sigscheme.coin.clone(), signature_script: vec![] },
            self.sigscheme.coin.back(script, self.sigscheme.id, index),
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
    pub controller: Live<RecoveryPolicy>,
}

impl Level {
    /// Fund a key chain and the recovery policy that names it and `below`, and return both
    /// verified.
    pub fn open(tag: u8, below: Recovery) -> Self {
        let keys = Keys::open(tag);
        let controller = open_policy(tag, keys.id(), below);
        Self { keys, controller }
    }

    /// The level on its recovery path, coming back naming `fresh` for spending and its recovery
    /// controller as before.
    pub fn renamed(&self, fresh: &Keys) -> (RecoveryPolicy, PolicyCall) {
        let next = RecoveryPolicy { spend: fresh.id(), ..self.controller.state };
        (next, repaired(&self.controller, &next))
    }
}

/// What the key signs for `plan`, without the library's checks: the signing hash of the
/// controller's input in the transaction the library lays out. For a plan the library refuses, to
/// show that the scripts refuse it too.
pub fn unchecked(plan: &Plan) -> Word {
    plan.unsigned().unwrap().signing_hash(&plan.entries(), plan.sigscheme_index()).unwrap()
}

/// `controller` as a policy on its spend path.
pub fn agreeing(controller: &Live<RecoveryPolicy>) -> PolicyCall {
    controller.call(RecoveryCall::Spend).unwrap()
}

/// `controller` as a policy on its recovery path, coming back naming `next`.
pub fn repaired(controller: &Live<RecoveryPolicy>, next: &RecoveryPolicy) -> PolicyCall {
    controller.call(RecoveryCall::Recover(*next)).unwrap()
}

/// `controller` as a policy on its recovery path, coming back as it is: it passes what it is asked
/// on to its recovery controller.
pub fn passing(controller: &Live<RecoveryPolicy>) -> PolicyCall {
    repaired(controller, &controller.state)
}
