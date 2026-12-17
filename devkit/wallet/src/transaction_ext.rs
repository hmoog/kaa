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
    ///
    /// The account's safety argument starts here. Coins at the account's address trust any input
    /// that carries the account's covenant ID, and the account trusts any input that carries the
    /// covenant ID of the controller it names. Each of those lineages must therefore begin with one
    /// output running the expected script and nothing else: "this controller runs script T" means
    /// exactly that its opening passed here with T. This follows the bootstrap check in
    /// kaspa-ots-chain's `advanced_genesis`.
    fn verify_singleton_genesis(
        &self,
        script: &ScriptPublicKey,
        what: &str,
    ) -> Result<(Hash, Coin)>;

    /// The engine's signing hash of input `index`, with hash type "all": what `OpCheckSig` checks a
    /// signature against. It does not cover the witnesses, the committed compute budgets or the
    /// storage mass, so it can be taken before they are set.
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
        let mut spending = self
            .inputs
            .iter()
            .enumerate()
            .filter(|(_, input)| input.previous_outpoint == *outpoint)
            .map(|(index, _)| index);
        match (spending.next(), spending.next()) {
            (Some(index), None) => Ok(index),
            (None, _) => Err(format!("no input spends {outpoint}").into()),
            (Some(_), Some(_)) => Err(format!("{outpoint} is spent twice").into()),
        }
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
        if self.inputs.len() != entries.len() || index >= entries.len() {
            return Err("one spent UTXO entry is required per input".into());
        }
        let reused = SigHashReusedValuesUnsync::new();
        Ok(calc_schnorr_signature_hash(
            &PopulatedTransaction::new(self, entries.to_vec()),
            index,
            SIG_HASH_ALL,
            &reused,
        )
        .as_bytes())
    }

    fn fee(&self, entries: &[UtxoEntry]) -> Result<u64> {
        fn total(values: impl Iterator<Item = u64>) -> Result<u64> {
            let mut sum = 0u64;
            for value in values {
                if value == 0 || value > MAX_SOMPI {
                    return Err("an amount is zero or exceeds the Kaspa supply".into());
                }
                sum = sum
                    .checked_add(value)
                    .filter(|sum| *sum <= MAX_SOMPI)
                    .ok_or("an amount is zero or exceeds the Kaspa supply")?;
            }
            Ok(sum)
        }

        if self.inputs.len() != entries.len() {
            return Err("one spent UTXO entry is required per input".into());
        }
        for (index, input) in self.inputs.iter().enumerate() {
            if self.inputs[..index]
                .iter()
                .any(|earlier| earlier.previous_outpoint == input.previous_outpoint)
            {
                return Err(format!("outpoint {} appears twice", input.previous_outpoint).into());
            }
        }
        let spent = total(entries.iter().map(|entry| entry.amount))?;
        let created = total(self.outputs.iter().map(|output| output.value))?;
        spent.checked_sub(created).ok_or_else(|| "outputs exceed inputs".into())
    }

    fn commit_storage_mass(&mut self, entries: &[UtxoEntry]) -> Result<()> {
        let calculator = MassCalculator::new_with_consensus_params(&MAINNET_PARAMS);
        let storage = calculator
            .calc_contextual_masses(&PopulatedTransaction::new(self, entries.to_vec()))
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
        if self.inputs.len() != entries.len() || index >= entries.len() {
            return Err(TxScriptError::InvalidState(
                "one spent UTXO entry is required per input".into(),
            ));
        }
        let cache = Cache::new(0);
        let reused = SigHashReusedValuesUnsync::new();
        let populated = PopulatedTransaction::new(self, entries.to_vec());
        let covenants = CovenantsContext::from_tx(&populated).map_err(TxScriptError::from)?;
        let mut vm = TxScriptEngine::from_transaction_input_with_script_units_limit(
            &populated,
            &self.inputs[index],
            index,
            &entries[index],
            EngineCtx::new(&cache).with_reused(&reused).with_covenants_ctx(&covenants),
            EngineFlags::default(),
            limit,
        );
        vm.execute()?;
        Ok(vm.used_script_units().0)
    }

    fn execute(&self, entries: &[UtxoEntry]) -> std::result::Result<Vec<u64>, TxScriptError> {
        (0..entries.len())
            .map(|index| {
                self.execute_input(
                    entries,
                    index,
                    self.inputs[index].compute_commit.allowed_script_units(),
                )
            })
            .collect()
    }

    fn relay_fee_floor(&self) -> u64 {
        let calculator = MassCalculator::new_with_consensus_params(&MAINNET_PARAMS);
        let masses = Mass::new(
            calculator.calc_non_contextual_masses(self),
            ContextualMasses::new(self.storage_mass()),
        );
        masses.normalized_max(&MAINNET_PARAMS.block_mass_limits.cofactors()) * 100
    }

    fn check_relay(&self, entries: &[UtxoEntry]) -> Result<()> {
        self.execute(entries)?;
        let spent: u64 = entries.iter().map(|entry| entry.amount).sum();
        let created: u64 = self.outputs.iter().map(|output| output.value).sum();
        let paid = spent.checked_sub(created).ok_or("outputs exceed inputs")?;
        let floor = self.relay_fee_floor();
        if paid < floor {
            return Err(format!(
                "fee of {paid} sompi is below the default relay floor of {floor} sompi"
            )
            .into());
        }
        Ok(())
    }
}
