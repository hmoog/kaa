//! What every controller offers, whatever its script.
//!
//! A controller is an output that an account or a policy names by covenant ID: a sigscheme, which
//! checks a signature and names no other controller, or a policy, which names other controllers and
//! checks no signature. A policy that wants a signature names a sigscheme. Each controller's crate
//! implements [`Controller`] for what its controller holds, and a [`Live`] of it is one output.
//! Together they give every controller the same operations: its script public key, its opening, the
//! check of an opening, its signature script, and the check and the successor of a live output
//! ([`crate::LiveExt`]). What a controller does beyond that stays in its crate: a sigscheme
//! implements [`crate::SigScheme`], and a policy's crate fills a [`kaa_devkit_wallet::Policy`].

use std::{collections::BTreeMap, fmt::Debug};

use argent_runtime::{Artifact, ArtifactValue, InputSigScript};
use kaa_core_account::CallerRef;
use kaa_devkit_wallet::{Coin, Live, TransactionExt};
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction, TransactionOutput},
};

use crate::{Error, Kit, Result, apps};

/// What a controller holds: the state of its output.
///
/// A controller's crate supplies its actor, its compiled app, how its state is written for the
/// Argent runtime, and what its library refuses in a state. The rest is provided.
pub trait Controller: Clone + Debug + PartialEq + Eq {
    /// The state as the Argent runtime takes it: each field by its name.
    fn values(&self) -> BTreeMap<String, ArtifactValue>;

    /// What the controller's library refuses in this state, for the controller with covenant ID
    /// `id`: nothing, unless its crate says so.
    fn check(&self, _id: Hash) -> Result<()> {
        Ok(())
    }

    /// The compiled app that holds the controller's actor: [`Controller::ARTIFACT`], read once and
    /// kept for as long as the program runs.
    fn app() -> Result<&'static Artifact> {
        apps::app(Self::ACTOR, Self::ARTIFACT)
    }

    /// The P2SH script public key of a controller holding this state.
    fn script_public_key(&self, kit: &Kit<'_>) -> Result<ScriptPublicKey> {
        Ok(kit.script_public_key_for_actor(Self::ACTOR, self.values())?)
    }

    /// The signature script that spends a controller holding this state through `entry`, beside the
    /// caller that `caller_ref` names, with `args` after the reference.
    fn signature_script(
        &self,
        kit: &Kit<'_>,
        entry: &str,
        caller_ref: &CallerRef,
        args: &[ArtifactValue],
    ) -> Result<Vec<u8>> {
        let mut all = vec![ArtifactValue::Bytes(caller_ref.number().to_vec())];
        all.extend_from_slice(args);
        kit.signature_script(Self::ACTOR, self.values(), entry, &all)
    }

    /// [`Controller::signature_script`] without the caller reference it starts with: what follows
    /// the reference to whichever caller asks.
    fn signature_script_after_caller_ref(
        &self,
        kit: &Kit<'_>,
        entry: &str,
        args: &[ArtifactValue],
    ) -> Result<Vec<u8>> {
        /// A caller reference in place of the real one while the entry is encoded: every caller
        /// reference has the same length.
        const ANY: CallerRef = CallerRef::new(0, false).unwrap();
        let script = self.signature_script(kit, entry, &ANY, args)?;
        let rest = script.strip_prefix(ANY.script());
        Ok(rest.ok_or(Error::NoCallerRef)?.to_vec())
    }

    /// Fund a new controller of `value` sompi holding this state. `funding` is input 0, spent by
    /// `signature_script`, and authorizes the single output, which is output 0. `change` outputs
    /// follow it. Refused if [`Controller::check`] refuses the state for the covenant ID the
    /// opening gives it.
    fn genesis(
        &self,
        kit: &Kit<'_>,
        funding: &Coin,
        signature_script: InputSigScript<'_>,
        value: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        let tx =
            kit.genesis(funding, signature_script, self.script_public_key(kit)?, value, change)?;
        let binding = tx.outputs[0].covenant.ok_or(kaa_devkit_wallet::Error::GenesisOutputs(0))?;
        self.check(binding.covenant_id)?;
        Ok(tx)
    }

    /// The controller that the funding transaction `tx` opens holding this state, with its covenant
    /// ID: the lineage starts with one output, and that output holds the controller's script with
    /// this state. Refused if [`Controller::check`] refuses the state. Whether `tx` was accepted on
    /// the intended network is not checked.
    fn verify_genesis(&self, kit: &Kit<'_>, tx: &Transaction) -> Result<Live<Self>> {
        let (id, coin) = tx.verify_singleton_genesis(&self.script_public_key(kit)?)?;
        self.check(id)?;
        Ok(Live { id, coin, state: self.clone() })
    }

    /// The actor, qualified by its app.
    const ACTOR: &'static str;

    /// The JSON of the artifact the Argent compiler writes for the controller's sources. Its
    /// scripts are the ones every output of the controller is locked to.
    const ARTIFACT: &'static str;
}
