//! An outpoint and the UTXO entry stored there.

use kaspa_consensus_core::{
    Hash,
    tx::{
        CovenantBinding, ScriptPublicKey, Transaction, TransactionOutpoint, TransactionOutput,
        UtxoEntry,
    },
};

use crate::{Result, TransactionExt};

/// An outpoint and the UTXO entry stored there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coin {
    /// Where the coin is.
    pub outpoint: TransactionOutpoint,
    /// What is stored there.
    pub utxo: UtxoEntry,
}

impl Coin {
    /// The coin at output `index` of `tx`, with whatever covenant ID it carries.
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

    /// The coin's successor in `tx`, which spends it as the covenant `id`: the one output that
    /// carries `id`, bound to the coin's input, wherever it stands. `what` names the covenant in
    /// errors.
    pub fn successor(&self, tx: &Transaction, id: Hash, what: &str) -> Result<Self> {
        let input = tx.input_index(&self.outpoint)?;
        Self::from_output(tx, Self::continued_at(&tx.outputs, input, id, what)? as u32)
    }

    /// Where the successor of the covenant `id` spent at input `input` stands among `outputs`: the
    /// one output bound to that input under `id`, at whatever index. Refused unless exactly one
    /// output carries `id` and it is bound to `input`.
    pub(crate) fn continued_at(
        outputs: &[TransactionOutput],
        input: usize,
        id: Hash,
        what: &str,
    ) -> Result<usize> {
        let carries =
            |at: &usize| outputs[*at].covenant.is_some_and(|binding| binding.covenant_id == id);
        let carrying: Vec<usize> = (0..outputs.len()).filter(carries).collect();
        let at = match carrying[..] {
            [at] => at,
            [] => {
                return Err(format!("no output continues the {what} spent at input {input}").into());
            }
            _ => {
                return Err(format!(
                    "{} outputs continue the {what} spent at input {input}, and a lineage stays \
                     one output",
                    carrying.len()
                )
                .into());
            }
        };
        if outputs[at].covenant.map(|binding| usize::from(binding.authorizing_input)) != Some(input)
        {
            return Err(format!(
                "output {at} continues the {what}, and is not bound to input {input}, where it is \
                 spent"
            )
            .into());
        }
        Ok(at)
    }

    /// The successor of the covenant `id` spent as this coin at input `input`: an output of the
    /// coin's value under `script`, bound to that input.
    pub fn successor_output(
        &self,
        script: ScriptPublicKey,
        id: Hash,
        input: usize,
    ) -> Result<TransactionOutput> {
        let binding = CovenantBinding::new(u16::try_from(input)?, id);
        Ok(TransactionOutput::with_covenant(self.utxo.amount, script, Some(binding)))
    }

    /// Whether this is a live output of the covenant `id` under `script`. Errors name it `what`.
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
