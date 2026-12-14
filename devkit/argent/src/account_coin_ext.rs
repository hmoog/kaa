//! What the kit adds to an account: the transactions that open, enter and spend it.

use argent_runtime::{InputSigScript, TxContext};
use kaa_core_account::Account;
use kaa_devkit_wallet::{AccountCoin, AccountExt, Coin, P2sh, Result};
use kaspa_consensus_core::tx::{CovenantBinding, Transaction, TransactionOutput};

use crate::{Kit, SigScheme, Spend};

/// What the kit adds to an [`AccountCoin`]: its opening, its place in a transaction the Argent
/// runtime builds, and the spend builder.
///
/// The three constants are where [`AccountCoinExt::begin`] puts the account, the controller it
/// names and the account's successor: the library's layout for one account, with the account in
/// front. The account's script enforces less: the account stands at any input, its successor at any
/// output, bound to the account's input, and the controller it names at the input right after it.
pub trait AccountCoinExt {
    /// The input of the account.
    const ACCOUNT_INPUT: usize = 0;
    /// The input of the controller the account names.
    const CONTROLLER_INPUT: usize = Self::ACCOUNT_INPUT + 1;
    /// The output of the account's successor.
    const ACCOUNT_OUTPUT: usize = Self::ACCOUNT_INPUT;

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

    /// Start a transaction of this account: the account as input 0 and its successor, holding
    /// `next`, as output 0. The caller appends the controller the account names as input 1, and
    /// whatever else the transaction holds.
    fn begin<'a>(&self, next: &Account) -> Result<TxContext<'a>>;

    /// Append the account to `context` as input `index`, and its successor, holding `next` and
    /// bound to that input, as the next output, wherever that stands. Refused unless `context`
    /// holds `index` inputs already. The caller appends the controller the account names right
    /// after it, as input `index + 1`; [`AccountCoin::check_paired`] checks the finished
    /// transaction.
    fn enter<'a>(
        &self,
        context: TxContext<'a>,
        next: &Account,
        index: usize,
    ) -> Result<TxContext<'a>>;

    /// Append the account to `context` as input `index`, closing: it names zero next and has no
    /// successor. Refused unless `context` holds `index` inputs already. The caller appends the
    /// controller the account names right after it, as input `index + 1`.
    fn enter_closing<'a>(&self, context: TxContext<'a>, index: usize) -> Result<TxContext<'a>>;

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

    fn begin<'a>(&self, next: &Account) -> Result<TxContext<'a>> {
        self.enter(TxContext::new(), next, Self::ACCOUNT_INPUT)
    }

    fn enter<'a>(
        &self,
        context: TxContext<'a>,
        next: &Account,
        index: usize,
    ) -> Result<TxContext<'a>> {
        context.check_entering(index)?;
        next.check_names_a_controller()?;
        let mut updated = self.account;
        let unlock = updated.update_controller(next.controller).to_vec();
        Ok(context.input(self.coin.outpoint, self.coin.utxo.clone(), unlock, 0).output(
            next.script_public_key(),
            Some(CovenantBinding::new(index as u16, self.id)),
            self.coin.utxo.amount,
        ))
    }

    fn enter_closing<'a>(&self, context: TxContext<'a>, index: usize) -> Result<TxContext<'a>> {
        context.check_entering(index)?;
        Ok(context.input(
            self.coin.outpoint,
            self.coin.utxo.clone(),
            self.account.close().to_vec(),
            0,
        ))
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

/// What an account's entering asks of the transaction it enters.
trait TxContextExt {
    /// Refused unless the transaction holds `index` inputs already.
    fn check_entering(&self, index: usize) -> Result<()>;
}

impl TxContextExt for TxContext<'_> {
    fn check_entering(&self, index: usize) -> Result<()> {
        if self.inputs.len() != index {
            return Err(format!(
                "the account enters at input {index}, and the transaction holds {} inputs",
                self.inputs.len()
            )
            .into());
        }
        Ok(())
    }
}
