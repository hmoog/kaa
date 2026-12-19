//! The tokens one spend moves.

use std::sync::Arc;

use argent_runtime::{EntryCall, TxContext, args};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, TransactionOutput},
};

use crate::{
    Result,
    kcc20::{Error, Token, TokenCoin, TokenOutput, TokenState},
};

/// One KCC-20 transfer inside a transaction of the account: token outputs the account holds, all of
/// one token, and the token outputs that replace them.
///
/// The first input leads the transfer and the others run the token's delegator entry, as KCC-1
/// assigns the roles: the token's rules run once, in the leader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    /// The program of the token the transfer moves, shared with whoever else holds it.
    pub token: Arc<Token>,
    /// The token outputs of the account that the transfer spends, all of one token. The first
    /// leads.
    pub inputs: Vec<TokenCoin>,
    /// The token outputs that replace them.
    pub outputs: Vec<TokenOutput>,
}

impl Transfer {
    /// The token outputs as a transaction creates them whose leader, the transfer's first input,
    /// stands at input `leader`: each bound to that input, in the transfer's order. Nothing is
    /// checked: [`Transfer::check_all`] says what the token's rules refuse.
    pub fn created(&self, leader: usize) -> Result<Vec<TransactionOutput>> {
        let binding = Some(CovenantBinding::new(u16::try_from(leader)?, self.token_id()?));
        let mut created = Vec::with_capacity(self.outputs.len());
        for output in &self.outputs {
            let script = self.token.script_public_key(&output.state)?;
            created.push(TransactionOutput::with_covenant(output.value, script, binding));
        }
        Ok(created)
    }

    /// Append the transfer to `context`: its inputs as the next inputs, the first running the
    /// token's transfer entry and the others its delegator entry, each with sequence zero, and its
    /// outputs as the next outputs, admitted by the first. `account` holds the tokens, and `coin`
    /// is the input of a KAS coin at the account's address, which tokens held there need. Nothing
    /// is checked: [`Transfer::check_all`] says what the token's rules refuse.
    pub fn append<'a>(
        &self,
        mut context: TxContext<'a>,
        account: Hash,
        coin: Option<usize>,
    ) -> Result<TxContext<'a>> {
        let token = &self.token;
        let leader = context.inputs.len();
        let mut next = Vec::with_capacity(self.outputs.len());
        for output in &self.outputs {
            next.push(output.state.values()?);
        }
        for (position, input) in self.inputs.iter().enumerate() {
            // What authenticates the owner: nothing for a covenant ID, and the index of the input
            // that carries the script for a script hash.
            let mut owner = Vec::new();
            if input.state.owner_scheme == TokenState::OWNER_P2SH && input.state.is_held(account)? {
                owner.push(u8::try_from(coin.ok_or(Error::NeedsCoin)?)?);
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
                input.state.values()?,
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

    /// Whether the transfer keeps a token output for `account`: one that `account` holds by its ID
    /// or at its address.
    pub fn keeps_for(&self, account: Hash) -> Result<bool> {
        for output in &self.outputs {
            if output.state.is_held(account)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `sum` and `amount` together, refused beyond what a script number holds.
    fn tally(sum: u64, amount: u64) -> Result<u64> {
        let sum = sum.checked_add(amount).filter(|sum| *sum <= i64::MAX as u64);
        Ok(sum.ok_or(Error::Amount)?)
    }

    /// The input that leads the transfer: the first.
    fn leader(&self) -> Result<&TokenCoin> {
        Ok(self.inputs.first().ok_or(Error::NoInput)?)
    }

    /// The token's covenant ID: that of the leader.
    fn token_id(&self) -> Result<Hash> {
        self.leader()?.token_id()
    }

    /// Whether every input is a token output `account` holds and the token's own rules accept the
    /// outputs. `has_coin` says whether a coin at the account's address is among the inputs.
    fn check_one(&self, account: Hash, has_coin: bool) -> Result<()> {
        let token_id = self.token_id()?;
        let token = &self.token;
        if self.inputs.len() > token.max_inputs
            || self.outputs.is_empty()
            || self.outputs.len() > token.max_outputs
        {
            return Err(Error::Bounds {
                max_inputs: token.max_inputs,
                max_outputs: token.max_outputs,
            }
            .into());
        }
        let extension = self.leader()?.state.extension_commitment;
        let mut spent = 0u64;
        for input in &self.inputs {
            if input.token_id()? != token_id
                || input.coin.utxo.script_public_key != token.script_public_key(&input.state)?
            {
                return Err(Error::ForeignInput(input.coin.outpoint).into());
            }
            if !input.state.is_held(account)? {
                return Err(Error::NotHeld(input.coin.outpoint).into());
            }
            if input.state.owner_scheme == TokenState::OWNER_P2SH && !has_coin {
                return Err(Error::NeedsCoin.into());
            }
            if input.state.extension_commitment != extension {
                return Err(Error::Extensions.into());
            }
            spent = Self::tally(spent, input.state.amount)?;
        }
        let mut created = 0u64;
        for output in &self.outputs {
            let state = &output.state;
            if !token.owner_schemes.contains(&state.owner_scheme) {
                return Err(Error::OwnerScheme(state.owner_scheme).into());
            }
            if state.borrow_scheme > TokenState::BORROW_HASH_CHAIN {
                return Err(Error::BorrowScheme(state.borrow_scheme).into());
            }
            if state.extension_commitment != extension {
                return Err(Error::Extensions.into());
            }
            if output.value == 0 {
                return Err(Error::NoSompi.into());
            }
            created = Self::tally(created, state.amount)?;
        }
        if spent != created {
            return Err(Error::Unbalanced { spent, created }.into());
        }
        Ok(())
    }

    /// Whether the transfer keeps the account's tokens closed to borrowed receive: none of its
    /// inputs is open to it, and no output the account keeps is.
    fn check_closed(&self, account: Hash) -> Result<()> {
        for input in &self.inputs {
            if input.state.borrow_scheme != TokenState::BORROW_DISABLED {
                return Err(Error::OpenInput(input.coin.outpoint).into());
            }
        }
        for output in &self.outputs {
            if output.state.borrow_scheme != TokenState::BORROW_DISABLED
                && output.state.is_held(account)?
            {
                return Err(Error::OpenOutput.into());
            }
        }
        Ok(())
    }

    /// First byte of a leader's witness: an owner-authorized transfer.
    pub const PATH_NORMAL: u8 = 0x00;
    /// First byte of a leader's witness: a borrowed receive.
    pub const PATH_BORROW: u8 = 0x01;
}

/// The checks across all the transfers of one transaction.
impl Transfer {
    /// Check every transfer of a transaction. Each token appears in at most one transfer: a token's
    /// rules run once per transaction. `has_coin` says whether a coin at the account's address is
    /// among the inputs.
    pub fn check_all(account: Hash, transfers: &[Transfer], has_coin: bool) -> Result<()> {
        for (index, transfer) in transfers.iter().enumerate() {
            transfer.check_one(account, has_coin)?;
            let token_id = transfer.token_id()?;
            for earlier in &transfers[..index] {
                if earlier.token_id()? == token_id {
                    return Err(Error::TwoTransfers(token_id).into());
                }
            }
        }
        Ok(())
    }

    /// Whether the transfers keep the account's tokens closed to borrowed receive.
    pub fn check_closed_to_borrowing(account: Hash, transfers: &[Transfer]) -> Result<()> {
        transfers.iter().try_for_each(|transfer| transfer.check_closed(account))
    }
}
