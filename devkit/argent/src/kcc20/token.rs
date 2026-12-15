//! A KCC-20 token program the kit knows.

use std::path::Path;

use argent_runtime::{Artifact, artifact_app_alias};
use kaa_devkit_wallet::Result;
use kaspa_consensus_core::tx::ScriptPublicKey;

use crate::{Kit, kcc20::TokenState};

mod configuration;
mod entrypoints;
mod program;
mod published;

use configuration::Configuration;
use entrypoints::Entrypoints;
use program::Program;
use published::Published;

/// A token program: the artifact a KCC-20 token publishes and the configuration that goes with it.
///
/// A covenant ID does not say which program runs under it. A wallet takes the program for a token
/// from a source it trusts, and every check here compares a token output's script with the one this
/// program produces.
pub struct Token {
    /// The compiled token program.
    pub artifact: Artifact,
    /// The name the runtime resolves the token actor by.
    pub(super) actor: String,
    /// The entry a transfer's leading input runs.
    pub(super) transfer: String,
    /// The entry every other token input of a transfer runs.
    pub(super) delegator: String,
    /// The KCC-2 owner schemes this token accepts.
    pub owner_schemes: Vec<u8>,
    /// Token inputs one transfer may have.
    pub max_inputs: usize,
    /// Token outputs one transfer may have.
    pub max_outputs: usize,
}

impl Token {
    /// Read a token's KCC-20 configuration file and the program artifact it points to. Nothing is
    /// compiled: the scripts are the published bytes. The artifact has to be one the Argent in use
    /// reads. [`Token::load_with`] takes a token published with another Argent revision.
    pub fn load(configuration: &Path) -> Result<Self> {
        let (config, published) = Self::read(configuration)?;
        Self::of(config, serde_json::from_slice(&published)?)
    }

    /// The token of the configuration file `configuration` with `artifact`, a compilation of its
    /// source, in place of the program artifact it points to, if the scripts of `artifact` are the
    /// published ones byte for byte.
    ///
    /// An artifact is written in the format of the Argent that built it, and carries interface
    /// receipts that the runtime recomputes before it builds a transaction. A token published with
    /// another Argent revision can therefore be unreadable, or refused, although its scripts are
    /// exactly what a current compiler produces. Neither the format nor the receipts reach the
    /// chain. The scripts do, so they are what is read of the published artifact and compared here.
    pub fn load_with(configuration: &Path, artifact: Artifact) -> Result<Self> {
        let (config, published) = Self::read(configuration)?;
        let published: Published = serde_json::from_slice(&published)?;
        if artifact.app != published.app {
            return Err(format!(
                "the source is app `{}`, the published artifact `{}`",
                artifact.app, published.app
            )
            .into());
        }
        let (ours, theirs) = (&artifact.sil_abi.contracts, &published.sil_abi.contracts);
        if !ours.keys().eq(theirs.keys()) {
            return Err(
                "the source and the published artifact do not have the same contracts".into()
            );
        }
        for (name, contract) in ours {
            if contract.compiled != theirs[name].compiled {
                return Err(format!(
                    "contract `{name}` compiles to a script other than the published one"
                )
                .into());
            }
        }
        Self::of(config, artifact)
    }

    /// The configuration file `configuration`, and the bytes of the program artifact it points to.
    fn read(configuration: &Path) -> Result<(Configuration, Vec<u8>)> {
        let config: Configuration = serde_json::from_slice(&std::fs::read(configuration)?)?;
        let directory = configuration.parent().ok_or("the configuration file has no directory")?;
        let published = std::fs::read(directory.join(&config.program.artifact))?;
        Ok((config, published))
    }

    /// The token of `config` whose program is `artifact`.
    fn of(config: Configuration, artifact: Artifact) -> Result<Self> {
        let (transfer, delegator) = (config.entrypoints.transfer, config.entrypoints.delegator);
        let mut contracts = artifact
            .sil_abi
            .contracts
            .iter()
            .filter(|(_, contract)| {
                contract.entry(&transfer).is_some() && contract.entry(&delegator).is_some()
            })
            .map(|(name, _)| name);
        let contract = contracts
            .next()
            .ok_or("the artifact has no contract with the configured transfer entrypoints")?;
        if contracts.next().is_some() {
            return Err(
                "more than one contract in the artifact has the configured transfer entrypoints"
                    .into(),
            );
        }
        if config.max_token_inputs == 0 || config.max_token_outputs == 0 {
            return Err("a token must allow at least one input and one output".into());
        }
        let actor = format!("{}::{contract}", artifact_app_alias(&artifact.app));
        Ok(Self {
            artifact,
            actor,
            transfer,
            delegator,
            owner_schemes: config.owner_schemes,
            max_inputs: config.max_token_inputs,
            max_outputs: config.max_token_outputs,
        })
    }

    /// The name the runtime resolves the token actor by.
    pub fn actor(&self) -> &str {
        &self.actor
    }

    /// The script of a token output holding `state`.
    pub fn script(&self, kit: &Kit<'_>, state: &TokenState) -> Result<ScriptPublicKey> {
        kit.actor_script(self.actor.as_str(), state.artifact()?)
    }
}
