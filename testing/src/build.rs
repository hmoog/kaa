//! A transaction laid out by hand as an Argent context, built by the Argent runtime.

use std::collections::BTreeMap;

use argent_runtime::{Artifact, ArtifactValue, InputSigScript, TxBuilder, TxContext};
use kaa_devkit_argent::{Controller, Result, TxContextExt};
use kaa_devkit_wallet::Coin;
use kaspa_consensus_core::tx::{ScriptPublicKey, Transaction, TransactionOutput};

use crate::open::OpenController;

/// Build `context` over the open controller's app and `apps` ([`TxContextExt::assemble`]): the
/// actors of `context` are open controllers or actors of `apps`.
pub fn build(apps: &[&Artifact], context: &TxContext<'_>) -> Result<Transaction> {
    let mut all = vec![OpenController::app()?];
    all.extend_from_slice(apps);
    context.assemble(&all)
}

/// Fund one new output of `value` sompi under `script`, whatever script it is
/// ([`Controller::script_genesis`]).
pub fn genesis(
    funding: &Coin,
    signature_script: InputSigScript<'_>,
    script: ScriptPublicKey,
    value: u64,
    change: &[TransactionOutput],
) -> Result<Transaction> {
    OpenController::script_genesis(funding, signature_script, script, value, change)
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
