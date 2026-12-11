//! Witnesses written without the help of a kit.

use std::collections::BTreeMap;

use argent_runtime::{
    Artifact, ArtifactBundle, ArtifactValue, TxBuilder, covenant_engine_flags,
    materialize_redeem_script,
};
use kaa_devkit_argent::Result;
use kaspa_txscript::pay_to_script_hash_signature_script_with_flags;
use silverscript_abi::encode_entry_sig_script;

/// The signature script that spends an output of `contract` in `artifact`,
/// holding `state`, through `entry` with `args`.
///
/// This is the direct form of what [`TxBuilder`] builds for an actor input.
/// It lets a caller construct transactions the runtime would refuse to
/// build, which is what a test of a refusal needs. `Kit::unlock` is the
/// same for an actor of a kit's apps, and checks that the app is one of
/// the kit's. This one takes any compiled app.
pub fn entry_witness(
    artifact: &Artifact,
    contract: &str,
    state: BTreeMap<String, ArtifactValue>,
    entry: &str,
    args: &[ArtifactValue],
) -> Result<Vec<u8>> {
    let abi = &artifact.sil_abi;
    let compiled =
        abi.contracts.get(contract).ok_or_else(|| format!("missing contract {contract}"))?;
    let signature =
        compiled.entry(entry).ok_or_else(|| format!("missing entry {contract}.{entry}"))?;
    // The runtime resolves a state layout in a bundle's first artifact only.
    let own = TxBuilder::from_bundle(&ArtifactBundle::new(artifact)?)?;
    let physical = own.materialize_actor_state(contract, state)?;
    let redeem = materialize_redeem_script(abi, compiled, &physical)?;
    let args = encode_entry_sig_script(abi, contract, compiled, entry, signature, args)?;
    Ok(pay_to_script_hash_signature_script_with_flags(redeem, args, covenant_engine_flags())?)
}
