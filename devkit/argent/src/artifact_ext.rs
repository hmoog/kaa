//! What the devkit asks of a compiled app.

use std::collections::BTreeMap;

use argent_runtime::{
    Artifact, ArtifactBundle, ArtifactValue, BuilderError, TxBuilder, covenant_engine_flags,
    materialize_redeem_script,
};
use kaspa_txscript::pay_to_script_hash_signature_script_with_flags;
use silverscript_abi::encode_entry_sig_script;

use crate::{Error, Result};

/// What the devkit asks of a compiled Argent app ([`Artifact`]).
pub trait ArtifactExt {
    /// The signature script that spends an output of `contract`, holding `state`, through `entry`
    /// with `args`: what [`TxBuilder`] builds for an actor input.
    fn entry_signature_script(
        &self,
        contract: &str,
        state: BTreeMap<String, ArtifactValue>,
        entry: &str,
        args: &[ArtifactValue],
    ) -> Result<Vec<u8>>;
}

impl ArtifactExt for Artifact {
    fn entry_signature_script(
        &self,
        contract: &str,
        state: BTreeMap<String, ArtifactValue>,
        entry: &str,
        args: &[ArtifactValue],
    ) -> Result<Vec<u8>> {
        let abi = &self.sil_abi;
        let compiled =
            abi.contracts.get(contract).ok_or_else(|| Error::NoContract(contract.into()))?;
        let signature = compiled
            .entry(entry)
            .ok_or_else(|| Error::NoEntry { contract: contract.into(), entry: entry.into() })?;
        // The runtime resolves a state layout in a bundle's first artifact only.
        let own = TxBuilder::from_bundle(&ArtifactBundle::new(self)?)?;
        let physical = own.materialize_actor_state(contract, state)?;
        let redeem =
            materialize_redeem_script(abi, compiled, &physical).map_err(BuilderError::from)?;
        let args = encode_entry_sig_script(abi, contract, compiled, entry, signature, args)
            .map_err(BuilderError::from)?;
        Ok(pay_to_script_hash_signature_script_with_flags(redeem, args, covenant_engine_flags())
            .map_err(BuilderError::from)?)
    }
}
