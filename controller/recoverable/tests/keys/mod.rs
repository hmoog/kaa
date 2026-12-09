//! Shared by the tests that put a real signature scheme in the slots.
//!
//! The scheme is kaa-controller-ots: a controller that holds a chain of
//! one-time keys and is spent by a signature over the whole transaction.
//! It is an endpoint. It names nobody and knows nothing of this
//! package, and this package's library knows nothing of it. It is a
//! dev-dependency here: the tests compose the two, each through its own
//! library, and that is all the wiring there is.
//!
//! Every key and seed here is a public test value.
#![allow(dead_code)]

use std::sync::OnceLock;

use kaa_account::{Account, Coin, Controller, Output, Step, Word, spend::signing_hash};
use kaa_controller_ots::{self as ots, Kit, OtsController, OtsState, Signature, SigningKey, Spend, SpendMessage, link};
use kaa_controller_recoverable::{Recoverable, RecoverableState};
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};

use crate::common::*;

pub fn ots_scripts() -> &'static ots::Scripts {
    static BUILT: OnceLock<ots::Scripts> = OnceLock::new();
    BUILT.get_or_init(|| ots::Scripts::compile(tempfile::tempdir().unwrap().path()).unwrap())
}

/// One kit of each library over the same apps: the framework's two, this
/// package's two and the one-time-signature controller. Each library
/// takes its own kit. A script is the same bytes through either.
pub struct Kits {
    pub rec: Kit<'static>,
    pub ots: Kit<'static>,
}

pub fn kits() -> Kits {
    Kits {
        rec: scripts().kit(framework(), &ots_scripts().apps()).unwrap(),
        ots: ots_scripts().kit(framework(), &scripts().apps()).unwrap(),
    }
}

/// A chain of one-time keys built from fixed seeds. Key 0 signs first,
/// and the last key is terminal: its guard commits to a zero predecessor.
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
            previous = link(previous, SigningKey::from_seed(*seed).public_key());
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

/// Fund a one-time-signature controller holding `guard` and return it
/// verified.
pub fn open_signer(kits: &Kits, tag: u8, guard: Word) -> OtsController {
    let state = OtsState { guard };
    let tx = OtsController::genesis(&kits.ots, &funding(tag, 1, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
    OtsController::verify_genesis(&tx, &kits.ots, &state).unwrap()
}

/// A key chain and the one-time-signature controller that holds its next
/// guard.
pub struct Keys {
    pub chain: Chain,
    pub signer: OtsController,
    /// How many keys of the chain have signed.
    pub used: usize,
}

impl Keys {
    /// Fund a controller for a chain of three keys and return it verified.
    pub fn open(kits: &Kits, tag: u8) -> Self {
        let chain = Chain::new(tag, 3);
        Self { signer: open_signer(kits, tag, chain.head()), chain, used: 0 }
    }

    /// These keys after `plan`, which their next key signed, confirmed in
    /// `tx`: one key on.
    pub fn after(self, plan: &Spend, tx: &Transaction) -> Self {
        let (_, signer) = plan.successors(tx).unwrap();
        Self { signer, used: self.used + 1, ..self }
    }

    fn key(&self) -> SigningKey {
        self.chain.key(self.used)
    }

    /// The covenant ID a recoverable controller names for these keys.
    pub fn id(&self) -> Hash {
        self.signer.id
    }

    /// A transaction of `account` that the next key of this chain signs:
    /// the controllers of `path` stand between the account and this
    /// chain's controller, and the account comes back as it is.
    ///
    /// The plan says it is a repair whenever a step comes back changed.
    /// The signing library refuses a changed step otherwise, and most
    /// tests here ask what the scripts do, not the library.
    pub fn plan(&self, account: &Account, path: Vec<Step>, assets: Vec<Coin>, outputs: Vec<Output>) -> Spend {
        Spend {
            account: account.clone(),
            repair: path.iter().any(Step::changed),
            path,
            signer: self.signer.clone(),
            next_controller: None,
            next: OtsState { guard: self.chain.after(self.used) },
            assets,
            outputs,
            transfers: vec![],
            lock_time: 0,
            beside: vec![],
        }
    }

    /// `plan` signed by the next key and assembled by the signing
    /// library, with the spent entries. The library runs every input
    /// when it assembles, so this is for a transaction that passes.
    pub fn signed(&self, kits: &Kits, plan: &Spend) -> (Transaction, Vec<UtxoEntry>) {
        (plan.assemble(&kits.ots, &self.signature(kits, plan)).unwrap(), plan.entries())
    }

    /// The next key's signature over `plan`.
    pub fn signature(&self, kits: &Kits, plan: &Spend) -> Signature {
        self.key().sign_v2(&plan.message(&kits.ots).unwrap().bytes().unwrap())
    }

    /// `plan` signed by the next key and built by hand, with nothing run.
    /// For a transaction that an input refuses: the library does not
    /// assemble one, and a test says which input it is. The message is
    /// [`unchecked`]'s, so this signs a plan the library refuses to sign
    /// as well, to show what the scripts do with it.
    pub fn signed_unrun(&self, kits: &Kits, plan: &Spend) -> (Transaction, Vec<UtxoEntry>) {
        let message = unchecked(kits, plan);
        let (tx, entries) = self.built_with(kits, plan, &self.key().sign_v2(&message.bytes().unwrap()));
        // The signature is over exactly this transaction.
        assert_eq!(signing_hash(&tx, &entries, plan.signer_index()).unwrap(), message.sighash);
        (tx, entries)
    }

    /// `plan` built by hand, input for input and output for output what
    /// the signing library would build, with `signature` in the witness
    /// of this chain's controller whatever it was made for. Beside it the
    /// witness carries this transaction's own signing hash as `m` and the
    /// helper signature over it. Nothing is run.
    pub fn built_with(&self, kits: &Kits, plan: &Spend, signature: &Signature) -> (Transaction, Vec<UtxoEntry>) {
        assert!(plan.transfers.is_empty() && plan.lock_time == 0, "built by hand without tokens and without a lock time");
        let kit = &kits.ots;
        let next = plan.account_next().unwrap();
        // Each input where the signing library puts it.
        let mut inputs = vec![None; plan.signer_index()];
        inputs[plan.account_index()] = Some(Extra::account(&kits.rec, &plan.account, next.controller));
        for (step, at) in plan.path.iter().zip(plan.step_indexes()) {
            inputs[at] = Some(Extra { coin: step.coin.clone(), unlock: step.unlock.clone() });
        }
        for (beside, at) in plan.beside.iter().zip(plan.beside_indexes()) {
            inputs[at] = Some(Extra::account(&kits.rec, &beside.account, beside.next().unwrap().controller));
        }
        let mut inputs: Vec<Extra> = inputs.into_iter().map(Option::unwrap).collect();
        inputs.push(Extra { coin: plan.signer.coin.clone(), unlock: vec![] });
        inputs.extend(plan.assets.iter().map(|asset| Extra::asset(&kits.rec, plan.account.id, asset.clone())));
        for beside in &plan.beside {
            inputs.extend(beside.assets.iter().map(|asset| Extra::asset(&kits.rec, beside.account.id, asset.clone())));
        }
        let (mut tx, entries) = raw(&inputs, &plan.unsigned(kit).unwrap().outputs);
        assert_eq!(entries, plan.entries());
        let at = plan.signer_index();
        let m = signing_hash(&tx, &entries, at).unwrap();
        tx.inputs[at].signature_script =
            OtsController::unlock(kit, &plan.signer.state, plan.account_index(), plan.next.guard, signature, m).unwrap();
        tx.finalize();
        (tx, entries)
    }

    /// Sign exactly `tx` with the next key, as a careless or coerced
    /// holder of the chain might, for the account at input `account`, and
    /// write the witness of this chain's controller at input `index`. For
    /// a transaction the signing library would not assemble.
    pub fn sign_exactly(&self, kits: &Kits, tx: &mut Transaction, entries: &[UtxoEntry], index: usize, account: usize) {
        let kit = &kits.ots;
        let previous = self.chain.after(self.used);
        let m = signing_hash(tx, entries, index).unwrap();
        let message = SpendMessage {
            controller_id: self.signer.id.as_bytes(),
            // Whatever stands at that input takes the account's place.
            account_id: entries[account].covenant_id.unwrap_or_default().as_bytes(),
            guard: self.signer.state.guard,
            previous,
            sighash: m,
        };
        let signature = self.key().sign_v2(&message.bytes().unwrap());
        tx.inputs[index].signature_script = OtsController::unlock(kit, &self.signer.state, account, previous, &signature, m).unwrap();
        tx.finalize();
    }

    /// This chain's controller as an input with no witness yet, and its
    /// successor one key on at output `index`: the parts of a transaction
    /// built by hand, for [`Keys::sign_exactly`].
    pub fn by_hand(&self, kits: &Kits, index: usize) -> (Extra, TransactionOutput) {
        let script = OtsController::script(&kits.ots, &OtsState { guard: self.chain.after(self.used) }).unwrap();
        (Extra { coin: self.signer.coin.clone(), unlock: vec![] }, back(&self.signer.coin, script, self.signer.id, index))
    }
}

/// `value` at the account's receive address.
pub fn to_the_account(kits: &Kits, account: &Account, value: u64) -> Output {
    Output::unbound(value, kits.rec.asset_script(account.id).unwrap())
}

/// `value` to whoever built the transaction.
pub fn paid_out(value: u64) -> Output {
    Output::unbound(value, ordinary_script())
}

/// A recoverable controller that names `spend` and `recovery`, opened and
/// verified.
pub fn recoverable(kits: &Kits, tag: u8, spend: Hash, recovery: Hash) -> Recoverable {
    open_recoverable(&kits.rec, tag, spend, recovery)
}

/// The message of `plan` as [`Spend::message`] makes it, without the
/// library's checks: the fields it signs and the signing hash of the
/// transaction the library lays out. For a plan the library refuses, to
/// show that the scripts refuse it too.
pub fn unchecked(kits: &Kits, plan: &Spend) -> SpendMessage {
    SpendMessage {
        controller_id: plan.signer.id.as_bytes(),
        account_id: plan.account.id.as_bytes(),
        guard: plan.signer.state.guard,
        previous: plan.next.guard,
        sighash: signing_hash(&plan.unsigned(&kits.ots).unwrap(), &plan.entries(), plan.signer_index()).unwrap(),
    }
}

/// `controller` as a step on its spend path.
pub fn agreeing(kits: &Kits, controller: &Recoverable) -> Step {
    controller.spend_step(&kits.rec).unwrap()
}

/// `controller` as a step on its recovery path, coming back naming `next`.
pub fn repaired(kits: &Kits, controller: &Recoverable, next: &RecoverableState) -> Step {
    controller.recovery_step(&kits.rec, next).unwrap()
}
