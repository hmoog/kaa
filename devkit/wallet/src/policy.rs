//! A policy on a spend's path.

use kaa_core_account::CallerRef;
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction, TransactionOutput},
};

use crate::{Coin, Result};

/// A controller on the path from the account to the sigscheme that decides: the account names it,
/// or the policy before it does, and it names what follows. A sigscheme is a controller that checks
/// a signature and names no other controller.
///
/// A policy checks no signature. It asks the controller it names, which is among the inputs. So the
/// signature script that spends it is complete before anything is signed, but for the reference to
/// its caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    /// Its covenant ID: what the account or the policy before it names.
    pub id: Hash,
    /// The coin of its live output.
    pub coin: Coin,
    /// The signature script that spends it, without the caller reference ([`CallerRef`]) it starts
    /// with.
    pub signature_script_after_caller_ref: Vec<u8>,
    /// The script public key of its successor.
    pub next_script_public_key: ScriptPublicKey,
    /// Whether the policy is changed, by its own rules.
    pub changed: bool,
    /// Whether the entry the witness takes answers a caller that is changed.
    pub answers_change: bool,
    /// The controller the policy's script asks, or `None` if its library does not say: the next
    /// policy on the way to the controller that signs, or that controller.
    pub asks_for: Option<Hash>,
    /// The covenant IDs the policy's successor names, as the policy's library knows them.
    pub names: Vec<Hash>,
}

impl Policy {
    /// The signature script that spends the policy beside the caller that `caller_ref` names: the
    /// reference, then [`Policy::signature_script_after_caller_ref`].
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
        self.coin.successor(tx, self.id, "policy")
    }

    /// Whether `tx` lays the policy in at input `index`: the policy is that input, and one output
    /// is its successor, bound to that input wherever it stands.
    pub fn check_laid_in(&self, tx: &Transaction, index: usize) -> Result<()> {
        if tx.inputs.get(index).map(|input| input.previous_outpoint) != Some(self.coin.outpoint) {
            return Err(format!("input {index} is not the policy laid in there").into());
        }
        Coin::continued_at(&tx.outputs, index, self.id, "policy")?;
        Ok(())
    }
}
