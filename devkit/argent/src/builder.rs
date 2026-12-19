//! The Argent runtime's transaction builder over the apps a transaction runs.

use argent_runtime::{Artifact, ArtifactBundle, TxBuilder};

use crate::{Error, Result};

/// The Argent runtime's transaction builder over `apps`. An artifact given twice counts once: one
/// app under one ID. Two different artifacts of one app are refused, as the runtime refuses them.
/// Refused over no app.
pub(crate) fn over<'a>(apps: &[&'a Artifact]) -> Result<TxBuilder<'a>> {
    let (&primary, others) = apps.split_first().ok_or(Error::NoApp)?;
    let mut bundle = ArtifactBundle::new(primary)?;
    let mut known = vec![primary];
    for &artifact in others {
        if !known.iter().any(|seen| seen.app == artifact.app && seen.id == artifact.id) {
            known.push(artifact);
            bundle = bundle.with_artifact(artifact)?;
        }
    }
    Ok(TxBuilder::from_bundle(&bundle)?)
}
