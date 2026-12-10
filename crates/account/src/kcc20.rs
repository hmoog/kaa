//! KCC-20 tokens held by an account.
//!
//! A KCC-20 token output names its owner by a KCC-2 authority scheme. Two of
//! the five schemes let an account own tokens without the token knowing
//! anything about accounts:
//!
//! - `covenant-id/v1`: the owner is the account ID, which is the account's
//!   covenant ID. The token asks for an input of that lineage, which is
//!   the account output. This is the default: the token names the account
//!   itself, and nothing stands between them.
//! - `p2sh/v1`: the owner is the script hash in the account's receive
//!   address. The token asks for an input locked to that script, which is
//!   a coin at the account's address, and such a coin asks for the account.
//!   This is the form a sender uses who has only the address.
//!
//! Either way the token verifies no signature. The account asks for its
//! controller, and what the controller then requires is its own business.
//! A controller that authenticates every output of a transaction, as
//! `docs/controllers.md` asks, thereby fixes where every token goes.
//! Deposits are ordinary KCC-20 transfers and never touch the account.
//!
//! The token program is not ours. [`Token::load`] reads the program artifact
//! a token publishes, and [`Token::rebuild`] recompiles its source and takes
//! the result only if it is the published program byte for byte. The
//! token's own script enforces its own rules: amounts, schemes, limits.
//! This module lays a transfer out inside a transaction of the account and
//! tells a signer early what the scripts would refuse.

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{Artifact, ArtifactValue, EntryCall, TxContext, args, artifact_app_alias, state};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey},
};
use serde::{Deserialize, Serialize};

use crate::{Coin, Kit, Output, Result, Word};

/// KCC-2 authority schemes, as KCC-20 numbers a token's owner.
pub const OWNER_P2PK_SCHNORR: u8 = 0x00;
pub const OWNER_P2PKH_SCHNORR: u8 = 0x01;
pub const OWNER_P2PKH_ECDSA: u8 = 0x02;
pub const OWNER_P2SH: u8 = 0x03;
pub const OWNER_COVENANT_ID: u8 = 0x04;

/// KCC-20 borrow schemes.
pub const BORROW_DISABLED: u8 = 0x00;
pub const BORROW_AMOUNT_THRESHOLD: u8 = 0x01;
pub const BORROW_SCHNORR_SIGNATURE: u8 = 0x02;
pub const BORROW_HASH_CHAIN: u8 = 0x03;

/// First byte of a leader's witness: an owner-authorized transfer.
pub const PATH_NORMAL: u8 = 0x00;
/// First byte of a leader's witness: a borrowed receive.
pub const PATH_BORROW: u8 = 0x01;

/// The KCC-20 state of one token output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenState {
    pub amount: u64,
    pub owner: Word,
    pub owner_scheme: u8,
    pub borrow_scheme: u8,
    pub borrow_guard: Word,
    pub extension_commitment: Word,
}

impl TokenState {
    /// `amount` tokens held by `account` through its account ID, with
    /// borrowed receive disabled. The default form: the token asks for
    /// the account itself. A sender needs the account ID for it.
    pub fn held_by(account: Hash, amount: u64, extension_commitment: Word) -> Self {
        Self {
            amount,
            owner: account.as_bytes(),
            owner_scheme: OWNER_COVENANT_ID,
            borrow_scheme: BORROW_DISABLED,
            borrow_guard: [0; 32],
            extension_commitment,
        }
    }

    /// `amount` tokens held at the account's receive address, with borrowed
    /// receive disabled. The form a sender pays who has only the address.
    /// Moving such tokens needs a coin at the account's address among the
    /// inputs.
    pub fn held_at(kit: &Kit<'_>, account: Hash, amount: u64, extension_commitment: Word) -> Result<Self> {
        Ok(Self {
            owner: kit.address_commitment(account)?,
            owner_scheme: OWNER_P2SH,
            ..Self::held_by(account, amount, extension_commitment)
        })
    }

    /// The state as the Argent runtime takes it.
    pub fn artifact(&self) -> Result<BTreeMap<String, ArtifactValue>> {
        let amount = i64::try_from(self.amount).map_err(|_| "a token amount exceeds the script integer range")?;
        Ok(state! {
            amount: amount,
            owner: self.owner,
            owner_scheme: self.owner_scheme,
            borrow_scheme: self.borrow_scheme,
            borrow_guard: self.borrow_guard,
            extension_commitment: self.extension_commitment
        })
    }
}

/// How an account holds a token output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    /// By covenant ID. The account output is the authority.
    Account,
    /// At the receive address. A coin at that address is the authority.
    Address,
}

fn hold(kit: &Kit<'_>, account: Hash, state: &TokenState) -> Result<Option<Hold>> {
    Ok(match state.owner_scheme {
        OWNER_COVENANT_ID if state.owner == account.as_bytes() => Some(Hold::Account),
        OWNER_P2SH if state.owner == kit.address_commitment(account)? => Some(Hold::Address),
        _ => None,
    })
}

/// A token program: the artifact a KCC-20 token publishes and the
/// configuration that goes with it.
///
/// A covenant ID does not say which program runs under it. A wallet takes
/// the program for a token from a source it trusts, and every check here
/// compares a token output's script with the one this program produces.
pub struct Token {
    pub artifact: Artifact,
    /// The name the runtime resolves the token actor by.
    actor: String,
    transfer: String,
    delegator: String,
    /// The KCC-2 owner schemes this token accepts.
    pub owner_schemes: Vec<u8>,
    /// Token inputs one transfer may have.
    pub max_inputs: usize,
    /// Token outputs one transfer may have.
    pub max_outputs: usize,
}

#[derive(Deserialize)]
struct Configuration {
    program: Program,
    entrypoints: Entrypoints,
    owner_schemes: Vec<u8>,
    max_token_inputs: usize,
    max_token_outputs: usize,
}

#[derive(Deserialize)]
struct Program {
    artifact: String,
}

#[derive(Deserialize)]
struct Entrypoints {
    transfer: String,
    delegator: String,
}

impl Token {
    /// Read a token's KCC-20 configuration file and the program artifact it
    /// points to. Nothing is compiled: the scripts are the published bytes.
    pub fn load(configuration: &Path) -> Result<Self> {
        let config: Configuration = serde_json::from_slice(&std::fs::read(configuration)?)?;
        let directory = configuration.parent().ok_or("the configuration file has no directory")?;
        let artifact: Artifact = serde_json::from_slice(&std::fs::read(directory.join(&config.program.artifact))?)?;
        let (transfer, delegator) = (config.entrypoints.transfer, config.entrypoints.delegator);
        let mut contracts = artifact
            .sil_abi
            .contracts
            .iter()
            .filter(|(_, contract)| contract.entry(&transfer).is_some() && contract.entry(&delegator).is_some())
            .map(|(name, _)| name);
        let contract = contracts.next().ok_or("the artifact has no contract with the configured transfer entrypoints")?;
        if contracts.next().is_some() {
            return Err("more than one contract in the artifact has the configured transfer entrypoints".into());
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

    /// Read a token's KCC-20 configuration file, compile the token program
    /// from `source` into `out`, and use the compiled artifact if its
    /// scripts are the published ones byte for byte.
    ///
    /// An artifact carries interface receipts in the format of the Argent
    /// that built it, and the runtime recomputes them before it builds a
    /// transaction. A token published with another Argent revision can
    /// therefore fail that check although its scripts are exactly what this
    /// compiler produces. The receipts never reach the chain. The scripts
    /// do, so they are what is compared here.
    pub fn rebuild(configuration: &Path, source: &Path, out: &Path) -> Result<Self> {
        let published = Self::load(configuration)?;
        let built = argent::build_file(source, out)?;
        if built.app != published.artifact.app {
            return Err(format!("the source is app `{}`, the published artifact `{}`", built.app, published.artifact.app).into());
        }
        let (ours, theirs) = (&built.sil_abi.contracts, &published.artifact.sil_abi.contracts);
        if !ours.keys().eq(theirs.keys()) {
            return Err("the source and the published artifact do not have the same contracts".into());
        }
        for (name, contract) in ours {
            if contract.compiled != theirs[name].compiled {
                return Err(format!("contract `{name}` compiles to a script other than the published one").into());
            }
        }
        Ok(Self { artifact: built, ..published })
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

/// A token output and the state it holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenCoin {
    pub coin: Coin,
    pub state: TokenState,
}

impl TokenCoin {
    /// The token this output belongs to: the covenant ID of its lineage.
    pub fn token_id(&self) -> Result<Hash> {
        self.coin.utxo.covenant_id.filter(|id| *id != Hash::default()).ok_or_else(|| "a token output carries a covenant ID".into())
    }
}

/// A token output to create.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenOutput {
    pub state: TokenState,
    /// Sompi the output carries.
    pub value: u64,
}

/// One KCC-20 transfer inside a transaction of the account: token outputs
/// the account holds, all of one token, and the token outputs that replace
/// them.
///
/// The first input leads the transfer and the others run the token's
/// delegator entry, as KCC-1 assigns the roles: the token's rules run once,
/// in the leader.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transfer {
    pub inputs: Vec<TokenCoin>,
    pub outputs: Vec<TokenOutput>,
}

/// Where a transaction of the account has its token inputs, and one of its
/// coins at the address.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// Index of the first token input.
    pub first_input: usize,
    /// Index of a coin at the account's address, if the spend has any.
    pub coin: Option<usize>,
}

impl Kit<'_> {
    /// The registered token program that produced `coin`'s script.
    fn token_of(&self, coin: &TokenCoin) -> Result<&Token> {
        for token in self.tokens() {
            if token.script(self, &coin.state)? == coin.coin.utxo.script_public_key {
                return Ok(token);
            }
        }
        Err(format!("input {} is not an output of a token program this kit knows, holding the stated state", coin.coin.outpoint)
            .into())
    }
}

impl Transfer {
    fn token_id(&self) -> Result<Hash> {
        self.inputs.first().ok_or("a transfer spends at least one token output")?.token_id()
    }

    /// Check what a signer must know is true before it signs: every input
    /// is a token output this account holds, and the token's own rules will
    /// accept the outputs. The token script enforces the same rules. This
    /// gives a reason instead of a failed execution.
    fn check_one(&self, kit: &Kit<'_>, account: Hash, has_coin: bool) -> Result<()> {
        let token_id = self.token_id()?;
        let token = kit.token_of(&self.inputs[0])?;
        if self.inputs.len() > token.max_inputs || self.outputs.is_empty() || self.outputs.len() > token.max_outputs {
            return Err(format!(
                "this token moves at most {} inputs to between 1 and {} outputs in one transfer",
                token.max_inputs, token.max_outputs
            )
            .into());
        }
        let extension = self.inputs[0].state.extension_commitment;
        let mut spent = 0u64;
        for input in &self.inputs {
            if input.token_id()? != token_id || input.coin.utxo.script_public_key != token.script(kit, &input.state)? {
                return Err(format!("input {} is not an output of this token holding the stated state", input.coin.outpoint).into());
            }
            match hold(kit, account, &input.state)? {
                None => return Err(format!("token input {} is not held by this account", input.coin.outpoint).into()),
                Some(Hold::Address) if !has_coin => {
                    return Err("tokens held at the account's address need one of its KAS coins among the inputs".into());
                }
                Some(_) => {}
            }
            if input.state.extension_commitment != extension {
                return Err("every token output in a transfer shares one extension commitment".into());
            }
            spent = spent.checked_add(input.state.amount).filter(|sum| *sum <= i64::MAX as u64).ok_or("token amounts overflow")?;
        }
        let mut created = 0u64;
        for output in &self.outputs {
            let state = &output.state;
            if !token.owner_schemes.contains(&state.owner_scheme) {
                return Err("this token does not support an output's owner scheme".into());
            }
            if state.borrow_scheme > BORROW_HASH_CHAIN {
                return Err("an output's borrow scheme is undefined".into());
            }
            if state.extension_commitment != extension {
                return Err("every token output in a transfer shares one extension commitment".into());
            }
            if output.value == 0 {
                return Err("a token output carries sompi".into());
            }
            created = created.checked_add(state.amount).filter(|sum| *sum <= i64::MAX as u64).ok_or("token amounts overflow")?;
        }
        if spent != created {
            return Err(format!("the transfer spends {spent} tokens and creates {created}").into());
        }
        Ok(())
    }

    /// Whether the transfer keeps the account's tokens closed to borrowed
    /// receive: none of its inputs is open to it, and no output the account
    /// keeps is.
    fn check_closed(&self, kit: &Kit<'_>, account: Hash) -> Result<()> {
        for input in &self.inputs {
            if input.state.borrow_scheme != BORROW_DISABLED {
                return Err(format!("token input {} is open to borrowed receive", input.coin.outpoint).into());
            }
        }
        for output in &self.outputs {
            if output.state.borrow_scheme != BORROW_DISABLED && hold(kit, account, &output.state)?.is_some() {
                return Err("a token output the account keeps is open to borrowed receive".into());
            }
        }
        Ok(())
    }

    /// The token outputs as the transaction creates them. The leader
    /// admits every one of them to the token's lineage.
    fn created_at(&self, kit: &Kit<'_>, leader: usize) -> Result<Vec<Output>> {
        let token = kit.token_of(&self.inputs[0])?;
        let binding = CovenantBinding::new(u16::try_from(leader)?, self.token_id()?);
        self.outputs
            .iter()
            .map(|output| Ok(Output { value: output.value, script: token.script(kit, &output.state)?, covenant: Some(binding) }))
            .collect()
    }

    fn append_own_inputs<'a>(
        &self,
        mut context: TxContext<'a>,
        kit: &Kit<'_>,
        account: Hash,
        coin: Option<usize>,
    ) -> Result<TxContext<'a>> {
        let token = kit.token_of(&self.inputs[0])?;
        let next = self.outputs.iter().map(|output| output.state.artifact()).collect::<Result<Vec<_>>>()?;
        for (position, input) in self.inputs.iter().enumerate() {
            // What authenticates the owner: nothing for a covenant ID, and
            // the index of the input that carries the script for a script hash.
            let mut owner = Vec::new();
            if hold(kit, account, &input.state)? == Some(Hold::Address) {
                let coin = coin.ok_or("tokens held at the account's address need one of its KAS coins among the inputs")?;
                owner.push(u8::try_from(coin)?);
            }
            let call = if position == 0 {
                let mut witness = vec![PATH_NORMAL];
                witness.extend(owner);
                EntryCall::new(token.transfer.as_str()).args(args![next.clone(), witness])
            } else {
                EntryCall::new(token.delegator.as_str()).args(args![owner])
            };
            context = context.actor_input(
                token.actor.as_str(),
                input.state.artifact()?,
                call,
                input.coin.outpoint,
                input.coin.utxo.clone(),
                0,
            );
        }
        Ok(context)
    }

    fn append_own_outputs<'a>(&self, mut context: TxContext<'a>, kit: &Kit<'_>, leader: usize) -> Result<TxContext<'a>> {
        let token = kit.token_of(&self.inputs[0])?;
        let binding = CovenantBinding::new(u16::try_from(leader)?, self.token_id()?);
        for output in &self.outputs {
            context = context.actor_output(token.actor.as_str(), output.state.artifact()?, binding, output.value);
        }
        Ok(context)
    }
}

/// The transfers of one transaction, all of the account's tokens it moves.
/// These take every transfer of a transaction at once: the checks look
/// across transfers, and the layout puts one after another.
impl Transfer {
    /// Check every transfer of a transaction. Each token appears in at most
    /// one transfer: a token's rules run once per transaction. `has_coin`
    /// says whether a coin at the account's address is among the inputs.
    pub fn check_all(kit: &Kit<'_>, account: Hash, transfers: &[Transfer], has_coin: bool) -> Result<()> {
        for (index, transfer) in transfers.iter().enumerate() {
            transfer.check_one(kit, account, has_coin)?;
            let token_id = transfer.token_id()?;
            for earlier in &transfers[..index] {
                if earlier.token_id()? == token_id {
                    return Err("a transaction holds one transfer per token".into());
                }
            }
        }
        Ok(())
    }

    /// Whether the transfers keep the account's tokens closed to borrowed
    /// receive.
    ///
    /// A sigscheme whose keys sign once asks for this. Anyone may replace a
    /// token output that is open to borrowed receive, by topping it up. A
    /// signature over the old output then fits no transaction, and its key
    /// is spent for nothing.
    pub fn check_closed_to_borrowing(kit: &Kit<'_>, account: Hash, transfers: &[Transfer]) -> Result<()> {
        transfers.iter().try_for_each(|transfer| transfer.check_closed(kit, account))
    }

    /// Every token output the transfers spend, in input order.
    pub fn coins(transfers: &[Transfer]) -> impl Iterator<Item = &Coin> {
        transfers.iter().flat_map(|transfer| &transfer.inputs).map(|input| &input.coin)
    }

    /// How many inputs the transfers spend.
    pub fn input_count(transfers: &[Transfer]) -> usize {
        transfers.iter().map(|transfer| transfer.inputs.len()).sum()
    }

    /// How many outputs the transfers create.
    pub fn output_count(transfers: &[Transfer]) -> usize {
        transfers.iter().map(|transfer| transfer.outputs.len()).sum()
    }

    /// The index of each transfer's leader, given where the first token input sits.
    fn leaders(transfers: &[Transfer], first_input: usize) -> impl Iterator<Item = (usize, &Transfer)> {
        transfers.iter().scan(first_input, |next, transfer| {
            let leader = *next;
            *next += transfer.inputs.len();
            Some((leader, transfer))
        })
    }

    /// The token outputs as the transaction creates them, in output order. A
    /// controller that signs outputs signs these.
    pub fn created(kit: &Kit<'_>, transfers: &[Transfer], layout: Layout) -> Result<Vec<Output>> {
        let mut outputs = Vec::new();
        for (leader, transfer) in Self::leaders(transfers, layout.first_input) {
            outputs.extend(transfer.created_at(kit, leader)?);
        }
        Ok(outputs)
    }

    /// Append every token input to a transaction under construction, each with
    /// sequence zero. The first of them is input `layout.first_input`.
    pub fn append_inputs<'a>(
        mut context: TxContext<'a>,
        kit: &Kit<'_>,
        account: Hash,
        transfers: &[Transfer],
        layout: Layout,
    ) -> Result<TxContext<'a>> {
        for transfer in transfers {
            context = transfer.append_own_inputs(context, kit, account, layout.coin)?;
        }
        Ok(context)
    }

    /// Append every token output to a transaction under construction.
    pub fn append_outputs<'a>(
        mut context: TxContext<'a>,
        kit: &Kit<'_>,
        transfers: &[Transfer],
        layout: Layout,
    ) -> Result<TxContext<'a>> {
        for (leader, transfer) in Self::leaders(transfers, layout.first_input) {
            context = transfer.append_own_outputs(context, kit, leader)?;
        }
        Ok(context)
    }
}
