//! A policy on a spend's path, as its crate hands it out.

use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry},
};
use serde::{Deserialize, Serialize};

use crate::{Coin, Result};

/// A controller on the path from the account to the sigscheme that decides:
/// the account names it, or the policy before it does, and it names what
/// follows. A sigscheme is a controller that checks a signature and names
/// no other controller.
///
/// A policy checks no signature. It asks for the output it names among the
/// inputs. So the script that spends it is complete before anything is
/// signed, and the library of a sigscheme can lay a policy into the
/// transaction it signs without knowing the policy's script. The policy's
/// own crate makes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    /// Its covenant ID: what the account or the policy before it names.
    pub id: Hash,
    pub coin: Coin,
    /// The complete signature script that spends it.
    pub unlock: Vec<u8>,
    /// The script of its successor. The successor is bound to the input
    /// the policy is spent at, may stand at any output, and keeps the
    /// policy's value.
    pub script: ScriptPublicKey,
    /// Whether the policy's script asks that the input right before it come
    /// back as it was: that the first output that input authorizes, as the
    /// script engine finds it by its binding, hold the script of that
    /// input. The spend path of a recovery policy asks it, so that the
    /// account it serves, which stands there, stays. An input before it
    /// that authorizes no output, such as a coin outside every covenant,
    /// does not come back in that sense, and the script refuses it. At
    /// input 0 the script asks nothing. A library that lays the policy in
    /// refuses a layout that breaks it: see [`Policy::check_laid_in`].
    #[serde(default)]
    pub holds_input_before: bool,
    /// The controller the policy's script asks for among the inputs, as the
    /// policy's library knows it: the next policy on the way to the
    /// controller that signs, or that controller. `None` if its library
    /// does not say. A spend refuses a policy that asks for a controller
    /// the spend does not hold, and a policy on no account's way.
    #[serde(default)]
    pub asks_for: Option<Hash>,
    /// The covenant IDs the policy's successor names, as the policy's
    /// library knows them. A spend refuses a policy that comes back changed
    /// and names an account of the spend.
    #[serde(default)]
    pub names: Vec<Hash>,
}

impl Policy {
    /// The successor of the policy spent at input `index`, bound to that
    /// input, as a sigscheme that signs outputs commits to it. It may
    /// stand at any output.
    pub fn successor_output(&self, index: usize) -> TransactionOutput {
        TransactionOutput {
            value: self.coin.utxo.amount,
            script_public_key: self.script.clone(),
            covenant: Some(CovenantBinding::new(index as u16, self.id)),
        }
    }

    /// Whether the policy comes back under another script than it has: its
    /// state changes. A policy that comes back as it was leaves its
    /// controller exactly as the transaction found it. One that changes
    /// does something lasting to a controller, and whoever signs should
    /// be told so: this is all the library of a sigscheme can read off a
    /// policy it does not know.
    pub fn changed(&self) -> bool {
        self.script != self.coin.utxo.script_public_key
    }

    /// The policy's output after a transaction that spent it at input
    /// `index`: the output bound to that input, wherever it stands.
    pub fn successor(&self, tx: &Transaction, index: usize) -> Result<Coin> {
        Coin::continued(tx, index, self.id, "policy")
    }

    /// Whether `tx`, which spends `entries` in input order, lays the policy
    /// in at input `index` as its script asks: the policy is that input,
    /// one output is its successor, bound to that input wherever it
    /// stands, and a policy that holds the input before it stands at
    /// input 0 or behind a covenant input whose first authorized output
    /// holds the script that input had.
    pub fn check_laid_in(
        &self,
        tx: &Transaction,
        entries: &[UtxoEntry],
        index: usize,
    ) -> Result<()> {
        check_entries(tx, entries)?;
        if tx.inputs.get(index).map(|input| input.previous_outpoint) != Some(self.coin.outpoint) {
            return Err(format!("input {index} is not the policy laid in there").into());
        }
        Coin::continued_at(&tx.outputs, index, self.id, "policy")?;
        if self.holds_input_before && index > 0 {
            let before = &entries[index - 1];
            let Some(id) = before.covenant_id else {
                return Err(format!(
                    "the policy at input {index} holds the input before it, and that input belongs to no covenant, so it authorizes no output"
                )
                .into());
            };
            // The first output the input before authorizes, as the engine
            // finds it: bound to that input under the ID it carries.
            let first = tx.outputs.iter().find(|output| {
                output.covenant == Some(CovenantBinding::new((index - 1) as u16, id))
            });
            match first {
                None => {
                    return Err(
                        format!("the policy at input {index} holds the input before it, and that input authorizes no output").into()
                    );
                }
                Some(output) if output.script_public_key != before.script_public_key => {
                    return Err(format!(
                        "the policy at input {index} holds the input before it, and that input does not come back with its script"
                    )
                    .into());
                }
                Some(_) => {}
            }
        }
        Ok(())
    }
}

/// Whether `entries` are the UTXO entries of `tx`, one per input.
fn check_entries(tx: &Transaction, entries: &[UtxoEntry]) -> Result<()> {
    if entries.len() != tx.inputs.len() {
        return Err("every input needs its UTXO entry, in input order".into());
    }
    Ok(())
}
