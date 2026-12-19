//! A transaction laid out by hand as an Argent context, built by the Argent runtime.

use std::collections::BTreeMap;

use argent_runtime::{Artifact, ArtifactValue, TxBuilder, TxContext};
use kaa_core_devkit::{Controller, Result, TxContextExt};
use kaspa_consensus_core::tx::{ScriptPublicKey, Transaction};

use crate::open::OpenController;

/// Build `context` over the open controller's app and `apps` ([`TxContextExt::assemble`]): the
/// actors of `context` are open controllers or actors of `apps`.
pub fn build(apps: &[&Artifact], context: &TxContext<'_>) -> Result<Transaction> {
    let mut all = vec![OpenController::app()?];
    all.extend_from_slice(apps);
    context.assemble(&all)
}

/// The script public key of an output of `actor`, an actor of `app` qualified by it, that holds
/// `state`.
pub fn script_of(
    app: &Artifact,
    actor: &str,
    state: BTreeMap<String, ArtifactValue>,
) -> ScriptPublicKey {
    TxBuilder::new(app).unwrap().script_public_key_for_actor(actor, state).unwrap()
}
