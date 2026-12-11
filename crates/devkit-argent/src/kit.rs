//! The kit: transactions of an account and its controllers, built with the
//! Argent runtime.
//!
//! Nothing here talks to a node. Callers supply outpoints and UTXO entries
//! they have verified on their intended network.

use std::collections::BTreeMap;

use argent_runtime::{
    Artifact, ArtifactBundle, ArtifactValue, InputSigScript, TxBuilder, TxContext, artifact_app_alias, covenant_engine_flags,
    materialize_redeem_script,
};
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction, TransactionOutput},
};
use kaspa_txscript::{pay_to_script_hash_signature_script_with_flags, script_class::ScriptClass};
use silverscript_abi::encode_entry_sig_script;

use kaa_account::{Account, AccountRule, Address, AddressRule, Error};

use crate::{
    Coin, Result, Word,
    engine::commit_storage_mass,
    kcc20::{Token, TokenCoin},
};

/// A transaction builder over the apps it was given: sigschemes, policies
/// and token programs. Every library of this
/// workspace takes the same kit. It derives the script of an output of any
/// of its apps ([`Kit::actor_script`]), the witness that spends one
/// ([`Kit::unlock`]) and the opening of a new lineage ([`Kit::launch`]).
/// Each controller's crate calls these with its own actor and state: see
/// [`crate::Controller`].
///
/// The account and its address belong to no app: their scripts are
/// kaa-account's ([`Kit::account`], [`Kit::address`]). A kit for a test
/// that shows what a rule of them stops puts other code in place of the
/// rule in every account it opens or address it pays
/// ([`Kit::with_account_code`], [`Kit::with_address_code`]).
pub struct Kit<'a> {
    builder: Option<TxBuilder<'a>>,
    apps: Vec<&'a Artifact>,
    tokens: Vec<&'a Token>,
    account_code: Vec<(AccountRule, Vec<u8>)>,
    address_code: Vec<(AddressRule, Vec<u8>)>,
}

impl<'a> std::ops::Deref for Kit<'a> {
    type Target = TxBuilder<'a>;
    /// Panics for a kit given no app: it builds no transaction.
    fn deref(&self) -> &Self::Target {
        self.builder.as_ref().expect("a kit given no app builds no transaction")
    }
}

/// The signature script that spends an output of `contract` in `artifact`,
/// holding `state`, through `entry` with `args`: what [`TxBuilder`] builds
/// for an actor input, and what [`Kit::unlock`] returns.
fn entry_witness(
    artifact: &Artifact,
    contract: &str,
    state: BTreeMap<String, ArtifactValue>,
    entry: &str,
    args: &[ArtifactValue],
) -> Result<Vec<u8>> {
    let abi = &artifact.sil_abi;
    let compiled = abi.contracts.get(contract).ok_or_else(|| format!("missing contract {contract}"))?;
    let signature = compiled.entry(entry).ok_or_else(|| format!("missing entry {contract}.{entry}"))?;
    // The runtime resolves a state layout in a bundle's first artifact only.
    let own = TxBuilder::from_bundle(&ArtifactBundle::new(artifact)?)?;
    let physical = own.materialize_actor_state(contract, state)?;
    let redeem = materialize_redeem_script(abi, compiled, &physical)?;
    let args = encode_entry_sig_script(abi, contract, compiled, entry, signature, args)?;
    Ok(pay_to_script_hash_signature_script_with_flags(redeem, args, covenant_engine_flags())?)
}

impl<'a> Kit<'a> {
    /// A kit over the given apps: controllers, and whatever else a
    /// transaction of the account may contain.
    pub fn new(others: &[&'a Artifact]) -> Result<Self> {
        Self::holding(others, &[])
    }

    /// As [`Kit::new`], for a wallet that also moves tokens of these
    /// KCC-20 programs. A token program is somebody else's app: nothing of
    /// the account is compiled with it.
    pub fn holding(others: &[&'a Artifact], tokens: &[&'a Token]) -> Result<Self> {
        let apps: Vec<&'a Artifact> = others.iter().copied().chain(tokens.iter().map(|token| &token.artifact)).collect();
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
        Ok(Kit { builder, apps, tokens: tokens.to_vec(), account_code: vec![], address_code: vec![] })
    }

    /// The kit with `code` in place of the block of `rule` in every account
    /// it opens ([`Account::replacing`]): for a test that shows what the
    /// rule stops.
    pub fn with_account_code(mut self, rule: AccountRule, code: &[u8]) -> Result<Self> {
        if code.len() > rule.block().len() {
            return Err(Error::CodeTooLong.into());
        }
        self.account_code.push((rule, code.to_vec()));
        Ok(self)
    }

    /// The kit with `code` in place of the block of `rule` in every address
    /// it pays or spends ([`Address::replacing`]): for a test that shows
    /// what the rule stops.
    pub fn with_address_code(mut self, rule: AddressRule, code: &[u8]) -> Result<Self> {
        if code.len() > rule.block().len() {
            return Err(Error::CodeTooLong.into());
        }
        self.address_code.push((rule, code.to_vec()));
        Ok(self)
    }
}

impl Kit<'_> {
    /// The account naming `controller` that this kit opens: the standard
    /// one, unless the kit puts other code in place of a rule.
    pub fn account(&self, controller: Hash) -> Result<Account> {
        let mut account = Account::new(controller)?;
        for (rule, code) in &self.account_code {
            account = account.replacing(*rule, code)?;
        }
        Ok(account)
    }

    /// The address of `account_id` that this kit pays and spends: the
    /// standard one, unless the kit puts other code in place of its rule.
    pub fn address(&self, account_id: Hash) -> Result<Address> {
        let mut address = Address::new(account_id)?;
        for (rule, code) in &self.address_code {
            address = address.replacing(*rule, code)?;
        }
        Ok(address)
    }

    /// The script hash inside the address of `account_id`: what a KCC-2
    /// `p2sh/v1` authority value holds for it.
    pub fn address_commitment(&self, account_id: Hash) -> Result<Word> {
        let script = self.address(account_id)?.script();
        if ScriptClass::from_script(&script) != ScriptClass::ScriptHash {
            return Err("the account's receive script is not a pay-to-script-hash script".into());
        }
        // Version 0, then: OP_BLAKE2B, push 32 bytes, the hash, OP_EQUAL.
        Ok(script.script()[2..34].try_into()?)
    }

    /// Whether every coin is an unbound KAS coin at the address of
    /// `account_id`.
    pub fn check_coins(&self, account_id: Hash, coins: &[Coin]) -> Result<()> {
        let script = self.address(account_id)?.script();
        for coin in coins {
            if coin.utxo.covenant_id.is_some() || coin.utxo.script_public_key != script {
                return Err(format!("input {} is not an unbound coin at this account's address", coin.outpoint).into());
            }
        }
        Ok(())
    }

    /// The token programs this kit can move.
    pub fn tokens(&self) -> impl Iterator<Item = &Token> {
        self.tokens.iter().copied()
    }

    /// The P2SH script of an output of `actor` holding `state`. `actor` is
    /// qualified by its app unless it is the account.
    pub fn actor_script(&self, actor: &str, state: BTreeMap<String, ArtifactValue>) -> Result<ScriptPublicKey> {
        Ok(self.genesis_output(actor, state, 1)?.script_public_key)
    }

    /// The signature script that spends an output of `actor` holding
    /// `state` through `entry` with `args`: the entry's witness, with the
    /// actor's app, which must be one of this kit's. `actor` is qualified
    /// by its app unless it is the account.
    pub fn unlock(&self, actor: &str, state: BTreeMap<String, ArtifactValue>, entry: &str, args: &[ArtifactValue]) -> Result<Vec<u8>> {
        let (app, contract) = actor.split_once("::").unwrap_or(("", actor));
        let artifact = match app {
            "" => return Err(format!("{actor} names no app: the account's witness is Account::update").into()),
            app => self
                .apps
                .iter()
                .copied()
                .find(|artifact| artifact_app_alias(&artifact.app) == app && artifact.sil_abi.contracts.contains_key(contract))
                .ok_or_else(|| format!("no app of this kit holds {actor}"))?,
        };
        entry_witness(artifact, contract, state, entry, args)
    }

    /// Append a coin at the address of `account_id` as the next input, with
    /// sequence zero.
    pub fn address_input<'a>(&self, context: TxContext<'a>, account_id: Hash, coin: &Coin) -> Result<TxContext<'a>> {
        Ok(context.input(coin.outpoint, coin.utxo.clone(), self.address(account_id)?.unlock(), 0))
    }

    /// Fund one new output of `actor` holding `state`: the first output of
    /// a lineage of its own. `funding` is input 0 and authorizes it, and it
    /// is output 0. `change` outputs follow it.
    ///
    /// This is how an account is opened, and how a controller's crate opens
    /// a controller. Whoever relies on the result checks it with
    /// [`crate::genesis::verify_singleton_genesis`].
    pub fn launch(
        &self,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        actor: &str,
        state: BTreeMap<String, ArtifactValue>,
        reserve: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        let context = TxContext::new().input(funding.outpoint, funding.utxo.clone(), unlock, 0).actor_genesis_output(
            0,
            "launch::singleton",
            actor,
            state,
            reserve,
        );
        self.launched(context, funding, change)
    }

    /// As [`Kit::launch`], for an output under `script`, which belongs to no
    /// app: how an account is opened.
    pub fn launch_script(
        &self,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        script: ScriptPublicKey,
        reserve: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        let context = TxContext::new().input(funding.outpoint, funding.utxo.clone(), unlock, 0).genesis_output(
            0,
            "launch::singleton",
            script,
            reserve,
        );
        self.launched(context, funding, change)
    }

    fn launched(&self, mut context: TxContext<'_>, funding: &Coin, change: &[TransactionOutput]) -> Result<Transaction> {
        for output in change {
            if output.covenant.is_some() {
                return Err("this output cannot belong to a covenant".into());
            }
            context = context.output(output.script_public_key.clone(), None, output.value);
        }
        let mut tx = self.build(&context)?;
        commit_storage_mass(&mut tx, std::slice::from_ref(&funding.utxo))?;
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
        Err(format!("input {} is not an output of a token program this kit knows, holding the stated state", coin.coin.outpoint)
            .into())
    }
}
