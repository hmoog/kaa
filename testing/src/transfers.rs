//! The token inputs and the token outputs of the transfers of one transaction.

use kaa_devkit_argent::{
    Kit,
    kcc20::{TokenOutput, Transfer},
};
use kaa_devkit_wallet::{Coin, Result};
use kaspa_consensus_core::tx::TransactionOutput;

use crate::{KAS, TOKEN_FEE, TokenOutputTestExt};

/// The token outputs of `transfers` in a transaction whose token inputs start at input `first`: the
/// first input of each transfer admits that transfer's outputs.
pub fn tokens_created(
    kit: &Kit<'_>,
    transfers: &[Transfer],
    first: usize,
) -> Result<Vec<TransactionOutput>> {
    let mut leader = first;
    let mut created = Vec::new();
    for transfer in transfers {
        created.extend(transfer.created(kit, leader)?);
        leader += transfer.inputs.len();
    }
    Ok(created)
}

/// The token coins `transfers` spend, in input order.
pub fn token_coins(transfers: &[Transfer]) -> impl Iterator<Item = &Coin> {
    transfers.iter().flat_map(|transfer| &transfer.inputs).map(|input| &input.coin)
}

/// What is left of one coin of 10 KAS after [`TOKEN_FEE`] when `tokens` moves beside it: the coin
/// pays for every token output the transfer creates beyond those it spends, and takes back what the
/// transfer frees.
pub fn left_over(tokens: &Transfer) -> u64 {
    let extra = (tokens.outputs.len() as u64).saturating_sub(tokens.inputs.len() as u64)
        * TokenOutput::SOMPI;
    let surplus = (tokens.inputs.len() as u64).saturating_sub(tokens.outputs.len() as u64)
        * TokenOutput::SOMPI;
    10 * KAS - TOKEN_FEE - extra + surplus
}
