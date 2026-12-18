//! What the kit adds to an Argent transaction context.

use argent_runtime::{ContextInput, TxContext};
use kaa_core_account::{Account, AccountOperation, Address};
use kaa_devkit_wallet::{AddressExt, Coin, Live, P2sh};
use kaspa_consensus_core::{Hash, tx::UtxoEntry};

use crate::{Error, Kit, Result, SigScheme, Spend};

/// What the kit adds to a [`TxContext`]: the spend of an account and its signature, the account
/// itself, coins at its address and its change.
pub trait TxContextExt: Sized {
    /// Append `spend`, after [`Spend::check`]: its inputs as the next inputs, in the order of
    /// [`Spend::inputs`], each with sequence zero, and each successor and token output as the next
    /// outputs, bound to its input. Each controller's witness starts with the reference to the
    /// input before it, its caller.
    ///
    /// The sigscheme's witness is left open. [`TxContextExt::signature`] closes it, and
    /// [`Kit::assemble`] refuses a context in which it is open.
    fn spend<S: SigScheme>(self, kit: &Kit<'_>, spend: &Spend<S>) -> Result<Self>;

    /// Put `signature` into the witness of the sigscheme of `spend`, which the context holds: the
    /// reference to the sigscheme's caller, then what the sigscheme writes for the signature
    /// ([`SigScheme::arguments`]). Whether `signature` is one over [`Spend::message`] of this
    /// context is for the script to say, when [`Kit::assemble`] runs it.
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
}

impl TxContextExt for TxContext<'_> {
    fn spend<S: SigScheme>(self, kit: &Kit<'_>, spend: &Spend<S>) -> Result<Self> {
        spend.append(self, kit)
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
}
