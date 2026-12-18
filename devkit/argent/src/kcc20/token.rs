//! A KCC-20 token program.

use std::path::Path;

use argent_runtime::{Artifact, artifact_app_alias};
use kaspa_consensus_core::tx::ScriptPublicKey;

use crate::{
    Result, builder,
    kcc20::{Error, TokenState},
};

mod configuration;
mod entrypoints;
mod program;
mod published;

use configuration::Configuration;
use entrypoints::Entrypoints;
use program::Program;
use published::Published;

/// A token program: the artifact a KCC-20 token publishes and the configuration that goes with it.
#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// The token of the configuration file `configuration` and the program artifact it points to.
    /// Nothing is compiled: the scripts are the published bytes. Refused for an artifact the Argent
    /// in use does not read.
    pub fn load(configuration: &Path) -> Result<Self> {
        let (config, published) = Self::read(configuration)?;
        Self::of(config, serde_json::from_slice(&published)?)
    }

    /// The token of the configuration file `configuration` with `artifact`, a compilation of its
    /// source, in place of the program artifact it points to. Refused unless the app's name, the
    /// contracts and their scripts in `artifact` are the published ones, byte for byte.
    ///
    /// Of the published artifact only those are read. The rest is in the format of the Argent that
    /// built it and does not reach the chain.
    pub fn load_with(configuration: &Path, artifact: Artifact) -> Result<Self> {
        let (config, published) = Self::read(configuration)?;
        let published: Published = serde_json::from_slice(&published)?;
        if artifact.app != published.app {
            return Err(Error::App { compiled: artifact.app, published: published.app }.into());
        }
        let (ours, theirs) = (&artifact.sil_abi.contracts, &published.sil_abi.contracts);
        if !ours.keys().eq(theirs.keys()) {
            return Err(Error::Contracts.into());
        }
        for (name, contract) in ours {
            if contract.compiled != theirs[name].compiled {
                return Err(Error::Script(name.clone()).into());
            }
        }
        Self::of(config, artifact)
    }

    /// The name the runtime resolves the token actor by.
    pub fn actor(&self) -> &str {
        &self.actor
    }

    /// The script public key of a token output holding `state`.
    pub fn script_public_key(&self, state: &TokenState) -> Result<ScriptPublicKey> {
        let builder = builder::over(&self.artifact, [])?;
        Ok(builder.script_public_key_for_actor(self.actor.as_str(), state.values()?)?)
    }

    /// The token of `config` whose program is `artifact`.
    fn of(config: Configuration, artifact: Artifact) -> Result<Self> {
        let (transfer, delegator) = (config.entrypoints.transfer, config.entrypoints.delegator);
        let mut contract = None;
        for (name, compiled) in &artifact.sil_abi.contracts {
            let transfers =
                compiled.entry(&transfer).is_some() && compiled.entry(&delegator).is_some();
            if transfers && contract.replace(name).is_some() {
                return Err(Error::ManyContracts.into());
            }
        }
        let contract = contract.ok_or(Error::NoContract)?;
        if config.max_token_inputs == 0 || config.max_token_outputs == 0 {
            return Err(Error::NoRoom.into());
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

    /// The configuration file `configuration`, and the bytes of the program artifact it points to.
    fn read(configuration: &Path) -> Result<(Configuration, Vec<u8>)> {
        let config: Configuration = serde_json::from_slice(&std::fs::read(configuration)?)?;
        let directory = configuration.parent().ok_or(Error::NoDirectory)?;
        let published = std::fs::read(directory.join(&config.program.artifact))?;
        Ok((config, published))
    }
}
