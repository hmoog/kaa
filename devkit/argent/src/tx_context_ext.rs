//! What the devkit adds to an Argent transaction context.

use argent_runtime::{Artifact, BuilderError, ContextInput, TxContext};
use kaa_core_account::{Account, AccountOperation, Address};
use kaa_devkit_wallet::{AddressExt, Coin, Live, P2sh, TransactionExt};
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, UtxoEntry},
};

use crate::{Error, Result, SigScheme, Spend, builder};

/// What the devkit adds to a [`TxContext`]: the spend of an account and its signature, the account
/// itself, coins at its address and its change, and the transaction it describes.
pub trait TxContextExt: Sized {
    /// Append `spend`, after [`Spend::check`]: its inputs as the next inputs, in the order of
    /// [`Spend::inputs`], each with sequence zero, and each successor and token output as the next
    /// outputs, bound to its input. Each controller's witness starts with the reference to the
    /// input before it, its caller.
    ///
    /// The sigscheme's witness is left open. [`TxContextExt::signature`] closes it, and
    /// [`Spend::assemble`] refuses a context in which it is open.
    fn spend<S: SigScheme>(self, spend: &Spend<S>) -> Result<Self>;

    /// Put `signature` into the witness of the sigscheme of `spend`, which the context holds: the
    /// reference to the sigscheme's caller, then what the sigscheme writes for the signature
    /// ([`SigScheme::arguments`]). Whether `signature` is one over [`Spend::message`] of this
    /// context is for the script to say, when [`Spend::assemble`] runs it.
    fn signature<S: SigScheme>(self, spend: &Spend<S>, signature: &S::Signature) -> Result<Self>;

    /// Append `account` as the next input, with sequence zero, and, unless `operation` closes it,
    /// its successor as the next output: bound to that input and holding what the account holds
    /// afterwards ([`Live::next_account`]).
    fn account(self, account: &Live<Account>, operation: AccountOperation) -> Result<Self>;

    /// Append a coin at the address of `account_id` as the next input, with sequence zero.
    fn coin(self, account_id: Hash, coin: &Coin) -> Result<Self>;

    /// Append an output at the address of `account_id` that holds what the inputs hold beyond the
    /// outputs and `fee`, unless that is nothing. Refused if they hold less.
    fn change(self, account_id: Hash, fee: u64) -> Result<Self>;

    /// The UTXO entries the context spends, in input order.
    fn entries(&self) -> Vec<UtxoEntry>;

    /// The transaction the context describes without witnesses, compute budgets or storage mass:
    /// what the engine's signing hash covers. `apps` are as in [`TxContextExt::assemble`].
    fn unsigned(&self, apps: &[&Artifact]) -> Result<Transaction>;

    /// Build the transaction the context describes with the Argent runtime over `apps`, which hold
    /// every actor of the context: the runtime fills every witness, runs every input in the script
    /// engine and commits its compute budget, and the storage mass is committed after. An app named
    /// twice counts once. Refused over no app, and while the witness of a spend is open
    /// ([`Error::Unsigned`]).
    fn assemble(&self, apps: &[&Artifact]) -> Result<Transaction>;
}

impl TxContextExt for TxContext<'_> {
    fn spend<S: SigScheme>(self, spend: &Spend<S>) -> Result<Self> {
        spend.append(self)
    }

    fn signature<S: SigScheme>(self, spend: &Spend<S>, signature: &S::Signature) -> Result<Self> {
        spend.attach(self, signature)
    }

    fn account(self, account: &Live<Account>, operation: AccountOperation) -> Result<Self> {
        let next = account.next_account(operation)?;
        let index = self.inputs.len();
        let signature_script = account.state.signature_script(operation).to_vec();
        let context =
            self.input(account.coin.outpoint, account.coin.utxo.clone(), signature_script, 0);
        let Some(next) = next else { return Ok(context) };
        let successor = account.successor_output(&next, index)?;
        Ok(context.output(successor.script_public_key, successor.covenant, successor.value))
    }

    fn coin(self, account_id: Hash, coin: &Coin) -> Result<Self> {
        let signature_script = Address::try_new(account_id)?.signature_script().to_vec();
        Ok(self.input(coin.outpoint, coin.utxo.clone(), signature_script, 0))
    }

    fn change(self, account_id: Hash, fee: u64) -> Result<Self> {
        let mut rest = Some(0u64);
        for entry in self.entries() {
            rest = rest.and_then(|rest| rest.checked_add(entry.amount));
        }
        for spent in self.outputs.iter().map(|output| output.value).chain([fee]) {
            rest = rest.and_then(|rest| rest.checked_sub(spent));
        }
        match rest.ok_or(Error::InsufficientFunds)? {
            0 => Ok(self),
            rest => Ok(self.output(Address::try_new(account_id)?.script_public_key(), None, rest)),
        }
    }

    fn entries(&self) -> Vec<UtxoEntry> {
        self.inputs
            .iter()
            .map(|input| match input {
                ContextInput::Actor(input) | ContextInput::UnboundActor(input) => {
                    input.utxo.clone()
                }
                ContextInput::Ordinary(input) => input.utxo.clone(),
            })
            .collect()
    }

    fn unsigned(&self, apps: &[&Artifact]) -> Result<Transaction> {
        Ok(builder::over(apps)?.build_unsigned(self)?.tx)
    }

    fn assemble(&self, apps: &[&Artifact]) -> Result<Transaction> {
        let mut tx = builder::over(apps)?.build(self).map_err(|error| match error {
            BuilderError::EntryArgsCallback { input_index, actor, entry, source } => {
                match source.downcast::<Error>() {
                    Ok(refused) => *refused,
                    Err(source) => {
                        BuilderError::EntryArgsCallback { input_index, actor, entry, source }.into()
                    }
                }
            }
            error => error.into(),
        })?;
        tx.commit_storage_mass(&self.entries())?;
        Ok(tx)
    }
}
