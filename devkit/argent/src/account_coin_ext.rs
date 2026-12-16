//! What the kit adds to an account: the transactions that open, enter and spend it.

use argent_runtime::{InputSigScript, TxContext};
use kaa_core_account::Account;
use kaa_devkit_wallet::{AccountCoin, AccountExt, Coin, P2sh, Result};
use kaspa_consensus_core::tx::{Transaction, TransactionOutput};

use crate::{Kit, Live, SigScheme, Spend};

/// What the kit adds to an [`AccountCoin`]: its opening, its place in a transaction the Argent
/// runtime builds, and the spend.
pub trait AccountCoinExt {
    /// Fund a new account holding `initial`, which names a controller already open: `funding` is
    /// input 0 and authorizes it, and it is output 0. `change` outputs follow it. Refused if
    /// `initial` names zero.
    fn genesis(
        kit: &Kit<'_>,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &Account,
        reserve: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction>;

    /// Append the account to `context` as its next input, and its successor, holding `next` and
    /// bound to that input, as its next output. Refused if `next` names zero.
    fn enter<'a>(&self, context: TxContext<'a>, next: &Account) -> Result<TxContext<'a>>;

    /// Append the account to `context` as its next input, closing: it names no controller next and
    /// has no successor.
    fn enter_closing<'a>(&self, context: TxContext<'a>) -> TxContext<'a>;

    /// The output of the account's successor holding `next`, for an account spent at input `index`:
    /// bound to that input.
    fn successor_output(&self, next: &Account, index: usize) -> Result<TransactionOutput>;

    /// A [`Spend`] of this account that `signer` signs and leaves holding `next`, with no path, no
    /// coins and no transfers.
    fn spend<S: SigScheme>(&self, signer: &Live<S>, next: S) -> Spend<S>;
}

impl AccountCoinExt for AccountCoin {
    fn genesis(
        kit: &Kit<'_>,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &Account,
        reserve: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        initial.check_names_a_controller()?;
        kit.launch(funding, unlock, initial.script_public_key(), reserve, change)
    }

    fn enter<'a>(&self, context: TxContext<'a>, next: &Account) -> Result<TxContext<'a>> {
        next.check_names_a_controller()?;
        let successor = self.successor_output(next, context.inputs.len())?;
        let unlock = self.account.signature_script(next.controller).to_vec();
        Ok(context.input(self.coin.outpoint, self.coin.utxo.clone(), unlock, 0).output(
            successor.script_public_key,
            successor.covenant,
            successor.value,
        ))
    }

    fn enter_closing<'a>(&self, context: TxContext<'a>) -> TxContext<'a> {
        let unlock = self.account.closing_signature_script().to_vec();
        context.input(self.coin.outpoint, self.coin.utxo.clone(), unlock, 0)
    }

    fn successor_output(&self, next: &Account, index: usize) -> Result<TransactionOutput> {
        self.coin.successor_output(next.script_public_key(), self.id, index)
    }

    fn spend<S: SigScheme>(&self, signer: &Live<S>, next: S) -> Spend<S> {
        Spend {
            account: self.clone(),
            path: vec![],
            signer: signer.clone(),
            next,
            next_controller: None,
            close: false,
            coins: vec![],
            transfers: vec![],
        }
    }
}
