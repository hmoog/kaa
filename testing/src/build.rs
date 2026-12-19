//! A transaction laid out by hand as an Argent context, built by the Argent runtime.

use std::collections::BTreeMap;

use argent_runtime::{
    Artifact, ArtifactBundle, ArtifactValue, BuilderError, InputSigScript, TxBuilder, TxContext,
};
use kaa_devkit_argent::Controller;
use kaa_devkit_wallet::{Coin, TransactionExt};
use kaspa_consensus_core::tx::{
    MutableTransaction, ScriptPublicKey, Transaction, TransactionOutput,
};

use crate::open::OpenController;

/// Build `context` with the Argent runtime, which fills every witness, runs every input in the
/// script engine and commits its compute budget. The actors of `context` are open controllers or
/// actors of `apps`.
pub fn build(apps: &[&Artifact], context: &TxContext<'_>) -> Result<Transaction, BuilderError> {
    builder(apps)?.build(context)
}

/// `context` as the transaction [`build`] would hand to its witnesses: without signature scripts,
/// compute budgets or storage mass, and with the entries it spends.
pub fn build_unsigned(
    apps: &[&Artifact],
    context: &TxContext<'_>,
) -> Result<MutableTransaction<Transaction>, BuilderError> {
    builder(apps)?.build_unsigned(context)
}

/// Fund one new output of `value` sompi under `script`, whatever script it is: the first output of
/// a lineage of its own. `funding` is input 0, spent by `signature_script`, and authorizes it, and
/// it is output 0. The ordinary outputs `change` follow it.
pub fn genesis(
    funding: &Coin,
    signature_script: InputSigScript<'_>,
    script: ScriptPublicKey,
    value: u64,
    change: &[TransactionOutput],
) -> kaa_devkit_argent::Result<Transaction> {
    let mut context = TxContext::new()
        .input(funding.outpoint, funding.utxo.clone(), signature_script, 0)
        .genesis_output(0, "launch::singleton", script, value);
    for output in change {
        context = context.output(output.script_public_key.clone(), None, output.value);
    }
    let mut tx = build(&[], &context)?;
    tx.commit_storage_mass(std::slice::from_ref(&funding.utxo))?;
    Ok(tx)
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

/// The Argent runtime's builder over the open controller's app and `apps`. An app named twice
/// counts once.
fn builder<'a>(apps: &[&'a Artifact]) -> Result<TxBuilder<'a>, BuilderError> {
    let open = OpenController::app().unwrap();
    let mut bundle = ArtifactBundle::new(open)?;
    let mut known = vec![open.app.as_str()];
    for app in apps {
        if !known.contains(&app.app.as_str()) {
            known.push(app.app.as_str());
            bundle = bundle.with_artifact(app)?;
        }
    }
    TxBuilder::from_bundle(&bundle)
}
