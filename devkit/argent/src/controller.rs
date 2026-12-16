//! What every controller offers, whatever its script.
//!
//! A controller is an output whose script somebody else wrote: a sigscheme, which checks a
//! signature and names no other controller, or a policy, which names other controllers and checks
//! no signature. A policy that wants a signature names a sigscheme. Each controller's crate
//! implements [`Controller`] for what its controller holds, and [`Live`] is one output of it.
//! Together they give every controller the same operations under the same names: its script, its
//! opening, the check of an opening, the check of a live output, whether an account names it, its
//! witness and its successor. What a controller does beyond that stays in its crate: a sigscheme
//! implements [`crate::SigScheme`], and a policy's crate fills a [`kaa_devkit_wallet::Policy`].

use std::{collections::BTreeMap, fmt::Debug};

use argent_runtime::{Artifact, ArtifactValue, InputSigScript};
use kaa_core_account::Request;
use kaa_devkit_wallet::{Coin, Result, TransactionExt};
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction, TransactionOutput},
};

use crate::{Contracts, Kit, Live};

/// What a controller holds: the state of its output.
///
/// A controller's crate supplies its actor, its sources, how its state is written for the Argent
/// runtime, and what its library refuses in a state. The rest is provided.
pub trait Controller: Clone + Debug + PartialEq + Eq {
    /// The state as the Argent runtime takes it.
    fn artifact(&self) -> BTreeMap<String, ArtifactValue>;

    /// What the controller's library refuses in this state, for the controller with covenant ID
    /// `id`: nothing, unless its crate says so.
    fn check(&self, _id: Hash) -> Result<()> {
        Ok(())
    }

    /// The P2SH script of a controller holding this state.
    fn script(&self, kit: &Kit<'_>) -> Result<ScriptPublicKey> {
        Ok(kit.script_public_key_for_actor(Self::ACTOR, self.artifact())?)
    }

    /// The signature script that spends a controller holding this state through `entry`, beside the
    /// caller that asks `request` of it, with `args` after the request.
    fn unlock(
        &self,
        kit: &Kit<'_>,
        entry: &str,
        request: &Request,
        args: &[ArtifactValue],
    ) -> Result<Vec<u8>> {
        let mut all = vec![ArtifactValue::Bytes(request.number.to_vec())];
        all.extend_from_slice(args);
        kit.unlock(Self::ACTOR, self.artifact(), entry, &all)
    }

    /// Fund a new controller holding this state. `funding` is input 0 and authorizes the single
    /// output, which is output 0. `change` outputs follow it. Refused if [`Controller::check`]
    /// refuses the state for the covenant ID the opening gives it.
    fn genesis(
        &self,
        kit: &Kit<'_>,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        reserve: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        let tx = kit.launch(funding, unlock, self.script(kit)?, reserve, change)?;
        let binding = tx.outputs[0].covenant.ok_or("the opening binds no output")?;
        self.check(binding.covenant_id)?;
        Ok(tx)
    }

    /// The controller that the funding transaction `tx` opens holding this state, with its covenant
    /// ID: the lineage starts with one output, and that output holds the controller's script with
    /// this state. Refused if [`Controller::check`] refuses the state. Whether `tx` was accepted on
    /// the intended network is not checked.
    fn verify_genesis(&self, kit: &Kit<'_>, tx: &Transaction) -> Result<Live<Self>> {
        let (id, coin) = tx.verify_singleton_genesis(&self.script(kit)?, Self::WHAT)?;
        self.check(id)?;
        Ok(Live { id, coin, state: self.clone() })
    }

    /// The length of the controller's script in the compiled app `app`, with its state left blank.
    fn script_len(app: &Artifact) -> Result<usize> {
        let contract = Self::ACTOR.rsplit("::").next().unwrap_or(Self::ACTOR);
        let compiled = app.sil_abi.contracts.get(contract);
        Ok(compiled.ok_or_else(|| format!("missing {contract} contract"))?.compiled.bytecode.len())
    }

    /// The actor, qualified by its app.
    const ACTOR: &'static str;

    /// What errors call it.
    const WHAT: &'static str;

    /// The Argent sources of the controller.
    const CONTRACTS: Contracts;
}
