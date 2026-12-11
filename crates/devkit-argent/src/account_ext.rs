//! What the kit adds to an account: the transactions that open, enter
//! and spend it.

use argent_runtime::{InputSigScript, TxContext};
use kaspa_consensus_core::tx::{CovenantBinding, Transaction, TransactionOutput};

use kaa_account::{Account, AccountState, Coin, Result};

use crate::{Kit, SigScheme, Spend};

/// Where [`AccountExt::begin`] puts the account, the controller it names and
/// the account's successor. The account's script enforces less: the
/// account stands at any input, its successor at any output, bound to the
/// account's input, and the controller it names at the input right after
/// it. These three are the library's layout for one account, with the
/// account in front.
pub const ACCOUNT_INPUT: usize = 0;
pub const CONTROLLER_INPUT: usize = ACCOUNT_INPUT + 1;
pub const ACCOUNT_OUTPUT: usize = ACCOUNT_INPUT;

/// What the kit adds to an [`Account`]: its opening, its place in a
/// transaction the Argent runtime builds, and the spend builder.
pub trait AccountExt {
    /// Fund a new account that names a controller already open: `funding`
    /// is input 0 and authorizes it, and it is output 0. `change` outputs
    /// follow it. Open and verify the controller first: the account needs
    /// its covenant ID, and is exactly as sound as the output behind it.
    fn genesis(
        kit: &Kit<'_>,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &AccountState,
        reserve: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction>;

    /// Start a transaction of this account: the account as input 0 and its
    /// successor, holding `next`, as output 0. The caller appends the
    /// controller the account names as input 1, and whatever else the
    /// transaction holds.
    fn begin<'a>(&self, kit: &Kit<'_>, next: &AccountState) -> Result<TxContext<'a>>;

    /// Append the account to `context` as input `index`, and its successor,
    /// holding `next` and bound to that input, as the next output, wherever
    /// that stands. Refused unless `context` holds `index` inputs already.
    /// The caller appends the controller the account names right after it,
    /// as input `index + 1`; [`Account::check_paired`] checks the finished
    /// transaction.
    fn enter<'a>(&self, kit: &Kit<'_>, context: TxContext<'a>, next: &AccountState, index: usize) -> Result<TxContext<'a>>;

    /// Append the account to `context` as input `index`, closing: it names
    /// zero next and has no successor. Refused unless `context` holds
    /// `index` inputs already. The caller appends the controller the account
    /// names right after it, as input `index + 1`.
    fn enter_closing<'a>(&self, kit: &Kit<'_>, context: TxContext<'a>, index: usize) -> Result<TxContext<'a>>;

    /// The account's successor for an account spent at input `index`, bound
    /// to that input, as a controller that signs outputs commits to it. It
    /// may stand at any output.
    fn created(&self, kit: &Kit<'_>, next: &AccountState, index: usize) -> Result<TransactionOutput>;

    /// Start a spend of this account that `signer` signs and leaves
    /// holding `next`: the builder [`Spend`]. With nothing more it pays
    /// nothing and changes nothing but the signer.
    fn spend<S: SigScheme>(&self, signer: S, next: S::State) -> Spend<S>;
}

impl AccountExt for Account {
    fn genesis(
        kit: &Kit<'_>,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &AccountState,
        reserve: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        initial.check()?;
        kit.launch_script(funding, unlock, Account::script(kit.framework(), initial)?, reserve, change)
    }

    fn begin<'a>(&self, kit: &Kit<'_>, next: &AccountState) -> Result<TxContext<'a>> {
        append(self, kit, TxContext::new(), next, ACCOUNT_INPUT)
    }

    fn enter<'a>(&self, kit: &Kit<'_>, context: TxContext<'a>, next: &AccountState, index: usize) -> Result<TxContext<'a>> {
        check_entering(&context, index)?;
        append(self, kit, context, next, index)
    }

    fn enter_closing<'a>(&self, kit: &Kit<'_>, context: TxContext<'a>, index: usize) -> Result<TxContext<'a>> {
        check_entering(&context, index)?;
        let unlock = Account::unlock_closing(kit.framework(), &self.state)?;
        Ok(context.input(self.coin.outpoint, self.coin.utxo.clone(), unlock, 0))
    }

    fn created(&self, kit: &Kit<'_>, next: &AccountState, index: usize) -> Result<TransactionOutput> {
        Ok(TransactionOutput {
            value: self.coin.utxo.amount,
            script_public_key: Account::script(kit.framework(), next)?,
            covenant: Some(CovenantBinding::new(index as u16, self.id)),
        })
    }

    fn spend<S: SigScheme>(&self, signer: S, next: S::State) -> Spend<S> {
        Spend::new(self.clone(), signer, next)
    }
}

/// Refused unless `context` holds `index` inputs already.
fn check_entering(context: &TxContext<'_>, index: usize) -> Result<()> {
    if context.inputs.len() != index {
        return Err(format!("the account enters at input {index}, and the transaction holds {} inputs", context.inputs.len()).into());
    }
    Ok(())
}

/// The account as input `index` of `context`, and its successor holding
/// `next`, bound to that input, as the next output.
fn append<'a>(account: &Account, kit: &Kit<'_>, context: TxContext<'a>, next: &AccountState, index: usize) -> Result<TxContext<'a>> {
    let unlock = Account::unlock(kit.framework(), &account.state, next.controller)?;
    Ok(context.input(account.coin.outpoint, account.coin.utxo.clone(), unlock, 0).output(
        Account::script(kit.framework(), next)?,
        Some(CovenantBinding::new(index as u16, account.id)),
        account.coin.utxo.amount,
    ))
}
