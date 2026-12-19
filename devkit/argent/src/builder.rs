//! The Argent runtime's transaction builder over the apps a transaction runs.

use argent_runtime::{Artifact, ArtifactBundle, TxBuilder};

use crate::{Error, Result};

/// The Argent runtime's transaction builder over `apps`. An app named twice counts once. Refused
/// over no app.
pub(crate) fn over<'a>(apps: &[&'a Artifact]) -> Result<TxBuilder<'a>> {
    let (&primary, others) = apps.split_first().ok_or(Error::NoApp)?;
    let mut bundle = ArtifactBundle::new(primary)?;
    let mut known = vec![primary.app.as_str()];
    for &artifact in others {
        if !known.contains(&artifact.app.as_str()) {
            known.push(artifact.app.as_str());
            bundle = bundle.with_artifact(artifact)?;
        }
    }
    Ok(TxBuilder::from_bundle(&bundle)?)
}
