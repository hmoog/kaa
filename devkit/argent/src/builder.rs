//! Transactions built with the Argent runtime, over the apps they run.

use argent_runtime::{
    Artifact, ArtifactBundle, BuilderError, InputSigScript, TxBuilder, TxContext,
};
use kaa_devkit_wallet::{Coin, TransactionExt};
use kaspa_consensus_core::tx::{ScriptPublicKey, Transaction, TransactionOutput};

use crate::{Error, Result, TxContextExt};

/// The Argent runtime's transaction builder over the app `primary` and `others`. An app named twice
/// counts once.
pub(crate) fn over<'a>(
    primary: &'a Artifact,
    others: impl IntoIterator<Item = &'a Artifact>,
) -> Result<TxBuilder<'a>> {
    let mut bundle = ArtifactBundle::new(primary)?;
    let mut known = vec![primary.app.as_str()];
    for artifact in others {
        if !known.contains(&artifact.app.as_str()) {
            known.push(artifact.app.as_str());
            bundle = bundle.with_artifact(artifact)?;
        }
    }
    Ok(TxBuilder::from_bundle(&bundle)?)
}

/// Build `context` with `builder`, which fills every witness, runs every input in the script engine
/// and commits its compute budget, then commit the storage mass. Refused while a spend's witness is
/// open ([`Error::Unsigned`]).
pub(crate) fn assemble(builder: &TxBuilder<'_>, context: &TxContext<'_>) -> Result<Transaction> {
    let mut tx = builder.build(context).map_err(|error| match error {
        BuilderError::EntryArgsCallback { input_index, actor, entry, source } => {
            match source.downcast::<Error>() {
                Ok(refused) => *refused,
                Err(source) => {
                    BuilderError::EntryArgsCallback { input_index, actor, entry, source }.into()
                }
            }
        }
        error => error.into(),
    })?;
    tx.commit_storage_mass(&context.entries())?;
    Ok(tx)
}

/// Fund one new output of `value` sompi under `script_public_key`: the first output of a lineage of
/// its own. `funding` is input 0, spent by `signature_script`, and authorizes it, and it is output
/// 0. `change` outputs, which belong to no covenant, follow it.
pub(crate) fn genesis(
    builder: &TxBuilder<'_>,
    funding: &Coin,
    signature_script: InputSigScript<'_>,
    script_public_key: ScriptPublicKey,
    value: u64,
    change: &[TransactionOutput],
) -> Result<Transaction> {
    let mut context = TxContext::new()
        .input(funding.outpoint, funding.utxo.clone(), signature_script, 0)
        .genesis_output(0, GENESIS_GROUP, script_public_key, value);
    for output in change {
        if output.covenant.is_some() {
            return Err(Error::BoundChange);
        }
        context = context.output(output.script_public_key.clone(), None, output.value);
    }
    assemble(builder, &context)
}

/// The Argent genesis group of the output [`genesis`] funds. `launch` is the runtime's namespace
/// for a group that no entry of an actor declares.
const GENESIS_GROUP: &str = "launch::singleton";
