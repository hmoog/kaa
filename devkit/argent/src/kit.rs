//! The kit: transactions of an account and its controllers, built with the Argent runtime.
//!
//! Nothing here talks to a node. Callers supply outpoints and UTXO entries they have verified on
//! their intended network.

use std::collections::BTreeMap;

use argent_runtime::{
    Artifact, ArtifactBundle, ArtifactValue, BuilderError, InputSigScript, TxBuilder, TxContext,
    artifact_app_alias,
};
use kaa_core_account::Account;
use kaa_devkit_wallet::{AccountExt, Coin, P2sh, TransactionExt};
use kaspa_consensus_core::tx::{ScriptPublicKey, Transaction, TransactionOutput};

use crate::{
    ArtifactExt, Error, Result, TxContextExt,
    kcc20::{self, Token, TokenCoin},
};

/// The Argent runtime's transaction builder over the apps it was given: sigschemes, policies and
/// token programs. It adds the signature script that spends an output of any of its apps
/// ([`Kit::signature_script`]) and the opening of a new lineage ([`Kit::genesis`]).
///
/// The account and its address belong to no app: their scripts are kaa-core-account's.
pub struct Kit<'a> {
    /// The Argent runtime's builder over the apps.
    builder: TxBuilder<'a>,
    /// The apps: the controllers in use, then the token programs.
    apps: Vec<&'a Artifact>,
    /// The KCC-20 token programs the kit moves.
    tokens: Vec<&'a Token>,
}

impl<'a> Kit<'a> {
    /// A kit over the apps `apps`, at least one: the controllers in use, and whatever else a
    /// transaction of the account may contain.
    pub fn new(apps: &[&'a Artifact]) -> Result<Self> {
        Self::holding(apps, &[])
    }

    /// As [`Kit::new`], with the KCC-20 token programs `tokens`.
    pub fn holding(apps: &[&'a Artifact], tokens: &[&'a Token]) -> Result<Self> {
        let apps: Vec<&'a Artifact> =
            apps.iter().copied().chain(tokens.iter().map(|token| &token.artifact)).collect();
        let (first, rest) = apps.split_first().ok_or(Error::NoApp)?;
        let mut bundle = ArtifactBundle::new(first)?;
        for artifact in rest {
            bundle = bundle.with_artifact(artifact)?;
        }
        let builder = TxBuilder::from_bundle(&bundle)?;
        Ok(Kit { builder, apps, tokens: tokens.to_vec() })
    }
}

impl Kit<'_> {
    /// The signature script that spends an output of `actor` holding `state` through `entry` with
    /// `args`. `actor` is qualified by its app, which must be one of this kit's.
    pub fn signature_script(
        &self,
        actor: &str,
        state: BTreeMap<String, ArtifactValue>,
        entry: &str,
        args: &[ArtifactValue],
    ) -> Result<Vec<u8>> {
        let (app, contract) =
            actor.split_once("::").ok_or_else(|| Error::UnqualifiedActor(actor.into()))?;
        for artifact in &self.apps {
            if artifact_app_alias(&artifact.app) == app
                && artifact.sil_abi.contracts.contains_key(contract)
            {
                return artifact.entry_signature_script(contract, state, entry, args);
            }
        }
        Err(Error::UnknownActor(actor.into()))
    }

    /// Fund one new output of `value` sompi under `script_public_key`: the first output of a
    /// lineage of its own. `funding` is input 0, spent by `signature_script`, and authorizes it,
    /// and it is output 0. `change` outputs, which belong to no covenant, follow it.
    pub fn genesis(
        &self,
        funding: &Coin,
        signature_script: InputSigScript<'_>,
        script_public_key: ScriptPublicKey,
        value: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        let mut context = TxContext::new()
            .input(funding.outpoint, funding.utxo.clone(), signature_script, 0)
            .genesis_output(0, Self::GENESIS_GROUP, script_public_key, value);
        for output in change {
            if output.covenant.is_some() {
                return Err(Error::BoundChange);
            }
            context = context.output(output.script_public_key.clone(), None, output.value);
        }
        self.assemble(&context)
    }

    /// [`Kit::genesis`] of the account `account`, which names a controller already open. Refused if
    /// it names zero.
    pub fn account_genesis(
        &self,
        funding: &Coin,
        signature_script: InputSigScript<'_>,
        account: &Account,
        value: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        account.check_names_a_controller()?;
        self.genesis(funding, signature_script, account.script_public_key(), value, change)
    }

    /// Build `context` with the Argent runtime, which fills every witness, runs every input in the
    /// script engine and commits its compute budget, then commit the storage mass. What a witness
    /// callback of the context refuses comes back as its own reason.
    pub fn assemble(&self, context: &TxContext<'_>) -> Result<Transaction> {
        let mut tx = self.build(context).map_err(|error| match error {
            BuilderError::EntryArgsCallback { input_index, actor, entry, source } => {
                match source.downcast::<Error>() {
                    Ok(refused) => *refused,
                    Err(source) => {
                        BuilderError::EntryArgsCallback { input_index, actor, entry, source }.into()
                    }
                }
            }
            error => error.into(),
        })?;
        tx.commit_storage_mass(&context.entries())?;
        Ok(tx)
    }

    /// [`Kit::assemble`], and require what a node's mempool would: every script passes under its
    /// committed budget, mass is within limits, and the fee reaches the default relay floor. This
    /// is the library's own arithmetic, not a node's.
    pub fn assemble_relayable(&self, context: &TxContext<'_>) -> Result<Transaction> {
        let tx = self.assemble(context)?;
        tx.check_relay(&context.entries())?;
        Ok(tx)
    }

    /// The registered token program that produced `coin`'s script.
    pub(crate) fn token_of(&self, coin: &TokenCoin) -> Result<&Token> {
        for token in &self.tokens {
            if token.script_public_key(self, &coin.state)? == coin.coin.utxo.script_public_key {
                return Ok(token);
            }
        }
        Err(kcc20::Error::UnknownToken(coin.coin.outpoint).into())
    }

    /// The Argent genesis group of the output [`Kit::genesis`] funds. `launch` is the runtime's
    /// namespace for a group that no entry of an actor declares.
    const GENESIS_GROUP: &'static str = "launch::singleton";
}

impl<'a> std::ops::Deref for Kit<'a> {
    fn deref(&self) -> &Self::Target {
        &self.builder
    }

    type Target = TxBuilder<'a>;
}
