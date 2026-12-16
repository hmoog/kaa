//! The tokens one spend moves.

use argent_runtime::{EntryCall, TxContext, args};
use kaa_devkit_wallet::Result;
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, TransactionOutput},
};

use crate::{
    Kit,
    kcc20::{TokenCoin, TokenOutput, TokenState},
};

/// One KCC-20 transfer inside a transaction of the account: token outputs the account holds, all of
/// one token, and the token outputs that replace them.
///
/// The first input leads the transfer and the others run the token's delegator entry, as KCC-1
/// assigns the roles: the token's rules run once, in the leader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    /// The token outputs of the account that the transfer spends, all of one token. The first
    /// leads.
    pub inputs: Vec<TokenCoin>,
    /// The token outputs that replace them.
    pub outputs: Vec<TokenOutput>,
}

impl Transfer {
    /// First byte of a leader's witness: an owner-authorized transfer.
    pub const PATH_NORMAL: u8 = 0x00;
    /// First byte of a leader's witness: a borrowed receive.
    pub const PATH_BORROW: u8 = 0x01;

    /// The refusal of tokens held at the account's address without one of its coins.
    const NEEDS_COIN: &'static str =
        "tokens held at the account's address need one of its KAS coins among the inputs";
    /// The refusal of two extension commitments in one transfer.
    const ONE_EXTENSION: &'static str =
        "every token output in a transfer shares one extension commitment";

    /// `sum` and `amount` together, refused beyond what a script number holds.
    fn tally(sum: u64, amount: u64) -> Result<u64> {
        let sum = sum.checked_add(amount).filter(|sum| *sum <= i64::MAX as u64);
        Ok(sum.ok_or("token amounts overflow")?)
    }

    /// The input that leads the transfer: the first.
    fn leader(&self) -> Result<&TokenCoin> {
        Ok(self.inputs.first().ok_or("a transfer spends at least one token output")?)
    }

    /// The token's covenant ID: that of the leader.
    fn token_id(&self) -> Result<Hash> {
        self.leader()?.token_id()
    }

    /// Whether every input is a token output `account` holds and the token's own rules accept the
    /// outputs. `has_coin` says whether a coin at the account's address is among the inputs.
    fn check_one(&self, kit: &Kit<'_>, account: Hash, has_coin: bool) -> Result<()> {
        let token_id = self.token_id()?;
        let token = kit.token_of(self.leader()?)?;
        if self.inputs.len() > token.max_inputs
            || self.outputs.is_empty()
            || self.outputs.len() > token.max_outputs
        {
            return Err(format!(
                "this token moves at most {} inputs to between 1 and {} outputs in one transfer",
                token.max_inputs, token.max_outputs
            )
            .into());
        }
        let extension = self.leader()?.state.extension_commitment;
        let mut spent = 0u64;
        for input in &self.inputs {
            if input.token_id()? != token_id
                || input.coin.utxo.script_public_key != token.script(kit, &input.state)?
            {
                return Err(format!(
                    "input {} is not an output of this token holding the stated state",
                    input.coin.outpoint
                )
                .into());
            }
            if !input.state.is_held(kit, account)? {
                return Err(format!(
                    "token input {} is not held by this account",
                    input.coin.outpoint
                )
                .into());
            }
            if input.state.owner_scheme == TokenState::OWNER_P2SH && !has_coin {
                return Err(Self::NEEDS_COIN.into());
            }
            if input.state.extension_commitment != extension {
                return Err(Self::ONE_EXTENSION.into());
            }
            spent = Self::tally(spent, input.state.amount)?;
        }
        let mut created = 0u64;
        for output in &self.outputs {
            let state = &output.state;
            if !token.owner_schemes.contains(&state.owner_scheme) {
                return Err("this token does not support an output's owner scheme".into());
            }
            if state.borrow_scheme > TokenState::BORROW_HASH_CHAIN {
                return Err("an output's borrow scheme is undefined".into());
            }
            if state.extension_commitment != extension {
                return Err(Self::ONE_EXTENSION.into());
            }
            if output.value == 0 {
                return Err("a token output carries sompi".into());
            }
            created = Self::tally(created, state.amount)?;
        }
        if spent != created {
            return Err(format!("the transfer spends {spent} tokens and creates {created}").into());
        }
        Ok(())
    }

    /// Whether the transfer keeps the account's tokens closed to borrowed receive: none of its
    /// inputs is open to it, and no output the account keeps is.
    fn check_closed(&self, kit: &Kit<'_>, account: Hash) -> Result<()> {
        for input in &self.inputs {
            if input.state.borrow_scheme != TokenState::BORROW_DISABLED {
                return Err(format!(
                    "token input {} is open to borrowed receive",
                    input.coin.outpoint
                )
                .into());
            }
        }
        for output in &self.outputs {
            if output.state.borrow_scheme != TokenState::BORROW_DISABLED
                && output.state.is_held(kit, account)?
            {
                return Err("a token output the account keeps is open to borrowed receive".into());
            }
        }
        Ok(())
    }

    /// The token outputs as a transaction creates them whose leader, the transfer's first input,
    /// stands at input `leader`: each bound to that input, in the transfer's order.
    pub fn created(&self, kit: &Kit<'_>, leader: usize) -> Result<Vec<TransactionOutput>> {
        let token = kit.token_of(self.leader()?)?;
        let binding = Some(CovenantBinding::new(u16::try_from(leader)?, self.token_id()?));
        let mut created = Vec::with_capacity(self.outputs.len());
        for output in &self.outputs {
            let script = token.script(kit, &output.state)?;
            created.push(TransactionOutput::with_covenant(output.value, script, binding));
        }
        Ok(created)
    }

    /// Append the transfer to `context`: its inputs as the next inputs, the first running the
    /// token's transfer entry and the others its delegator entry, each with sequence zero, and its
    /// outputs as the next outputs, admitted by the first. `account` holds the tokens, and `coin`
    /// is the input of a KAS coin at the account's address, which tokens held there need.
    pub fn append<'a>(
        &self,
        mut context: TxContext<'a>,
        kit: &Kit<'_>,
        account: Hash,
        coin: Option<usize>,
    ) -> Result<TxContext<'a>> {
        let token = kit.token_of(self.leader()?)?;
        let leader = context.inputs.len();
        let mut next = Vec::with_capacity(self.outputs.len());
        for output in &self.outputs {
            next.push(output.state.artifact()?);
        }
        for (position, input) in self.inputs.iter().enumerate() {
            // What authenticates the owner: nothing for a covenant ID, and the index of the input
            // that carries the script for a script hash.
            let mut owner = Vec::new();
            if input.state.owner_scheme == TokenState::OWNER_P2SH
                && input.state.is_held(kit, account)?
            {
                owner.push(u8::try_from(coin.ok_or(Self::NEEDS_COIN)?)?);
            }
            let call = if position == 0 {
                let mut witness = vec![Self::PATH_NORMAL];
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
        let binding = CovenantBinding::new(u16::try_from(leader)?, self.token_id()?);
        for (output, state) in self.outputs.iter().zip(next) {
            context = context.actor_output(token.actor.as_str(), state, binding, output.value);
        }
        Ok(context)
    }
}

/// The transfers of one transaction, all of the account's tokens it moves. These take every
/// transfer of a transaction at once: the checks look across transfers.
impl Transfer {
    /// Check every transfer of a transaction. Each token appears in at most one transfer: a token's
    /// rules run once per transaction. `has_coin` says whether a coin at the account's address is
    /// among the inputs.
    pub fn check_all(
        kit: &Kit<'_>,
        account: Hash,
        transfers: &[Transfer],
        has_coin: bool,
    ) -> Result<()> {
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

    /// Whether the transfers keep the account's tokens closed to borrowed receive.
    pub fn check_closed_to_borrowing(
        kit: &Kit<'_>,
        account: Hash,
        transfers: &[Transfer],
    ) -> Result<()> {
        transfers.iter().try_for_each(|transfer| transfer.check_closed(kit, account))
    }
}
