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
use kaa_devkit_wallet::{AccountCoin, Coin, Result, TransactionExt};
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction, TransactionOutput},
};

use crate::{Contracts, Kit};

/// What a controller holds: the state of its output.
///
/// A controller's crate supplies its actor, its sources, how its state is written for the Argent
/// runtime, and what its library refuses in a state. The rest is provided.
pub trait Controller: Clone + Debug + PartialEq + Eq {
    /// The actor, qualified by its app.
    const ACTOR: &'static str;

    /// What errors call it.
    const WHAT: &'static str;

    /// The Argent sources of the controller.
    const CONTRACTS: Contracts;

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

    /// The length of the controller's script in the compiled app `app`, with its state left blank.
    fn script_len(app: &Artifact) -> Result<usize> {
        let contract = Self::ACTOR.rsplit("::").next().unwrap_or(Self::ACTOR);
        let compiled = app.sil_abi.contracts.get(contract);
        Ok(compiled.ok_or_else(|| format!("missing {contract} contract"))?.compiled.bytecode.len())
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
}

/// One output of a controller: its covenant ID, its coin and what it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Live<C: Controller> {
    /// Its covenant ID: what an account, or a policy, names.
    pub id: Hash,
    /// The coin of its live output.
    pub coin: Coin,
    /// What it holds.
    pub state: C,
}

impl<C: Controller> Live<C> {
    /// Whether this is the live output it claims to be: it carries its covenant ID and holds its
    /// script with its state.
    pub fn check(&self, kit: &Kit<'_>) -> Result<()> {
        self.coin.check_live(self.id, &self.state.script(kit)?, C::WHAT)
    }

    /// As [`Live::check`], and whether `account` names it.
    pub fn check_named_by(&self, kit: &Kit<'_>, account: &AccountCoin) -> Result<()> {
        self.check(kit)?;
        if account.account.controller != self.id {
            return Err("the account does not name this controller".into());
        }
        Ok(())
    }

    /// The controller after the transaction `tx` that spent it and leaves it holding `next`: its
    /// successor is the one output bound to its input under its covenant ID, wherever it stands.
    pub fn successor(&self, next: &C, tx: &Transaction) -> Result<Self> {
        let coin = self.coin.successor(tx, self.id, C::WHAT)?;
        Ok(Live { id: self.id, coin, state: next.clone() })
    }
}
