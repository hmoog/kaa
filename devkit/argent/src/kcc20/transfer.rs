//! The tokens one spend moves.

use argent_runtime::{EntryCall, TxContext, args};
use kaa_devkit_wallet::{Coin, Result};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, TransactionOutput},
};
use serde::{Deserialize, Serialize};

use crate::{
    Kit,
    kcc20::{Hold, Layout, TokenCoin, TokenOutput, TokenState},
};

/// One KCC-20 transfer inside a transaction of the account: token outputs the account holds, all of
/// one token, and the token outputs that replace them.
///
/// The first input leads the transfer and the others run the token's delegator entry, as KCC-1
/// assigns the roles: the token's rules run once, in the leader.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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

    /// The token's covenant ID: that of the first input.
    fn token_id(&self) -> Result<Hash> {
        self.inputs.first().ok_or("a transfer spends at least one token output")?.token_id()
    }

    /// Check what a signer must know is true before it signs: every input is a token output this
    /// account holds, and the token's own rules will accept the outputs. The token script enforces
    /// the same rules. This gives a reason instead of a failed execution.
    fn check_one(&self, kit: &Kit<'_>, account: Hash, has_coin: bool) -> Result<()> {
        let token_id = self.token_id()?;
        let token = kit.token_of(&self.inputs[0])?;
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
        let extension = self.inputs[0].state.extension_commitment;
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
            match input.state.hold(kit, account)? {
                None => {
                    return Err(format!(
                        "token input {} is not held by this account",
                        input.coin.outpoint
                    )
                    .into());
                }
                Some(Hold::Address) if !has_coin => {
                    return Err("tokens held at the account's address need one of its KAS coins among the inputs".into());
                }
                Some(_) => {}
            }
            if input.state.extension_commitment != extension {
                return Err(
                    "every token output in a transfer shares one extension commitment".into()
                );
            }
            spent = spent
                .checked_add(input.state.amount)
                .filter(|sum| *sum <= i64::MAX as u64)
                .ok_or("token amounts overflow")?;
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
                return Err(
                    "every token output in a transfer shares one extension commitment".into()
                );
            }
            if output.value == 0 {
                return Err("a token output carries sompi".into());
            }
            created = created
                .checked_add(state.amount)
                .filter(|sum| *sum <= i64::MAX as u64)
                .ok_or("token amounts overflow")?;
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
                && output.state.hold(kit, account)?.is_some()
            {
                return Err("a token output the account keeps is open to borrowed receive".into());
            }
        }
        Ok(())
    }

    /// The token outputs as the transaction creates them. The leader admits every one of them to
    /// the token's lineage.
    fn created_at(&self, kit: &Kit<'_>, leader: usize) -> Result<Vec<TransactionOutput>> {
        let token = kit.token_of(&self.inputs[0])?;
        let binding = CovenantBinding::new(u16::try_from(leader)?, self.token_id()?);
        self.outputs
            .iter()
            .map(|output| {
                Ok(TransactionOutput {
                    value: output.value,
                    script_public_key: token.script(kit, &output.state)?,
                    covenant: Some(binding),
                })
            })
            .collect()
    }

    /// Lay the transfer's inputs into `context`: the first runs the token's transfer entry, the
    /// others its delegator entry. `coin` is the input of a KAS coin at the account's address,
    /// which tokens held there need.
    fn append_own_inputs<'a>(
        &self,
        mut context: TxContext<'a>,
        kit: &Kit<'_>,
        account: Hash,
        coin: Option<usize>,
    ) -> Result<TxContext<'a>> {
        let token = kit.token_of(&self.inputs[0])?;
        let next = self
            .outputs
            .iter()
            .map(|output| output.state.artifact())
            .collect::<Result<Vec<_>>>()?;
        for (position, input) in self.inputs.iter().enumerate() {
            // What authenticates the owner: nothing for a covenant ID, and the index of the input
            // that carries the script for a script hash.
            let mut owner = Vec::new();
            if input.state.hold(kit, account)? == Some(Hold::Address) {
                let coin = coin.ok_or("tokens held at the account's address need one of its KAS coins among the inputs")?;
                owner.push(u8::try_from(coin)?);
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
        Ok(context)
    }

    /// Lay the transfer's outputs into `context`, in the token's lineage, admitted by input
    /// `leader`.
    fn append_own_outputs<'a>(
        &self,
        mut context: TxContext<'a>,
        kit: &Kit<'_>,
        leader: usize,
    ) -> Result<TxContext<'a>> {
        let token = kit.token_of(&self.inputs[0])?;
        let binding = CovenantBinding::new(u16::try_from(leader)?, self.token_id()?);
        for output in &self.outputs {
            context = context.actor_output(
                token.actor.as_str(),
                output.state.artifact()?,
                binding,
                output.value,
            );
        }
        Ok(context)
    }
}

/// The transfers of one transaction, all of the account's tokens it moves. These take every
/// transfer of a transaction at once: the checks look across transfers, and the layout puts one
/// after another.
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
    ///
    /// A sigscheme whose keys sign once asks for this. Anyone may replace a token output that is
    /// open to borrowed receive, by topping it up. A signature over the old output then fits no
    /// transaction, and its key is spent for nothing.
    pub fn check_closed_to_borrowing(
        kit: &Kit<'_>,
        account: Hash,
        transfers: &[Transfer],
    ) -> Result<()> {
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
    fn leaders(
        transfers: &[Transfer],
        first_input: usize,
    ) -> impl Iterator<Item = (usize, &Transfer)> {
        transfers.iter().scan(first_input, |next, transfer| {
            let leader = *next;
            *next += transfer.inputs.len();
            Some((leader, transfer))
        })
    }

    /// The token outputs as the transaction creates them, in output order. A controller that signs
    /// outputs signs these.
    pub fn created(
        kit: &Kit<'_>,
        transfers: &[Transfer],
        layout: Layout,
    ) -> Result<Vec<TransactionOutput>> {
        let mut outputs = Vec::new();
        for (leader, transfer) in Self::leaders(transfers, layout.first_input) {
            outputs.extend(transfer.created_at(kit, leader)?);
        }
        Ok(outputs)
    }

    /// Append every token input to a transaction under construction, each with sequence zero. The
    /// first of them is input `layout.first_input`.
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
