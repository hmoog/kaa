//! The account and its address: scripts, witnesses and transaction parts.
//!
//! Nothing here talks to a node. Callers supply outpoints and UTXO entries
//! they have verified on their intended network.

use std::collections::BTreeMap;

use argent_runtime::{
    Artifact, ArtifactBundle, ArtifactValue, InputSigScript, TxBuilder, TxContext, artifact_app_alias, covenant_engine_flags,
    materialize_redeem_script,
};
use kaspa_addresses::{Address, Prefix};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, Transaction, TransactionOutpoint, TransactionOutput, UtxoEntry},
};
use kaspa_txscript::{
    extract_script_pub_key_address,
    opcodes::codes::{OpData32, OpFalse},
    pay_to_script_hash_signature_script_with_flags,
};
use serde::{Deserialize, Serialize};
use silverscript_abi::encode_entry_sig_script;

use crate::{
    Result, Word,
    genesis::verify_singleton_genesis,
    kcc20::Token,
    scripts::{self, AccountRule, AddressRule, Template},
    spend::{SigScheme, Spend},
    vm::commit_storage_mass,
};

/// Where [`Account::begin`] puts the account, the controller it names and
/// the account's successor. The account's script enforces less: the
/// account stands at any input, its successor at any output, bound to the
/// account's input, and the controller it names at the input right after
/// it. These three are the library's layout for one account, with the
/// account in front.
pub const ACCOUNT_INPUT: usize = 0;
pub const CONTROLLER_INPUT: usize = ACCOUNT_INPUT + 1;
pub const ACCOUNT_OUTPUT: usize = ACCOUNT_INPUT;

/// The two scripts of the framework, written opcode by opcode
/// ([`crate::scripts`]). No controller is part of them, so writing or
/// replacing a controller changes neither.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Framework {
    pub account: Template,
    pub address: Template,
}

impl Framework {
    /// The framework's two scripts.
    pub fn standard() -> Self {
        Self { account: scripts::account(), address: scripts::address() }
    }

    /// The framework with one rule of the account's script, of the address
    /// script, or of each taken out: for a test that shows what the rule
    /// stops.
    pub fn weakened(account: Option<AccountRule>, address: Option<AddressRule>) -> Self {
        Self { account: scripts::account_without(account), address: scripts::address_without(address) }
    }

    /// A kit over the framework and the given apps: controllers, and
    /// whatever else a transaction of the account may contain.
    pub fn kit<'a>(&'a self, others: &[&'a Artifact]) -> Result<Kit<'a>> {
        self.kit_holding(others, &[])
    }

    /// As [`Framework::kit`], for a wallet that also moves tokens of these
    /// KCC-20 programs. A token program is somebody else's app: nothing of
    /// the framework is compiled with it.
    pub fn kit_holding<'a>(&'a self, others: &[&'a Artifact], tokens: &[&'a Token]) -> Result<Kit<'a>> {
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
        Ok(Kit { builder, framework: self, apps, tokens: tokens.to_vec() })
    }

    /// The size of each script in bytes, by name.
    pub fn script_bytes(&self) -> Vec<(String, usize)> {
        vec![("Account".into(), self.account.len()), ("Address".into(), self.address.len())]
    }
}

/// A transaction builder over the framework and the apps it was given:
/// sigschemes, policies and token programs. Every library of this
/// workspace takes the same kit. It derives the script of an output of any
/// of its apps ([`Kit::actor_script`]), the witness that spends one
/// ([`Kit::unlock`]) and the opening of a new lineage ([`Kit::launch`]).
/// Each controller's crate calls these with its own actor and state: see
/// [`crate::Controller`].
///
/// The account's address belongs to no controller. Its script, witness and
/// the inputs it releases depend on an account ID alone, and are here.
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

/// What an account output holds: the covenant ID of its controller, and
/// nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountState {
    /// The controller. Whatever it approves, the account follows.
    pub controller: Word,
}

impl AccountState {
    pub fn naming(controller: Hash) -> Self {
        Self { controller: controller.as_bytes() }
    }

    /// Whether the state names an output. A script holds whatever 32 bytes
    /// it is given, and zero is the covenant ID of every ordinary coin. The
    /// account's script never lets an account come to name zero: naming
    /// zero next closes it.
    pub fn check(&self) -> Result<()> {
        if self.controller == [0; 32] {
            return Err("an account names a controller".into());
        }
        Ok(())
    }
}

/// An outpoint and the UTXO entry stored there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coin {
    pub outpoint: TransactionOutpoint,
    pub utxo: UtxoEntry,
}

impl Coin {
    /// Output `index` of `tx`, with whatever covenant ID it carries.
    pub fn from_output(tx: &Transaction, index: u32) -> Result<Self> {
        let output = tx.outputs.get(index as usize).ok_or("missing transaction output")?;
        Ok(Self {
            outpoint: TransactionOutpoint::new(tx.id(), index),
            utxo: UtxoEntry::new(
                output.value,
                output.script_public_key.clone(),
                0,
                tx.is_coinbase(),
                output.covenant.map(|binding| binding.covenant_id),
            ),
        })
    }

    /// The successor in `tx` of the covenant `id` spent at input `input`,
    /// wherever it stands: see [`Coin::continued_at`]. `what` names the
    /// covenant in errors.
    pub fn continued(tx: &Transaction, input: usize, id: Hash, what: &str) -> Result<Self> {
        let index = Self::continued_at(&tx.outputs, input, id, what)?;
        Self::from_output(tx, index as u32)
    }

    /// Where the successor of the covenant `id` spent at input `input`
    /// stands among `outputs`: the one output bound to that input under
    /// `id`, at whatever index. That is the output the script engine gives
    /// the input as the first it authorizes. Refused unless exactly one
    /// output carries `id` and it is bound to `input`: every lineage of
    /// this workspace stays one output, and its scripts refuse a second.
    pub fn continued_at(outputs: &[TransactionOutput], input: usize, id: Hash, what: &str) -> Result<usize> {
        let carrying: Vec<usize> = outputs
            .iter()
            .enumerate()
            .filter(|(_, output)| output.covenant.is_some_and(|binding| binding.covenant_id == id))
            .map(|(at, _)| at)
            .collect();
        match carrying[..] {
            [] => Err(format!("no output continues the {what} spent at input {input}").into()),
            [at] if outputs[at].covenant.map(|binding| usize::from(binding.authorizing_input)) == Some(input) => Ok(at),
            [at] => Err(format!("output {at} continues the {what}, and is not bound to input {input}, where it is spent").into()),
            _ => Err(format!("{} outputs continue the {what} spent at input {input}, and a lineage stays one output", carrying.len())
                .into()),
        }
    }

    /// Whether this is a live output of the covenant `id` under `script`.
    /// The code of a controller asks this of its own output.
    pub fn check_live(&self, id: Hash, script: &ScriptPublicKey, what: &str) -> Result<()> {
        if self.utxo.covenant_id != Some(id) || id == Hash::default() {
            return Err(format!("{what} UTXO does not carry the stated covenant ID").into());
        }
        if self.utxo.script_public_key != *script {
            return Err(format!("{what} UTXO does not hold its script with the stated state").into());
        }
        Ok(())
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

/// The live output of one account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Account {
    /// Its covenant ID: the account ID.
    pub id: Hash,
    pub coin: Coin,
    pub state: AccountState,
}

/// The signature script that spends an output of `contract` in `artifact`,
/// holding `state`, through `entry` with `args`.
///
/// This is the direct form of what [`TxBuilder`] builds for an actor input.
/// It lets a caller construct transactions the runtime would refuse to
/// build, which is what a test of a refusal needs. [`Kit::unlock`] is the
/// same for an actor of a kit's apps. This one takes any compiled app,
/// which may be somebody else's, so it stays a function.
pub fn entry_witness(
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

    /// The account's receive script. Pay it with an ordinary unbound output.
    ///
    /// Refused for zero: no account has that ID, and a coin paid there is
    /// released by nothing.
    pub fn address_script(&self, account_id: Hash) -> Result<ScriptPublicKey> {
        if account_id == Hash::default() {
            return Err("an address needs a nonzero account ID".into());
        }
        Ok(self.framework.address.script(&account_id.as_bytes()))
    }

    /// The script hash inside the account's receive address: what a KCC-2
    /// `p2sh/v1` authority value holds for it.
    pub fn address_commitment(&self, account_id: Hash) -> Result<Word> {
        let script = self.address_script(account_id)?;
        let program = script.script();
        // Version 0, then: OP_BLAKE2B, push 32 bytes, the hash, OP_EQUAL.
        if script.version() != 0 || program.len() != 35 || program[..2] != [0xaa, 0x20] || program[34] != 0x87 {
            return Err("the account's receive script is not a pay-to-script-hash script".into());
        }
        Ok(program[2..34].try_into()?)
    }

    /// The account's receive address: the address of
    /// [`Kit::address_script`]. It depends on the account ID and on nothing
    /// else. This is the account ID in the form a KAS output can carry: the
    /// script behind it has one rule, that the account is among the inputs.
    /// The address is a hash, so the ID cannot be read back from it.
    pub fn receive_address(&self, account_id: Hash, prefix: Prefix) -> Result<Address> {
        Ok(extract_script_pub_key_address(&self.address_script(account_id)?, prefix)?)
    }

    /// The signature script that spends a coin at the address of
    /// `account_id`. It holds no secret: the address script only looks for
    /// the account.
    ///
    /// It is the push of the address script, and nothing else.
    pub fn address_unlock(&self, account_id: Hash) -> Result<Vec<u8>> {
        let redeem = self.framework.address.redeem(&account_id.as_bytes());
        Ok(pay_to_script_hash_signature_script_with_flags(redeem, vec![], covenant_engine_flags())?)
    }

    /// Whether every coin is an unbound KAS coin at the address of
    /// `account_id`.
    pub fn check_coins(&self, account_id: Hash, coins: &[Coin]) -> Result<()> {
        let script = self.address_script(account_id)?;
        for coin in coins {
            if coin.utxo.covenant_id.is_some() || coin.utxo.script_public_key != script {
                return Err(format!("input {} is not an unbound coin at this account's address", coin.outpoint).into());
            }
        }
        Ok(())
    }

    /// Append a coin at the address of `account_id` as the next input, with
    /// sequence zero.
    pub fn address_input<'a>(&self, context: TxContext<'a>, account_id: Hash, coin: &Coin) -> Result<TxContext<'a>> {
        Ok(context.input(coin.outpoint, coin.utxo.clone(), self.address_unlock(account_id)?, 0))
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

impl Account {
    /// The P2SH script of an account holding `state`.
    pub fn script(kit: &Kit<'_>, state: &AccountState) -> Result<ScriptPublicKey> {
        Ok(kit.framework.account.script(&state.controller))
    }

    /// The signature script that spends an account holding `state` and
    /// leaves it naming `next_controller`. It holds no secret: the account
    /// only looks for the output it names.
    pub fn unlock(kit: &Kit<'_>, state: &AccountState, next_controller: Word) -> Result<Vec<u8>> {
        let redeem = kit.framework.account.redeem(&state.controller);
        let args = [&[OpData32][..], &next_controller[..]].concat();
        Ok(pay_to_script_hash_signature_script_with_flags(redeem, args, covenant_engine_flags())?)
    }

    /// The signature script that spends an account holding `state` for the
    /// last time: it names zero next, and the account closes. It does not
    /// come back, and its value goes wherever its controller approves.
    pub fn unlock_closing(kit: &Kit<'_>, state: &AccountState) -> Result<Vec<u8>> {
        let redeem = kit.framework.account.redeem(&state.controller);
        Ok(pay_to_script_hash_signature_script_with_flags(redeem, vec![OpFalse], covenant_engine_flags())?)
    }

    /// Fund a new account that names a controller already open: `funding`
    /// is input 0 and authorizes it, and it is output 0. `change` outputs
    /// follow it. Open and verify the controller first: the account needs
    /// its covenant ID, and is exactly as sound as the output behind it.
    pub fn genesis(
        kit: &Kit<'_>,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &AccountState,
        reserve: u64,
        change: &[Output],
    ) -> Result<Transaction> {
        initial.check()?;
        kit.launch_script(funding, unlock, Self::script(kit, initial)?, reserve, change)
    }

    /// Verify the singleton account in an accepted funding transaction and
    /// return it with its account ID.
    ///
    /// The output must hold the account script with `state`. Verify the
    /// controller it names first, with its own crate's check: an account is
    /// exactly as sound as the output it names.
    ///
    /// The caller must separately establish that the transaction was
    /// accepted on the intended network, and must pin the returned account
    /// ID. Anyone can fund another genuine account that names the same
    /// controller.
    pub fn verify_genesis(tx: &Transaction, kit: &Kit<'_>, state: &AccountState) -> Result<Account> {
        state.check()?;
        let (id, coin) = verify_singleton_genesis(tx, &Self::script(kit, state)?, "account")?;
        Ok(Account { id, coin, state: *state })
    }

    /// Whether this is the live account output it claims to be.
    pub fn check(&self, kit: &Kit<'_>) -> Result<()> {
        let utxo = &self.coin.utxo;
        if utxo.covenant_id != Some(self.id) || self.id == Hash::default() {
            return Err("account UTXO does not carry the account ID".into());
        }
        if utxo.script_public_key != Self::script(kit, &self.state)? {
            return Err("account UTXO does not hold the stated controller".into());
        }
        Ok(())
    }

    /// Whether the account stands at input `index` of `tx`. A controller
    /// whose witness says where its account stands, as the
    /// one-time-signature sigscheme's does, needs this to hold.
    pub fn check_input(&self, tx: &Transaction, index: usize) -> Result<()> {
        if tx.inputs.get(index).map(|input| input.previous_outpoint) != Some(self.coin.outpoint) {
            return Err(format!("the witness points at input {index}, and the account it acts for is not there").into());
        }
        Ok(())
    }

    /// Where each of `accounts` stands in `tx`, which spends `entries` in
    /// input order, checked against the account's script before anything is
    /// signed: each account is one input, the input right after it carries
    /// the covenant ID it names, and exactly one output carries its ID,
    /// bound to its input, at any index. The script refuses the rest
    /// anyway. Checking here gives a reason instead of a failed execution.
    ///
    /// Refused as well: two of `accounts` that name one controller. A
    /// controller is one input, and it stands right after one account only,
    /// so the scripts refuse that transaction in every order of its inputs.
    pub fn check_paired(tx: &Transaction, entries: &[UtxoEntry], accounts: &[&Account]) -> Result<Vec<usize>> {
        check_entries(tx, entries)?;
        for (at, account) in accounts.iter().enumerate() {
            if accounts[..at].iter().any(|other| other.state.controller == account.state.controller) {
                return Err("two accounts in one transaction name one controller".into());
            }
        }
        let mut indexes = Vec::with_capacity(accounts.len());
        for account in accounts {
            let mut spent = tx.inputs.iter().enumerate().filter(|(_, input)| input.previous_outpoint == account.coin.outpoint);
            let index = match (spent.next(), spent.next()) {
                (Some((index, _)), None) => index,
                (None, _) => return Err("the account is not an input of this transaction".into()),
                (Some(_), Some(_)) => return Err("the account is spent twice".into()),
            };
            let named = Hash::from_bytes(account.state.controller);
            if entries.get(index + 1).and_then(|entry| entry.covenant_id) != Some(named) {
                return Err(format!("the input right after the account at input {index} is not the controller it names").into());
            }
            Coin::continued_at(&tx.outputs, index, account.id, "account")?;
            indexes.push(index);
        }
        Ok(indexes)
    }

    /// Whether `tx`, which spends `entries` in input order, closes the
    /// account spent at input `index`, as its script asks: the input right
    /// after it carries the covenant ID it names, and no output carries the
    /// account ID. Checking here gives a reason instead of a failed
    /// execution.
    pub fn check_closed(&self, tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Result<()> {
        check_entries(tx, entries)?;
        self.check_input(tx, index)?;
        let named = Hash::from_bytes(self.state.controller);
        if entries.get(index + 1).and_then(|entry| entry.covenant_id) != Some(named) {
            return Err(format!("the input right after the account at input {index} is not the controller it names").into());
        }
        if tx.outputs.iter().any(|output| output.covenant.is_some_and(|binding| binding.covenant_id == self.id)) {
            return Err("a closed account does not come back, and an output carries its ID".into());
        }
        Ok(())
    }

    /// The state the account holds after a transaction that points it at
    /// `next_controller`, or leaves it as it is.
    ///
    /// The script would accept the account's own ID. An account that names
    /// itself can never be spent again, so this refuses it, and zero.
    pub fn next(&self, next_controller: Option<Hash>) -> Result<AccountState> {
        let Some(next) = next_controller else {
            return Ok(self.state);
        };
        if next == self.id {
            return Err("an account does not name itself".into());
        }
        let state = AccountState::naming(next);
        state.check()?;
        Ok(state)
    }

    /// Start a transaction of this account: the account as input 0 and its
    /// successor, holding `next`, as output 0. The caller appends the
    /// controller the account names as input 1, and whatever else the
    /// transaction holds.
    pub fn begin<'a>(&self, kit: &Kit<'_>, next: &AccountState) -> Result<TxContext<'a>> {
        self.append(kit, TxContext::new(), next, ACCOUNT_INPUT)
    }

    /// Append the account to `context` as input `index`, and its successor,
    /// holding `next` and bound to that input, as the next output, wherever
    /// that stands. Refused unless `context` holds `index` inputs already.
    /// The caller appends the controller the account names right after it,
    /// as input `index + 1`; [`Account::check_paired`] checks the finished
    /// transaction.
    pub fn enter<'a>(&self, kit: &Kit<'_>, context: TxContext<'a>, next: &AccountState, index: usize) -> Result<TxContext<'a>> {
        if context.inputs.len() != index {
            return Err(
                format!("the account enters at input {index}, and the transaction holds {} inputs", context.inputs.len()).into()
            );
        }
        self.append(kit, context, next, index)
    }

    /// Append the account to `context` as input `index`, closing: it names
    /// zero next and has no successor. Refused unless `context` holds
    /// `index` inputs already. The caller appends the controller the account
    /// names right after it, as input `index + 1`.
    pub fn enter_closing<'a>(&self, kit: &Kit<'_>, context: TxContext<'a>, index: usize) -> Result<TxContext<'a>> {
        if context.inputs.len() != index {
            return Err(
                format!("the account enters at input {index}, and the transaction holds {} inputs", context.inputs.len()).into()
            );
        }
        Ok(context.input(self.coin.outpoint, self.coin.utxo.clone(), Self::unlock_closing(kit, &self.state)?, 0))
    }

    fn append<'a>(&self, kit: &Kit<'_>, context: TxContext<'a>, next: &AccountState, index: usize) -> Result<TxContext<'a>> {
        let unlock = Self::unlock(kit, &self.state, next.controller)?;
        Ok(context.input(self.coin.outpoint, self.coin.utxo.clone(), unlock, 0).output(
            Self::script(kit, next)?,
            Some(CovenantBinding::new(index as u16, self.id)),
            self.coin.utxo.amount,
        ))
    }

    /// The account's successor for an account spent at input `index`, bound
    /// to that input, as a controller that signs outputs commits to it. It
    /// may stand at any output.
    pub fn created(&self, kit: &Kit<'_>, next: &AccountState, index: usize) -> Result<Output> {
        Ok(Output {
            value: self.coin.utxo.amount,
            script: Self::script(kit, next)?,
            covenant: Some(CovenantBinding::new(index as u16, self.id)),
        })
    }

    /// The account after a transaction that spent it at input `index` and
    /// leaves it holding `next`: its successor is the output bound to that
    /// input, wherever it stands.
    pub fn successor(&self, next: &AccountState, tx: &Transaction, index: usize) -> Result<Account> {
        Ok(Account { id: self.id, coin: Coin::continued(tx, index, self.id, "account")?, state: *next })
    }

    /// Start a spend of this account that `signer` signs and leaves
    /// holding `next`: the builder [`Spend`]. With nothing more it pays
    /// nothing and changes nothing but the signer.
    pub fn spend<S: SigScheme>(&self, signer: S, next: S::State) -> Spend<S> {
        Spend::new(self.clone(), signer, next)
    }
}
