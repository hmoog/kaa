//! An outpoint and the UTXO entry stored there.

use argent_runtime::{BuilderError, InputSigScript, execute_transaction_with_covenants};
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    hashing::covenant_id::covenant_id,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{
        CovenantBinding, MutableTransaction, ScriptPublicKey, Transaction, TransactionInput,
        TransactionOutpoint, TransactionOutput, UtxoEntry,
    },
};

use crate::{Error, Result, TransactionExt};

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
        let output = tx.outputs.get(index as usize).ok_or(Error::NoOutput(index))?;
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

    /// Spend this coin to fund one new output of `value` sompi under `script_public_key`, whatever
    /// script it is: the first output of a lineage of its own, under the covenant ID consensus
    /// derives for it. The coin is input 0, spent by `signature_script`, and the new output is
    /// output 0. `change` outputs, which belong to no covenant, follow it. The transaction is run
    /// in the script engine, and its compute budget and storage mass are committed.
    pub fn genesis(
        &self,
        signature_script: InputSigScript<'_>,
        script_public_key: ScriptPublicKey,
        value: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        let opened = TransactionOutput::new(value, script_public_key);
        let id = covenant_id(self.outpoint, std::iter::once((0, &opened)));
        let mut outputs =
            vec![TransactionOutput { covenant: Some(CovenantBinding::new(0, id)), ..opened }];
        for output in change {
            if output.covenant.is_some() {
                return Err(Error::BoundChange);
            }
            outputs.push(output.clone());
        }
        let input = TransactionInput::new_with_compute_budget(self.outpoint, vec![], 0, 0);
        let entries = vec![self.utxo.clone()];
        let unsigned = MutableTransaction::with_entries(
            Transaction::new(
                TX_VERSION_TOCCATA,
                vec![input],
                outputs,
                0,
                SUBNETWORK_ID_NATIVE,
                0,
                vec![],
            ),
            entries.clone(),
        );
        let witness = match signature_script {
            InputSigScript::Static(script) => script,
            InputSigScript::WithTransaction(build) => build(&unsigned, 0).map_err(|source| {
                BuilderError::InputSigScriptCallback { input_index: 0, source }
            })?,
        };
        let mut tx = unsigned.tx;
        tx.inputs[0].signature_script = witness;
        execute_transaction_with_covenants(&mut tx, entries.clone())?;
        tx.commit_storage_mass(&entries)?;
        Ok(tx)
    }

    /// The coin's successor in `tx`, which spends it as the covenant `id`: the one output that
    /// carries `id`, bound to the coin's input, wherever it stands.
    pub fn successor(&self, tx: &Transaction, id: Hash) -> Result<Self> {
        let input = tx.input_index(&self.outpoint)?;
        Self::from_output(tx, u32::try_from(Self::continued_at(&tx.outputs, input, id)?)?)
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

    /// Whether this is a live output of the covenant `id` under `script`.
    pub fn check_live(&self, id: Hash, script: &ScriptPublicKey) -> Result<()> {
        if self.utxo.covenant_id != Some(id) || id == Hash::default() {
            return Err(Error::WrongCovenant(id));
        }
        if self.utxo.script_public_key != *script {
            return Err(Error::WrongState(id));
        }
        Ok(())
    }

    /// Where the successor of the covenant `id` spent at input `input` stands among `outputs`: the
    /// one output bound to that input under `id`, at whatever index. Refused unless exactly one
    /// output carries `id` and it is bound to `input`.
    pub(crate) fn continued_at(
        outputs: &[TransactionOutput],
        input: usize,
        id: Hash,
    ) -> Result<usize> {
        let carries =
            |at: &usize| outputs[*at].covenant.is_some_and(|binding| binding.covenant_id == id);
        let carrying: Vec<usize> = (0..outputs.len()).filter(carries).collect();
        let [at] = carrying[..] else {
            return Err(Error::Successors { id, input, count: carrying.len() });
        };
        if outputs[at].covenant.map(|binding| usize::from(binding.authorizing_input)) != Some(input)
        {
            return Err(Error::SuccessorUnbound { id, output: at, input });
        }
        Ok(at)
    }
}
