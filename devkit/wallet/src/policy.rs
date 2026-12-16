//! A policy on a spend's path, as its crate hands it out.

use kaa_core_account::Request;
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry},
};

use crate::{Coin, Result, TransactionExt};

/// A controller on the path from the account to the sigscheme that decides: the account names it,
/// or the policy before it does, and it names what follows. A sigscheme is a controller that checks
/// a signature and names no other controller.
///
/// A policy checks no signature. It asks the controller it names, which is among the inputs. So the
/// script that spends it is complete before anything is signed, but for the request of its caller.
/// The policy's own crate makes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    /// Its covenant ID: what the account or the policy before it names.
    pub id: Hash,
    /// The coin of its live output.
    pub coin: Coin,
    /// The signature script that spends it. It starts with a request ([`Request`]), which
    /// [`Policy::signature_script`] replaces with the caller's.
    pub unlock: Vec<u8>,
    /// The script of its successor.
    pub script: ScriptPublicKey,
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
    /// The signature script that spends the policy beside the caller that asks `request` of it:
    /// [`Policy::unlock`] with that request in the place of the one it starts with.
    pub fn signature_script(&self, request: &Request) -> Result<Vec<u8>> {
        let asked = request.script();
        if self.unlock.len() < asked.len() || self.unlock[0] != request.push {
            return Err("the witness of a policy starts with a request".into());
        }
        let mut signature_script = self.unlock.clone();
        signature_script[..asked.len()].copy_from_slice(asked);
        Ok(signature_script)
    }

    /// The successor of the policy spent at input `index`: its script and its value, bound to that
    /// input. It may stand at any output.
    pub fn successor_output(&self, index: usize) -> TransactionOutput {
        TransactionOutput {
            value: self.coin.utxo.amount,
            script_public_key: self.script.clone(),
            covenant: Some(CovenantBinding::new(index as u16, self.id)),
        }
    }

    /// The policy's output after a transaction that spent it at input `index`: the output bound to
    /// that input, wherever it stands.
    pub fn successor(&self, tx: &Transaction, index: usize) -> Result<Coin> {
        Coin::continued(tx, index, self.id, "policy")
    }

    /// Whether `tx`, which spends `entries` in input order, lays the policy in at input `index`:
    /// the policy is that input, and one output is its successor, bound to that input wherever it
    /// stands.
    pub fn check_laid_in(
        &self,
        tx: &Transaction,
        entries: &[UtxoEntry],
        index: usize,
    ) -> Result<()> {
        tx.check_entries(entries)?;
        if tx.inputs.get(index).map(|input| input.previous_outpoint) != Some(self.coin.outpoint) {
            return Err(format!("input {index} is not the policy laid in there").into());
        }
        Coin::continued_at(&tx.outputs, index, self.id, "policy")?;
        Ok(())
    }
}
