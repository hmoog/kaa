//! An outpoint and the UTXO entry stored there.

use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction, TransactionOutpoint, TransactionOutput, UtxoEntry},
};
use serde::{Deserialize, Serialize};

use crate::Result;

/// An outpoint and the UTXO entry stored there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coin {
    /// Where the coin is.
    pub outpoint: TransactionOutpoint,
    /// What is stored there.
    pub utxo: UtxoEntry,
}

impl Coin {
    /// TransactionOutput `index` of `tx`, with whatever covenant ID it carries.
    pub fn from_output(tx: &Transaction, index: u32) -> Result<Self> {
        let output = tx.outputs.get(index as usize).ok_or("missing transaction output")?;
        Ok(Self {
            outpoint: TransactionOutpoint::new(tx.id(), index),
            utxo: UtxoEntry::new(
                output.value,
                output.script_public_key.clone(),
                0,
                tx.is_coinbase(),
                output.covenant.map(|binding| binding.covenant_id),
            ),
        })
    }

    /// The successor in `tx` of the covenant `id` spent at input `input`, wherever it stands: see
    /// [`Coin::continued_at`]. `what` names the covenant in errors.
    pub fn continued(tx: &Transaction, input: usize, id: Hash, what: &str) -> Result<Self> {
        let index = Self::continued_at(&tx.outputs, input, id, what)?;
        Self::from_output(tx, index as u32)
    }

    /// Where the successor of the covenant `id` spent at input `input` stands among `outputs`: the
    /// one output bound to that input under `id`, at whatever index. That is the output the script
    /// engine gives the input as the first it authorizes. Refused unless exactly one output carries
    /// `id` and it is bound to `input`: every lineage of this workspace stays one output, and its
    /// scripts refuse a second.
    pub fn continued_at(
        outputs: &[TransactionOutput],
        input: usize,
        id: Hash,
        what: &str,
    ) -> Result<usize> {
        let carrying: Vec<usize> = outputs
            .iter()
            .enumerate()
            .filter(|(_, output)| output.covenant.is_some_and(|binding| binding.covenant_id == id))
            .map(|(at, _)| at)
            .collect();
        match carrying[..] {
            [] => Err(format!("no output continues the {what} spent at input {input}").into()),
            [at] if outputs[at].covenant.map(|binding| usize::from(binding.authorizing_input)) == Some(input) => Ok(at),
            [at] => Err(format!("output {at} continues the {what}, and is not bound to input {input}, where it is spent").into()),
            _ => Err(format!("{} outputs continue the {what} spent at input {input}, and a lineage stays one output", carrying.len())
                .into()),
        }
    }

    /// Whether this is a live output of the covenant `id` under `script`. The code of a controller
    /// asks this of its own output.
    pub fn check_live(&self, id: Hash, script: &ScriptPublicKey, what: &str) -> Result<()> {
        if self.utxo.covenant_id != Some(id) || id == Hash::default() {
            return Err(format!("{what} UTXO does not carry the stated covenant ID").into());
        }
        if self.utxo.script_public_key != *script {
            return Err(
                format!("{what} UTXO does not hold its script with the stated state").into()
            );
        }
        Ok(())
    }
}
