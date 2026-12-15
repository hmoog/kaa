//! The kit: transactions of an account and its controllers, built with the Argent runtime.
//!
//! Nothing here talks to a node. Callers supply outpoints and UTXO entries they have verified on
//! their intended network.

use std::collections::BTreeMap;

use argent_runtime::{
    Artifact, ArtifactBundle, ArtifactValue, BuilderError, InputSigScript, TxBuilder, TxContext,
    artifact_app_alias,
};
use kaa_devkit_wallet::{Coin, Framework, Result, TransactionExt};
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction, TransactionOutput},
};

use crate::{
    ArtifactExt, TxContextExt,
    kcc20::{Token, TokenCoin},
};

/// A transaction builder over the apps it was given: sigschemes, policies and token programs. Every
/// library of this workspace takes the same kit. It derives the script of an output of any of its
/// apps ([`Kit::actor_script`]), the witness that spends one ([`Kit::unlock`]) and the opening of a
/// new lineage ([`Kit::launch`]). Each controller's crate calls these with its own actor and state:
/// see [`crate::Controller`].
///
/// The account and its address belong to no app: their scripts are kaa-core-account's, as the kit's
/// [`Kit::framework`] gives them.
pub struct Kit<'a> {
    /// The Argent runtime's builder over the apps. `None` for a kit given no app.
    builder: Option<TxBuilder<'a>>,
    /// The apps: the controllers in use, then the token programs.
    apps: Vec<&'a Artifact>,
    /// The KCC-20 token programs the kit moves.
    tokens: Vec<&'a Token>,
    /// The account and the address the kit opens, pays and spends.
    pub framework: Framework,
}

impl<'a> std::ops::Deref for Kit<'a> {
    type Target = TxBuilder<'a>;
    /// Panics for a kit given no app: it builds no transaction.
    fn deref(&self) -> &Self::Target {
        self.builder.as_ref().expect("a kit given no app builds no transaction")
    }
}

impl<'a> Kit<'a> {
    /// A kit over the given apps: controllers, and whatever else a transaction of the account may
    /// contain.
    pub fn new(others: &[&'a Artifact]) -> Result<Self> {
        Self::holding(others, &[])
    }

    /// As [`Kit::new`], for a wallet that also moves tokens of these KCC-20 programs. A token
    /// program is somebody else's app: nothing of the account is compiled with it.
    pub fn holding(others: &[&'a Artifact], tokens: &[&'a Token]) -> Result<Self> {
        let apps: Vec<&'a Artifact> =
            others.iter().copied().chain(tokens.iter().map(|token| &token.artifact)).collect();
        let builder = match apps.split_first() {
            None => None,
            Some((first, rest)) => {
                let mut bundle = ArtifactBundle::new(first)?;
                for artifact in rest {
                    bundle = bundle.with_artifact(artifact)?;
                }
                Some(TxBuilder::from_bundle(&bundle)?)
            }
        };
        Ok(Kit { builder, apps, tokens: tokens.to_vec(), framework: Framework::default() })
    }
}

impl Kit<'_> {
    /// The token programs this kit can move.
    pub fn tokens(&self) -> impl Iterator<Item = &Token> {
        self.tokens.iter().copied()
    }

    /// The P2SH script of an output of `actor` holding `state`. `actor` is qualified by its app
    /// unless it is the account.
    pub fn actor_script(
        &self,
        actor: &str,
        state: BTreeMap<String, ArtifactValue>,
    ) -> Result<ScriptPublicKey> {
        Ok(self.genesis_output(actor, state, 1)?.script_public_key)
    }

    /// The signature script that spends an output of `actor` holding `state` through `entry` with
    /// `args`: the entry's witness, with the actor's app, which must be one of this kit's. `actor`
    /// is qualified by its app unless it is the account.
    pub fn unlock(
        &self,
        actor: &str,
        state: BTreeMap<String, ArtifactValue>,
        entry: &str,
        args: &[ArtifactValue],
    ) -> Result<Vec<u8>> {
        let (app, contract) = actor.split_once("::").unwrap_or(("", actor));
        let artifact = match app {
            "" => {
                return Err(format!(
                    "{actor} names no app: the account's witness comes from its Account"
                )
                .into());
            }
            app => self
                .apps
                .iter()
                .copied()
                .find(|artifact| {
                    artifact_app_alias(&artifact.app) == app
                        && artifact.sil_abi.contracts.contains_key(contract)
                })
                .ok_or_else(|| format!("no app of this kit holds {actor}"))?,
        };
        artifact.entry_witness(contract, state, entry, args)
    }

    /// Append a coin at the address of `account_id` as the next input, with sequence zero.
    pub fn address_input<'a>(
        &self,
        context: TxContext<'a>,
        account_id: Hash,
        coin: &Coin,
    ) -> Result<TxContext<'a>> {
        Ok(context.input(
            coin.outpoint,
            coin.utxo.clone(),
            self.framework.address(account_id)?.signature_script().to_vec(),
            0,
        ))
    }

    /// Fund one new output of `actor` holding `state`: the first output of a lineage of its own.
    /// `funding` is input 0 and authorizes it, and it is output 0. `change` outputs follow it.
    ///
    /// This is how an account is opened, and how a controller's crate opens a controller. Whoever
    /// relies on the result checks it with [`TransactionExt::verify_singleton_genesis`].
    pub fn launch(
        &self,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        actor: &str,
        state: BTreeMap<String, ArtifactValue>,
        reserve: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        let context = TxContext::new()
            .input(funding.outpoint, funding.utxo.clone(), unlock, 0)
            .actor_genesis_output(0, "launch::singleton", actor, state, reserve);
        self.launched(context, change)
    }

    /// As [`Kit::launch`], for an output under `script`, which belongs to no app: how an account is
    /// opened.
    pub fn launch_script(
        &self,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        script: ScriptPublicKey,
        reserve: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        let context = TxContext::new()
            .input(funding.outpoint, funding.utxo.clone(), unlock, 0)
            .genesis_output(0, "launch::singleton", script, reserve);
        self.launched(context, change)
    }

    /// Finish a launch: append the `change` outputs, which belong to no covenant, and assemble the
    /// transaction.
    fn launched(
        &self,
        mut context: TxContext<'_>,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        for output in change {
            if output.covenant.is_some() {
                return Err("this output cannot belong to a covenant".into());
            }
            context = context.output(output.script_public_key.clone(), None, output.value);
        }
        self.assemble(&context)
    }

    /// Build `context` with the Argent runtime, which fills every witness, runs every input in the
    /// script engine and commits its compute budget, then commit the storage mass. A spend in the
    /// context signs here ([`crate::Spend::append`]), and what it refuses comes back as its own
    /// reason.
    pub fn assemble(&self, context: &TxContext<'_>) -> Result<Transaction> {
        let mut tx = self.build(context).map_err(|error| -> Box<dyn std::error::Error> {
            match error {
                BuilderError::EntryArgsCallback { source, .. } => source,
                error => error.into(),
            }
        })?;
        tx.commit_storage_mass(&context.entries())?;
        Ok(tx)
    }

    /// [`Kit::assemble`], and require what a node's mempool would: every script passes under its
    /// committed budget, mass is within limits, and the fee reaches the default relay floor. This
    /// is the library's own arithmetic, not a node's.
    pub fn prove(&self, context: &TxContext<'_>) -> Result<Transaction> {
        let tx = self.assemble(context)?;
        tx.check_relay(&context.entries())?;
        Ok(tx)
    }
}

impl Kit<'_> {
    /// The registered token program that produced `coin`'s script.
    pub(crate) fn token_of(&self, coin: &TokenCoin) -> Result<&Token> {
        for token in self.tokens() {
            if token.script(self, &coin.state)? == coin.coin.utxo.script_public_key {
                return Ok(token);
            }
        }
        Err(format!(
            "input {} is not an output of a token program this kit knows, holding the stated state",
            coin.coin.outpoint
        )
        .into())
    }
}
