//! What the kit adds to an account: the transactions that open, enter and spend it.

use argent_runtime::{InputSigScript, TxContext};
use kaa_core_account::Account;
use kaa_devkit_wallet::{AccountCoin, AccountExt, Coin, P2sh, Result};
use kaspa_consensus_core::tx::{CovenantBinding, Transaction, TransactionOutput};

use crate::{Kit, SigScheme, Spend};

/// What the kit adds to an [`AccountCoin`]: its opening, its place in a transaction the Argent
/// runtime builds, and the spend.
///
/// The account's script asks that the controller it names be among the inputs with the account's
/// request first in its witness ([`kaa_core_account::Account::request`]), and that the account's
/// successor be bound to the account's input. Neither has a fixed place.
pub trait AccountCoinExt {
    /// Fund a new account holding `initial`, which names a controller already open: `funding` is
    /// input 0 and authorizes it, and it is output 0. `change` outputs follow it. Open and verify
    /// the controller first: the account needs its covenant ID, and is exactly as sound as the
    /// output behind it.
    fn genesis(
        kit: &Kit<'_>,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &Account,
        reserve: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction>;

    /// Append the account to `context` as its next input, and its successor, holding `next` and
    /// bound to that input, as its next output. The caller appends the controller the account
    /// names, with the account's request first in its witness; [`AccountCoin::check_paired`] checks
    /// the finished transaction.
    fn enter<'a>(&self, context: TxContext<'a>, next: &Account) -> Result<TxContext<'a>>;

    /// Append the account to `context` as its next input, closing: it names no controller next and
    /// has no successor. The caller appends the controller the account names, with the account's
    /// request first in its witness.
    fn enter_closing<'a>(&self, context: TxContext<'a>) -> TxContext<'a>;

    /// The account's successor for an account spent at input `index`, bound to that input, as a
    /// controller that signs outputs commits to it. It may stand at any output.
    fn successor_output(&self, next: &Account, index: usize) -> TransactionOutput;

    /// Start a spend of this account that `signer` signs and leaves holding `next`: the builder
    /// [`Spend`]. With nothing more it pays nothing and changes nothing but the signer.
    fn spend<S: SigScheme>(&self, signer: S, next: S::State) -> Spend<S>;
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
        kit.launch_script(funding, unlock, initial.script_public_key(), reserve, change)
    }

    fn enter<'a>(&self, context: TxContext<'a>, next: &Account) -> Result<TxContext<'a>> {
        next.check_names_a_controller()?;
        let successor = self.successor_output(next, context.inputs.len());
        let mut updated = self.account;
        let unlock = updated.update_controller(next.controller).to_vec();
        Ok(context.input(self.coin.outpoint, self.coin.utxo.clone(), unlock, 0).output(
            successor.script_public_key,
            successor.covenant,
            successor.value,
        ))
    }

    fn enter_closing<'a>(&self, context: TxContext<'a>) -> TxContext<'a> {
        context.input(self.coin.outpoint, self.coin.utxo.clone(), self.account.close().to_vec(), 0)
    }

    fn successor_output(&self, next: &Account, index: usize) -> TransactionOutput {
        TransactionOutput {
            value: self.coin.utxo.amount,
            script_public_key: next.script_public_key(),
            covenant: Some(CovenantBinding::new(index as u16, self.id)),
        }
    }

    fn spend<S: SigScheme>(&self, signer: S, next: S::State) -> Spend<S> {
        Spend::new(self.clone(), signer, next)
    }
}
