//! What the kit asks of a compiled app.

use std::collections::BTreeMap;

use argent_runtime::{
    Artifact, ArtifactBundle, ArtifactValue, TxBuilder, covenant_engine_flags,
    materialize_redeem_script,
};
use kaa_devkit_wallet::Result;
use kaspa_txscript::pay_to_script_hash_signature_script_with_flags;
use silverscript_abi::encode_entry_sig_script;

/// What the kit asks of a compiled Argent app ([`Artifact`]).
pub trait ArtifactExt {
    /// The signature script that spends an output of `contract`, holding `state`, through `entry`
    /// with `args`: what [`TxBuilder`] builds for an actor input. [`crate::Kit::unlock`] returns it
    /// for an actor of the kit's apps; this takes any compiled app, so a test can build what the
    /// runtime would refuse to.
    fn entry_witness(
        &self,
        contract: &str,
        state: BTreeMap<String, ArtifactValue>,
        entry: &str,
        args: &[ArtifactValue],
    ) -> Result<Vec<u8>>;
}

impl ArtifactExt for Artifact {
    fn entry_witness(
        &self,
        contract: &str,
        state: BTreeMap<String, ArtifactValue>,
        entry: &str,
        args: &[ArtifactValue],
    ) -> Result<Vec<u8>> {
        let abi = &self.sil_abi;
        let compiled =
            abi.contracts.get(contract).ok_or_else(|| format!("missing contract {contract}"))?;
        let signature =
            compiled.entry(entry).ok_or_else(|| format!("missing entry {contract}.{entry}"))?;
        // The runtime resolves a state layout in a bundle's first artifact only.
        let own = TxBuilder::from_bundle(&ArtifactBundle::new(self)?)?;
        let physical = own.materialize_actor_state(contract, state)?;
        let redeem = materialize_redeem_script(abi, compiled, &physical)?;
        let args = encode_entry_sig_script(abi, contract, compiled, entry, signature, args)?;
        Ok(pay_to_script_hash_signature_script_with_flags(redeem, args, covenant_engine_flags())?)
    }
}
