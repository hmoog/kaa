//! KCC-20 transfers of an account beside the open controller it names. The token program is the
//! reference implementation's: its source, read from its checkout under `upstream/` and used as it
//! is.

use argent_runtime::{BuilderError, TxContext};
use kaa_core_account::{Account, AccountOperation::Keep};
use kaa_devkit_argent::{
    Controller, Kit, TxContextExt,
    kcc20::{Token, Transfer},
};
use kaa_devkit_wallet::{Coin, Live, TransactionExt};
use kaspa_consensus_core::tx::{CovenantBinding, Transaction, TransactionOutput, UtxoEntry};
use kaspa_txscript_errors::TxScriptError;

use super::OpenController;
use crate::{TokenTestExt, caller_at, token_coins};

/// The kit of a wallet that also knows the token program. The controllers are still open
/// controllers.
pub fn token_kit() -> Kit<'static> {
    Kit::holding(&[OpenController::app().unwrap()], &[Token::reference()]).unwrap()
}

/// [`try_token_spend`] in the usual layout, for a transaction that must build.
pub fn token_spend(
    kit: &Kit<'_>,
    account: &Live<Account>,
    controller: &Live<OpenController>,
    coins: &[Coin],
    outputs: &[TransactionOutput],
    transfers: &[Transfer],
) -> (Transaction, Vec<UtxoEntry>) {
    try_token_spend(kit, account, controller, coins, outputs, transfers, pointed_coin(coins.len()))
        .unwrap()
}

/// As [`super::spend`], with `transfers` laid out behind it: the token inputs follow the coins and
/// the token outputs follow `outputs`. A token held at the address points at input `coin`.
///
/// Nothing is checked first, so that a test can lay out what [`Transfer::check_all`] refuses. The
/// Argent runtime runs every input in Rusty Kaspa's script engine, in order, before it hands out a
/// transaction. It returns the transaction and its spent entries, or the error that names the first
/// input whose script refused.
pub fn try_token_spend(
    kit: &Kit<'_>,
    account: &Live<Account>,
    controller: &Live<OpenController>,
    coins: &[Coin],
    outputs: &[TransactionOutput],
    transfers: &[Transfer],
    coin: Option<usize>,
) -> Result<(Transaction, Vec<UtxoEntry>), BuilderError> {
    let mut context = TxContext::new()
        .account(account, Keep)
        .unwrap()
        .actor_input(
            OpenController::ACTOR,
            controller.state.values(),
            OpenController::call(caller_at(0, false)),
            controller.coin.outpoint,
            controller.coin.utxo.clone(),
            0,
        )
        .actor_output(
            OpenController::ACTOR,
            controller.state.values(),
            CovenantBinding::new(1, controller.id),
            controller.coin.utxo.amount,
        );
    for coin in coins {
        context = context.coin(account.id, coin).unwrap();
    }
    for output in outputs {
        context = context.output(output.script_public_key.clone(), output.covenant, output.value);
    }
    for transfer in transfers {
        context = transfer.append(context, kit, account.id, coin).unwrap();
    }
    let mut tx = kit.build(&context)?;
    let entries: Vec<UtxoEntry> = [&account.coin, &controller.coin]
        .into_iter()
        .chain(coins)
        .chain(token_coins(transfers))
        .map(|coin| coin.utxo.clone())
        .collect();
    tx.commit_storage_mass(&entries).unwrap();
    Ok((tx, entries))
}

/// The coin a token held at the address points to in [`token_spend`] with `coins` coins: the first
/// of them, at input 2.
pub fn pointed_coin(coins: usize) -> Option<usize> {
    (coins > 0).then_some(2)
}

/// The input whose script refused a transaction the runtime laid out: a failed `require` in that
/// input, after every input before it had passed.
pub fn refused_input(built: Result<(Transaction, Vec<UtxoEntry>), BuilderError>) -> usize {
    match built {
        Ok(_) => panic!("the transaction unexpectedly built"),
        Err(BuilderError::InputScript {
            input_index,
            source: TxScriptError::VerifyError | TxScriptError::EvalFalse,
        }) => input_index,
        Err(error) => panic!("the transaction failed for an unexpected reason: {error}"),
    }
}
