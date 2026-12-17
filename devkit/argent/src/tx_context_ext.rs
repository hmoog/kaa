//! What the kit adds to an Argent transaction context.

use argent_runtime::{ContextInput, TxContext};
use kaa_core_account::{Account, AccountOperation};
use kaa_devkit_wallet::{Coin, Live, P2sh, Result};
use kaspa_consensus_core::{Hash, tx::UtxoEntry};

use crate::{Kit, SigScheme, Spend};

/// What the kit adds to a [`TxContext`]: the spend of an account, the account itself, coins at its
/// address and its change.
pub trait TxContextExt<'a>: Sized {
    /// As [`TxContextExt::spend_with`], signed by `key` ([`SigScheme::sign`]).
    fn spend<S: SigScheme + 'a>(
        self,
        kit: &'a Kit<'_>,
        spend: &Spend<S>,
        key: &'a S::Key,
    ) -> Result<Self> {
        self.spend_with(kit, spend, move |message| S::sign(key, message))
    }

    /// Append `spend`, after [`Spend::check`]: its inputs as the next inputs, in the order of
    /// [`Spend::inputs`], each with sequence zero, and each successor and token output as the next
    /// outputs, bound to its input. Each controller's witness starts with the reference to the
    /// input before it, its caller.
    ///
    /// The spend signs when the context is built: every check of the transaction runs on the one
    /// being built, and only then is `sign` called with what the signing controller's key signs.
    fn spend_with<S: SigScheme + 'a>(
        self,
        kit: &'a Kit<'_>,
        spend: &Spend<S>,
        sign: impl Fn(&S::Message) -> Result<S::Signature> + 'a,
    ) -> Result<Self>;

    /// Append `account` as the next input, with sequence zero, and, unless `operation` closes it,
    /// its successor as the next output: bound to that input and holding what the account holds
    /// afterwards ([`Live::next_account`]).
    fn account(self, account: &Live<Account>, operation: AccountOperation) -> Result<Self>;

    /// Append a coin at the address of `account_id` as the next input, with sequence zero.
    fn coin(self, kit: &Kit<'_>, account_id: Hash, coin: &Coin) -> Result<Self>;

    /// Append an output at the address of `account_id` that holds what the inputs hold beyond the
    /// outputs and `fee`, unless that is nothing. Refused if they hold less.
    fn change(self, kit: &Kit<'_>, account_id: Hash, fee: u64) -> Result<Self>;

    /// The UTXO entries the context spends, in input order.
    fn entries(&self) -> Vec<UtxoEntry>;
}

impl<'a> TxContextExt<'a> for TxContext<'a> {
    fn spend_with<S: SigScheme + 'a>(
        self,
        kit: &'a Kit<'_>,
        spend: &Spend<S>,
        sign: impl Fn(&S::Message) -> Result<S::Signature> + 'a,
    ) -> Result<Self> {
        spend.append(self, kit, sign)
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

    fn coin(self, kit: &Kit<'_>, account_id: Hash, coin: &Coin) -> Result<Self> {
        let signature_script = kit.framework.address(account_id)?.signature_script().to_vec();
        Ok(self.input(coin.outpoint, coin.utxo.clone(), signature_script, 0))
    }

    fn change(self, kit: &Kit<'_>, account_id: Hash, fee: u64) -> Result<Self> {
        let mut rest = Some(0u64);
        for entry in self.entries() {
            rest = rest.and_then(|rest| rest.checked_add(entry.amount));
        }
        for spent in self.outputs.iter().map(|output| output.value).chain([fee]) {
            rest = rest.and_then(|rest| rest.checked_sub(spent));
        }
        match rest.ok_or("the inputs do not hold the outputs and the fee")? {
            0 => Ok(self),
            rest => {
                Ok(self.output(kit.framework.address(account_id)?.script_public_key(), None, rest))
            }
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
