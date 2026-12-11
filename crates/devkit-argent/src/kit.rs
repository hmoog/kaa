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
use kaa_account::{Account, AccountState, Coin, Framework, Result};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, Transaction, UtxoEntry},
};
use kaspa_txscript::pay_to_script_hash_signature_script_with_flags;
use serde::{Deserialize, Serialize};
use silverscript_abi::encode_entry_sig_script;

use crate::{
    engine::commit_storage_mass,
    kcc20::Token,
    spend::{SigScheme, Spend},
};

/// Where [`AccountExt::begin`] puts the account, the controller it names and
/// the account's successor. The account's script enforces less: the
/// account stands at any input, its successor at any output, bound to the
/// account's input, and the controller it names at the input right after
/// it. These three are the library's layout for one account, with the
/// account in front.
pub const ACCOUNT_INPUT: usize = 0;
pub const CONTROLLER_INPUT: usize = ACCOUNT_INPUT + 1;
pub const ACCOUNT_OUTPUT: usize = ACCOUNT_INPUT;

/// A transaction builder over the framework and the apps it was given:
/// sigschemes, policies and token programs. Every library of this
/// workspace takes the same kit. It derives the script of an output of any
/// of its apps ([`Kit::actor_script`]), the witness that spends one
/// ([`Kit::unlock`]) and the opening of a new lineage ([`Kit::launch`]).
/// Each controller's crate calls these with its own actor and state: see
/// [`crate::Controller`].
///
/// The account's address belongs to no controller. Its script and witness
/// depend on an account ID alone, and are the framework's
/// ([`Framework::address_script`]).
pub struct Kit<'a> {
    builder: Option<TxBuilder<'a>>,
    framework: &'a Framework,
    apps: Vec<&'a Artifact>,
    tokens: Vec<&'a Token>,
}

impl<'a> std::ops::Deref for Kit<'a> {
    type Target = TxBuilder<'a>;
    /// Panics for a kit given no app: it builds no transaction.
    fn deref(&self) -> &Self::Target {
        self.builder.as_ref().expect("a kit given no app builds no transaction")
    }
}

/// One output of a transaction as its creator describes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    /// Sompi.
    pub value: u64,
    pub script: ScriptPublicKey,
    /// The covenant the output belongs to, and the input that admits it.
    /// `None` for an ordinary output.
    #[serde(default)]
    pub covenant: Option<CovenantBinding>,
}

impl Output {
    /// An output that belongs to no covenant.
    pub const fn unbound(value: u64, script: ScriptPublicKey) -> Self {
        Self { value, script, covenant: None }
    }

    /// The covenant ID the output carries: zero for none.
    pub fn covenant_id(&self) -> Hash {
        self.covenant.map(|binding| binding.covenant_id).unwrap_or_default()
    }

    /// `None`, for an output that must belong to no covenant.
    pub fn unbound_binding(&self) -> Result<Option<CovenantBinding>> {
        match self.covenant {
            None => Ok(None),
            Some(_) => Err("this output cannot belong to a covenant".into()),
        }
    }
}

/// A controller on the path from the account to the sigscheme that decides:
/// the account names it, or the policy before it does, and it names what
/// follows. A sigscheme is a controller that checks a signature and names
/// no other controller.
///
/// A policy checks no signature. It asks for the output it names among the
/// inputs. So the script that spends it is complete before anything is
/// signed, and the library of a sigscheme can lay a policy into the
/// transaction it signs without knowing the policy's script. The policy's
/// own crate makes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    /// Its covenant ID: what the account or the policy before it names.
    pub id: Hash,
    pub coin: Coin,
    /// The complete signature script that spends it.
    pub unlock: Vec<u8>,
    /// The script of its successor. The successor is bound to the input
    /// the policy is spent at, may stand at any output, and keeps the
    /// policy's value.
    pub script: ScriptPublicKey,
    /// Whether the policy's script asks that the input right before it come
    /// back as it was: that the first output that input authorizes, as the
    /// script engine finds it by its binding, hold the script of that
    /// input. The spend path of a recovery policy asks it, so that the
    /// account it serves, which stands there, stays. An input before it
    /// that authorizes no output, such as a coin outside every covenant,
    /// does not come back in that sense, and the script refuses it. At
    /// input 0 the script asks nothing. A library that lays the policy in
    /// refuses a layout that breaks it: see [`Policy::check_laid_in`].
    #[serde(default)]
    pub holds_input_before: bool,
    /// The controller the policy's script asks for among the inputs, as the
    /// policy's library knows it: the next policy on the way to the
    /// controller that signs, or that controller. `None` if its library
    /// does not say. A spend refuses a policy that asks for a controller
    /// the spend does not hold, and a policy on no account's way.
    #[serde(default)]
    pub asks_for: Option<Hash>,
    /// The covenant IDs the policy's successor names, as the policy's
    /// library knows them. A spend refuses a policy that comes back changed
    /// and names an account of the spend.
    #[serde(default)]
    pub names: Vec<Hash>,
}

impl Policy {
    /// The successor of the policy spent at input `index`, bound to that
    /// input, as a sigscheme that signs outputs commits to it. It may
    /// stand at any output.
    pub fn created(&self, index: usize) -> Output {
        Output {
            value: self.coin.utxo.amount,
            script: self.script.clone(),
            covenant: Some(CovenantBinding::new(index as u16, self.id)),
        }
    }

    /// Whether the policy comes back under another script than it has: its
    /// state changes. A policy that comes back as it was leaves its
    /// controller exactly as the transaction found it. One that changes
    /// does something lasting to a controller, and whoever signs should
    /// be told so: this is all the library of a sigscheme can read off a
    /// policy it does not know.
    pub fn changed(&self) -> bool {
        self.script != self.coin.utxo.script_public_key
    }

    /// The policy's output after a transaction that spent it at input
    /// `index`: the output bound to that input, wherever it stands.
    pub fn successor(&self, tx: &Transaction, index: usize) -> Result<Coin> {
        Coin::continued(tx, index, self.id, "policy")
    }

    /// Whether `tx`, which spends `entries` in input order, lays the policy
    /// in at input `index` as its script asks: the policy is that input,
    /// one output is its successor, bound to that input wherever it
    /// stands, and a policy that holds the input before it stands at
    /// input 0 or behind a covenant input whose first authorized output
    /// holds the script that input had.
    pub fn check_laid_in(&self, tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Result<()> {
        check_entries(tx, entries)?;
        if tx.inputs.get(index).map(|input| input.previous_outpoint) != Some(self.coin.outpoint) {
            return Err(format!("input {index} is not the policy laid in there").into());
        }
        Coin::continued_at(&tx.outputs, index, self.id, "policy")?;
        if self.holds_input_before && index > 0 {
            let before = &entries[index - 1];
            let Some(id) = before.covenant_id else {
                return Err(format!(
                    "the policy at input {index} holds the input before it, and that input belongs to no covenant, so it authorizes no output"
                )
                .into());
            };
            // The first output the input before authorizes, as the engine
            // finds it: bound to that input under the ID it carries.
            let first = tx.outputs.iter().find(|output| output.covenant == Some(CovenantBinding::new((index - 1) as u16, id)));
            match first {
                None => {
                    return Err(
                        format!("the policy at input {index} holds the input before it, and that input authorizes no output").into()
                    );
                }
                Some(output) if output.script_public_key != before.script_public_key => {
                    return Err(format!(
                        "the policy at input {index} holds the input before it, and that input does not come back with its script"
                    )
                    .into());
                }
                Some(_) => {}
            }
        }
        Ok(())
    }
}

/// Whether `entries` are the UTXO entries of `tx`, one per input.
fn check_entries(tx: &Transaction, entries: &[UtxoEntry]) -> Result<()> {
    if entries.len() != tx.inputs.len() {
        return Err("every input needs its UTXO entry, in input order".into());
    }
    Ok(())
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
    /// A kit over `framework` and the given apps: controllers, and
    /// whatever else a transaction of the account may contain.
    pub fn new(framework: &'a Framework, others: &[&'a Artifact]) -> Result<Self> {
        Self::holding(framework, others, &[])
    }

    /// As [`Kit::new`], for a wallet that also moves tokens of these
    /// KCC-20 programs. A token program is somebody else's app: nothing of
    /// the framework is compiled with it.
    pub fn holding(framework: &'a Framework, others: &[&'a Artifact], tokens: &[&'a Token]) -> Result<Self> {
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
        Ok(Kit { builder, framework, apps, tokens: tokens.to_vec() })
    }
}

impl Kit<'_> {
    /// The framework this kit builds for.
    pub fn framework(&self) -> &Framework {
        self.framework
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
    /// `state` through `entry` with `args`: [`entry_witness`] with the
    /// actor's app, which must be one of this kit's. `actor` is qualified
    /// by its app unless it is the account.
    pub fn unlock(&self, actor: &str, state: BTreeMap<String, ArtifactValue>, entry: &str, args: &[ArtifactValue]) -> Result<Vec<u8>> {
        let (app, contract) = actor.split_once("::").unwrap_or(("", actor));
        let artifact = match app {
            "" => return Err(format!("{actor} names no app: the account's witness is Account::unlock").into()),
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
        Ok(context.input(coin.outpoint, coin.utxo.clone(), self.framework.address_unlock(account_id)?, 0))
    }

    /// Fund one new output of `actor` holding `state`: the first output of
    /// a lineage of its own. `funding` is input 0 and authorizes it, and it
    /// is output 0. `change` outputs follow it.
    ///
    /// This is how an account is opened, and how a controller's crate opens
    /// a controller. Whoever relies on the result checks it with
    /// [`kaa_account::genesis::verify_singleton_genesis`].
    pub fn launch(
        &self,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        actor: &str,
        state: BTreeMap<String, ArtifactValue>,
        reserve: u64,
        change: &[Output],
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
        change: &[Output],
    ) -> Result<Transaction> {
        let context = TxContext::new().input(funding.outpoint, funding.utxo.clone(), unlock, 0).genesis_output(
            0,
            "launch::singleton",
            script,
            reserve,
        );
        self.launched(context, funding, change)
    }

    fn launched(&self, mut context: TxContext<'_>, funding: &Coin, change: &[Output]) -> Result<Transaction> {
        for output in change {
            context = context.output(output.script.clone(), output.unbound_binding()?, output.value);
        }
        let mut tx = self.build(&context)?;
        commit_storage_mass(&mut tx, std::slice::from_ref(&funding.utxo))?;
        Ok(tx)
    }
}

/// What the kit adds to an [`Account`]: its opening, its place in a
/// transaction the Argent runtime builds, and the spend builder.
pub trait AccountExt {
    /// Fund a new account that names a controller already open: `funding`
    /// is input 0 and authorizes it, and it is output 0. `change` outputs
    /// follow it. Open and verify the controller first: the account needs
    /// its covenant ID, and is exactly as sound as the output behind it.
    fn genesis(
        kit: &Kit<'_>,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &AccountState,
        reserve: u64,
        change: &[Output],
    ) -> Result<Transaction>;

    /// Start a transaction of this account: the account as input 0 and its
    /// successor, holding `next`, as output 0. The caller appends the
    /// controller the account names as input 1, and whatever else the
    /// transaction holds.
    fn begin<'a>(&self, kit: &Kit<'_>, next: &AccountState) -> Result<TxContext<'a>>;

    /// Append the account to `context` as input `index`, and its successor,
    /// holding `next` and bound to that input, as the next output, wherever
    /// that stands. Refused unless `context` holds `index` inputs already.
    /// The caller appends the controller the account names right after it,
    /// as input `index + 1`; [`Account::check_paired`] checks the finished
    /// transaction.
    fn enter<'a>(&self, kit: &Kit<'_>, context: TxContext<'a>, next: &AccountState, index: usize) -> Result<TxContext<'a>>;

    /// Append the account to `context` as input `index`, closing: it names
    /// zero next and has no successor. Refused unless `context` holds
    /// `index` inputs already. The caller appends the controller the account
    /// names right after it, as input `index + 1`.
    fn enter_closing<'a>(&self, kit: &Kit<'_>, context: TxContext<'a>, index: usize) -> Result<TxContext<'a>>;

    /// The account's successor for an account spent at input `index`, bound
    /// to that input, as a controller that signs outputs commits to it. It
    /// may stand at any output.
    fn created(&self, kit: &Kit<'_>, next: &AccountState, index: usize) -> Result<Output>;

    /// Start a spend of this account that `signer` signs and leaves
    /// holding `next`: the builder [`Spend`]. With nothing more it pays
    /// nothing and changes nothing but the signer.
    fn spend<S: SigScheme>(&self, signer: S, next: S::State) -> Spend<S>;
}

impl AccountExt for Account {
    fn genesis(
        kit: &Kit<'_>,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &AccountState,
        reserve: u64,
        change: &[Output],
    ) -> Result<Transaction> {
        initial.check()?;
        kit.launch_script(funding, unlock, Account::script(kit.framework(), initial)?, reserve, change)
    }

    fn begin<'a>(&self, kit: &Kit<'_>, next: &AccountState) -> Result<TxContext<'a>> {
        append(self, kit, TxContext::new(), next, ACCOUNT_INPUT)
    }

    fn enter<'a>(&self, kit: &Kit<'_>, context: TxContext<'a>, next: &AccountState, index: usize) -> Result<TxContext<'a>> {
        check_entering(&context, index)?;
        append(self, kit, context, next, index)
    }

    fn enter_closing<'a>(&self, kit: &Kit<'_>, context: TxContext<'a>, index: usize) -> Result<TxContext<'a>> {
        check_entering(&context, index)?;
        let unlock = Account::unlock_closing(kit.framework(), &self.state)?;
        Ok(context.input(self.coin.outpoint, self.coin.utxo.clone(), unlock, 0))
    }

    fn created(&self, kit: &Kit<'_>, next: &AccountState, index: usize) -> Result<Output> {
        Ok(Output {
            value: self.coin.utxo.amount,
            script: Account::script(kit.framework(), next)?,
            covenant: Some(CovenantBinding::new(index as u16, self.id)),
        })
    }

    fn spend<S: SigScheme>(&self, signer: S, next: S::State) -> Spend<S> {
        Spend::new(self.clone(), signer, next)
    }
}

/// Refused unless `context` holds `index` inputs already.
fn check_entering(context: &TxContext<'_>, index: usize) -> Result<()> {
    if context.inputs.len() != index {
        return Err(format!("the account enters at input {index}, and the transaction holds {} inputs", context.inputs.len()).into());
    }
    Ok(())
}

/// The account as input `index` of `context`, and its successor holding
/// `next`, bound to that input, as the next output.
fn append<'a>(account: &Account, kit: &Kit<'_>, context: TxContext<'a>, next: &AccountState, index: usize) -> Result<TxContext<'a>> {
    let unlock = Account::unlock(kit.framework(), &account.state, next.controller)?;
    Ok(context.input(account.coin.outpoint, account.coin.utxo.clone(), unlock, 0).output(
        Account::script(kit.framework(), next)?,
        Some(CovenantBinding::new(index as u16, account.id)),
        account.coin.utxo.amount,
    ))
}
