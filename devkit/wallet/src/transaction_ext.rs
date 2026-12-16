//! What a wallet asks of a Kaspa transaction: whether it opens a lineage, what it signs and pays,
//! and whether it runs in Rusty Kaspa's script engine before anything is handed out.
//!
//! Running here is local execution with covenant rules on. It is not acceptance by a node: mempool
//! policy and relay are not exercised here.

use kaspa_consensus_core::{
    Hash,
    config::params::MAINNET_PARAMS,
    constants::{MAX_SOMPI, TX_VERSION_TOCCATA},
    hashing::{
        covenant_id::covenant_id,
        sighash::{SigHashReusedValuesUnsync, calc_schnorr_signature_hash},
        sighash_type::SIG_HASH_ALL,
        tx as tx_hash,
    },
    mass::{ContextualMasses, Mass, MassCalculator, ScriptUnits},
    tx::{PopulatedTransaction, ScriptPublicKey, Transaction, TransactionOutpoint, UtxoEntry},
};
use kaspa_txscript::{
    EngineCtx, EngineFlags, TxScriptEngine, caches::Cache, covenants::CovenantsContext,
};
use kaspa_txscript_errors::TxScriptError;

use crate::{Coin, Result, Word};

/// What a wallet asks of a Kaspa [`Transaction`]. `entries` are always the UTXO entries the
/// transaction spends, one per input, in input order.
pub trait TransactionExt {
    /// Whether `entries` are the transaction's UTXO entries, one per input.
    fn check_entries(&self, entries: &[UtxoEntry]) -> Result<()>;

    /// The input that spends `outpoint`. Refused unless exactly one does.
    fn input_index(&self, outpoint: &TransactionOutpoint) -> Result<usize>;

    /// The lineage this funding transaction opens: exactly one bound output, holding `script`, with
    /// the covenant ID consensus derives for a lineage that starts with it alone. Returns that ID
    /// and the output. `what` names the lineage in errors. The transaction may carry ordinary
    /// change at any index.
    fn verify_singleton_genesis(
        &self,
        script: &ScriptPublicKey,
        what: &str,
    ) -> Result<(Hash, Coin)>;

    /// The engine's signing hash of input `index`, with hash type "all": what `OpCheckSig` checks a
    /// signature against. It does not cover the witnesses, the committed compute budgets or the
    /// storage mass.
    fn signing_hash(&self, entries: &[UtxoEntry], index: usize) -> Result<Word>;

    /// Sompi the inputs hold beyond the outputs: the miner's fee. Refused for a transaction no node
    /// would accept: an outpoint spent twice, an amount out of range, or outputs beyond the inputs.
    fn fee(&self, entries: &[UtxoEntry]) -> Result<u64>;

    /// Compute and commit the contextual storage mass, then finalize the ID.
    fn commit_storage_mass(&mut self, entries: &[UtxoEntry]) -> Result<()>;

    /// Execute input `index` in Rusty Kaspa's script engine with at most `limit` script units, and
    /// return the units used.
    fn execute_input(
        &self,
        entries: &[UtxoEntry],
        index: usize,
        limit: ScriptUnits,
    ) -> std::result::Result<u64, TxScriptError>;

    /// Execute every input under the budget committed in the transaction, as a node enforces it,
    /// and return the units each used.
    fn execute(&self, entries: &[UtxoEntry]) -> std::result::Result<Vec<u64>, TxScriptError>;

    /// The default relay floor under mainnet parameters: 100 sompi per gram of the largest
    /// normalized mass, the committed storage mass included.
    fn relay_fee_floor(&self) -> u64;

    /// What a node's mempool would require: every script passes under its committed budget, and the
    /// fee reaches the default relay floor. This is the library's own arithmetic, not a node's.
    fn check_relay(&self, entries: &[UtxoEntry]) -> Result<()>;
}

impl TransactionExt for Transaction {
    fn check_entries(&self, entries: &[UtxoEntry]) -> Result<()> {
        if entries.len() != self.inputs.len() {
            return Err("every input needs its UTXO entry, in input order".into());
        }
        Ok(())
    }

    fn input_index(&self, outpoint: &TransactionOutpoint) -> Result<usize> {
        let mut index = None;
        for (at, input) in self.inputs.iter().enumerate() {
            if input.previous_outpoint == *outpoint && index.replace(at).is_some() {
                return Err(format!("{outpoint} is spent twice").into());
            }
        }
        index.ok_or_else(|| format!("no input spends {outpoint}").into())
    }

    fn verify_singleton_genesis(
        &self,
        script: &ScriptPublicKey,
        what: &str,
    ) -> Result<(Hash, Coin)> {
        if self.version != TX_VERSION_TOCCATA || self.is_coinbase() {
            return Err("expected an ordinary Toccata funding transaction".into());
        }

        // Exactly one bound output, holding the script.
        let mut bound =
            self.outputs.iter().enumerate().filter_map(|(index, output)| {
                output.covenant.map(|binding| (index, output, binding))
            });
        let (index, output, binding) = bound.next().ok_or("missing genesis covenant output")?;
        if bound.next().is_some() {
            return Err(format!("{what} genesis requires exactly one bound output").into());
        }
        if output.value == 0 || output.value > MAX_SOMPI {
            return Err(format!("invalid {what} reserve").into());
        }
        if output.script_public_key != *script {
            return Err(format!("genesis output is not the trusted {what} with this state").into());
        }

        // Its covenant ID opens a lineage with it alone.
        let input = self
            .inputs
            .get(usize::from(binding.authorizing_input))
            .ok_or("genesis references a missing funding input")?;
        let index = u32::try_from(index)?;
        if binding.covenant_id
            != covenant_id(input.previous_outpoint, std::iter::once((index, output)))
        {
            return Err("covenant ID does not commit to this singleton genesis".into());
        }
        if self.id() != tx_hash::id(self) {
            return Err("funding transaction ID does not match its contents".into());
        }
        Ok((binding.covenant_id, Coin::from_output(self, index)?))
    }

    fn signing_hash(&self, entries: &[UtxoEntry], index: usize) -> Result<Word> {
        let populated = populate(self, entries)?;
        if index >= entries.len() {
            return Err(format!("the transaction has no input {index}").into());
        }
        let reused = SigHashReusedValuesUnsync::new();
        Ok(calc_schnorr_signature_hash(&populated, index, SIG_HASH_ALL, &reused).as_bytes())
    }

    fn fee(&self, entries: &[UtxoEntry]) -> Result<u64> {
        /// The sum of `values`. Refused for a zero amount and for a sum beyond the Kaspa supply.
        fn total(values: impl Iterator<Item = u64>) -> Result<u64> {
            let mut sum = 0u64;
            for value in values {
                sum = sum.saturating_add(value);
                if value == 0 || sum > MAX_SOMPI {
                    return Err("an amount is zero or exceeds the Kaspa supply".into());
                }
            }
            Ok(sum)
        }

        self.check_entries(entries)?;
        for input in &self.inputs {
            self.input_index(&input.previous_outpoint)?;
        }
        let spent = total(entries.iter().map(|entry| entry.amount))?;
        let created = total(self.outputs.iter().map(|output| output.value))?;
        spent.checked_sub(created).ok_or_else(|| "outputs exceed inputs".into())
    }

    fn commit_storage_mass(&mut self, entries: &[UtxoEntry]) -> Result<()> {
        // Upstream's storage mass divides by every amount and by the number of inputs.
        if self.inputs.is_empty()
            || self.outputs.iter().any(|output| output.value == 0)
            || entries.iter().any(|entry| entry.amount == 0)
        {
            return Err("storage mass needs an input and nonzero amounts".into());
        }
        let calculator = MassCalculator::new_with_consensus_params(&MAINNET_PARAMS);
        let storage = calculator
            .calc_contextual_masses(&populate(self, entries)?)
            .ok_or("invalid storage mass")?
            .storage_mass;
        if storage > MAINNET_PARAMS.block_mass_limits.storage {
            return Err("transaction exceeds the storage mass limit".into());
        }
        self.set_storage_mass(storage);
        self.finalize();
        Ok(())
    }

    fn execute_input(
        &self,
        entries: &[UtxoEntry],
        index: usize,
        limit: ScriptUnits,
    ) -> std::result::Result<u64, TxScriptError> {
        let (populated, covenants) = engine_context(self, entries)?;
        if index >= entries.len() {
            return Err(TxScriptError::InvalidState(format!(
                "the transaction has no input {index}"
            )));
        }
        run(&populated, &covenants, index, limit)
    }

    fn execute(&self, entries: &[UtxoEntry]) -> std::result::Result<Vec<u64>, TxScriptError> {
        let (populated, covenants) = engine_context(self, entries)?;
        let mut used = Vec::with_capacity(self.inputs.len());
        for (index, input) in self.inputs.iter().enumerate() {
            let limit = input.compute_commit.allowed_script_units();
            used.push(run(&populated, &covenants, index, limit)?);
        }
        Ok(used)
    }

    fn relay_fee_floor(&self) -> u64 {
        let calculator = MassCalculator::new_with_consensus_params(&MAINNET_PARAMS);
        let masses = Mass::new(
            calculator.calc_non_contextual_masses(self),
            ContextualMasses::new(self.storage_mass()),
        );
        masses.normalized_max(&MAINNET_PARAMS.block_mass_limits.cofactors()).saturating_mul(100)
    }

    fn check_relay(&self, entries: &[UtxoEntry]) -> Result<()> {
        self.execute(entries)?;
        let (paid, floor) = (self.fee(entries)?, self.relay_fee_floor());
        if paid < floor {
            return Err(format!(
                "fee of {paid} sompi is below the default relay floor of {floor} sompi"
            )
            .into());
        }
        Ok(())
    }
}

/// `tx` with the UTXO entries it spends. Refused unless `entries` holds one per input.
fn populate<'a>(tx: &'a Transaction, entries: &[UtxoEntry]) -> Result<PopulatedTransaction<'a>> {
    tx.check_entries(entries)?;
    Ok(PopulatedTransaction::new(tx, entries.to_vec()))
}

/// What the script engine runs an input of `tx` in: the transaction with the UTXO entries it
/// spends, and its covenants.
fn engine_context<'a>(
    tx: &'a Transaction,
    entries: &[UtxoEntry],
) -> std::result::Result<(PopulatedTransaction<'a>, CovenantsContext), TxScriptError> {
    let populated =
        populate(tx, entries).map_err(|error| TxScriptError::InvalidState(error.to_string()))?;
    let covenants = CovenantsContext::from_tx(&populated).map_err(TxScriptError::from)?;
    Ok((populated, covenants))
}

/// The script units input `index` of `populated` uses in the script engine, with at most `limit`.
fn run(
    populated: &PopulatedTransaction<'_>,
    covenants: &CovenantsContext,
    index: usize,
    limit: ScriptUnits,
) -> std::result::Result<u64, TxScriptError> {
    let cache = Cache::new(0);
    let reused = SigHashReusedValuesUnsync::new();
    let mut vm = TxScriptEngine::from_transaction_input_with_script_units_limit(
        populated,
        &populated.tx.inputs[index],
        index,
        &populated.entries[index],
        EngineCtx::new(&cache).with_reused(&reused).with_covenants_ctx(covenants),
        EngineFlags::default(),
        limit,
    );
    vm.execute()?;
    Ok(vm.used_script_units().0)
}
