//! One policy on a spend's path, taken through one of its entries.

use kaa_core_account::CallerRef;
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction, TransactionOutput},
};

use crate::{Coin, Error, Live, Policy, Result};

/// One policy on a spend's path, taken through one of its entries: a controller on the way from the
/// account to the sigscheme that signs. The account names it, or the policy before it does, and it
/// asks the controller that follows.
///
/// A policy checks no signature, so the signature script that spends it is complete before anything
/// is signed, but for the reference to its caller. Only [`Live::call`] makes one, from a live
/// output that is what it claims to be and from what the policy's crate says of the call
/// ([`Policy`]), so what it holds agrees.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicyCall {
    /// Its covenant ID: what the account or the policy before it names.
    pub(crate) id: Hash,
    /// The coin of its live output.
    pub(crate) coin: Coin,
    /// The signature script that spends it, without the caller reference ([`CallerRef`]) it starts
    /// with.
    pub(crate) signature_script_after_caller_ref: Vec<u8>,
    /// The script public key of its successor.
    pub(crate) next_script_public_key: ScriptPublicKey,
    /// Whether the entry the witness takes answers a caller that is changed.
    pub(crate) answers_change: bool,
    /// The controller the policy's script asks: the next policy on the way to the controller that
    /// signs, or that controller.
    pub(crate) asks: Hash,
    /// The covenant IDs the policy's successor names.
    pub(crate) names: Vec<Hash>,
}

impl PolicyCall {
    /// The live policy `policy` taken through `call`, which leaves it holding `next`.
    pub(crate) fn new<P: Policy>(policy: &Live<P>, call: &P::Call, next: &P) -> Result<Self> {
        let arguments = policy.state.arguments(call)?;
        Ok(Self {
            id: policy.id,
            coin: policy.coin.clone(),
            signature_script_after_caller_ref: policy
                .state
                .signature_script_after_caller_ref(P::entry(call), &arguments)?,
            next_script_public_key: next.script_public_key()?,
            answers_change: P::answers_change(call),
            asks: policy.state.asks(call)?,
            names: next.names(),
        })
    }

    /// Its covenant ID: what the account or the policy before it names.
    pub fn id(&self) -> Hash {
        self.id
    }

    /// The coin of its live output.
    pub fn coin(&self) -> &Coin {
        &self.coin
    }

    /// Whether the call changes the policy: its successor holds another script than it does.
    pub fn changed(&self) -> bool {
        self.next_script_public_key != self.coin.utxo.script_public_key
    }

    /// Whether the entry the witness takes answers a caller that is changed.
    pub fn answers_change(&self) -> bool {
        self.answers_change
    }

    /// The controller the policy's script asks: the next policy on the way to the controller that
    /// signs, or that controller.
    pub fn asks(&self) -> Hash {
        self.asks
    }

    /// The covenant IDs the policy's successor names.
    pub fn names(&self) -> &[Hash] {
        &self.names
    }

    /// The signature script that spends the policy beside the caller that `caller_ref` names: the
    /// reference, then the rest of its witness.
    pub fn signature_script(&self, caller_ref: &CallerRef) -> Vec<u8> {
        [caller_ref.script(), &self.signature_script_after_caller_ref].concat()
    }

    /// The successor of the policy spent at input `index`: its script and its value, bound to that
    /// input. It may stand at any output.
    pub fn successor_output(&self, index: usize) -> Result<TransactionOutput> {
        self.coin.successor_output(self.next_script_public_key.clone(), self.id, index)
    }

    /// The policy's output after the transaction `tx` that spent it: the output bound to its input,
    /// wherever it stands.
    pub fn successor(&self, tx: &Transaction) -> Result<Coin> {
        self.coin.successor(tx, self.id)
    }

    /// Whether `tx` lays the policy in at input `index`: the policy is that input, and one output
    /// is its successor, bound to that input wherever it stands.
    pub fn check_laid_in(&self, tx: &Transaction, index: usize) -> Result<()> {
        if tx.inputs.get(index).map(|input| input.previous_outpoint) != Some(self.coin.outpoint) {
            return Err(Error::NotSpentAt { outpoint: self.coin.outpoint, input: index });
        }
        Coin::continued_at(&tx.outputs, index, self.id)?;
        Ok(())
    }
}
