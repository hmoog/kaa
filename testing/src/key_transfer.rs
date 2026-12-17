//! An ordinary KCC-20 transfer by a key holder.

use argent_runtime::{EntryCall, InputSigScript, TxContext, args};
use kaa_devkit_argent::{
    Kit,
    kcc20::{Token, TokenCoin, TokenOutput, Transfer},
};
use kaa_devkit_wallet::{Coin, TransactionExt};
use kaspa_consensus_core::tx::{CovenantBinding, Transaction, TransactionOutput, UtxoEntry};

use crate::{CoinTestExt, FEE, InputSigScriptTestExt, MutableTransactionTestExt, TokenTestExt};

/// An ordinary KCC-20 transfer of the reference token by a key holder, and its spent entries:
/// `from` is spent with a signature by `secret` and `to` is created. The ordinary coin `tag` pays.
pub fn key_transfer(
    kit: &Kit<'_>,
    from: &TokenCoin,
    secret: &[u8; 32],
    to: &[TokenOutput],
    tag: u8,
) -> (Transaction, Vec<UtxoEntry>) {
    key_transfer_with(kit, from, secret, to, tag, &[])
}

/// As [`key_transfer`], with the ordinary outputs `also` after the token outputs, paid by the same
/// coin.
pub fn key_transfer_with(
    kit: &Kit<'_>,
    from: &TokenCoin,
    secret: &[u8; 32],
    to: &[TokenOutput],
    tag: u8,
    also: &[TransactionOutput],
) -> (Transaction, Vec<UtxoEntry>) {
    let created: u64 =
        to.iter().map(|output| output.value).chain(also.iter().map(|output| output.value)).sum();
    let funding = Coin::ordinary(tag, created + FEE);
    let next: Vec<_> = to.iter().map(|output| output.state.artifact().unwrap()).collect();
    let call = EntryCall::new("transfer").args_with(|tx, index| {
        let mut witness = vec![Transfer::PATH_NORMAL];
        witness.extend(tx.signature_by(index, secret));
        args![next.clone(), witness]
    });
    let binding = CovenantBinding::new(0, from.token_id().unwrap());
    let mut context = TxContext::new()
        .actor_input(
            Token::reference().actor(),
            from.state.artifact().unwrap(),
            call,
            from.coin.outpoint,
            from.coin.utxo.clone(),
            0,
        )
        .input(funding.outpoint, funding.utxo.clone(), InputSigScript::ordinary(), 0);
    for output in to {
        context = context.actor_output(
            Token::reference().actor(),
            output.state.artifact().unwrap(),
            binding,
            output.value,
        );
    }
    for output in also {
        context = context.output(output.script_public_key.clone(), None, output.value);
    }
    let mut tx = kit.build(&context).unwrap();
    let entries = vec![from.coin.utxo.clone(), funding.utxo];
    tx.commit_storage_mass(&entries).unwrap();
    (tx, entries)
}
