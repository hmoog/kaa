//! What the kit adds to an Argent transaction context.

use argent_runtime::{ContextInput, TxContext};
use kaa_devkit_wallet::{Coin, P2sh, Result};
use kaspa_consensus_core::{Hash, tx::UtxoEntry};

use crate::{Kit, SigScheme, Spend};

/// What the kit adds to a [`TxContext`]: the spend of an account, coins at its address and its
/// change.
pub trait TxContextExt<'a>: Sized {
    /// The UTXO entries the context spends, in input order.
    fn entries(&self) -> Vec<UtxoEntry>;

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
    /// outputs, bound to its input. Each controller's witness starts with the request of the input
    /// before it.
    ///
    /// The spend signs when the context is built: every check of the transaction runs on the one
    /// being built, and only then is `sign` called with what the signing controller's key signs.
    fn spend_with<S: SigScheme + 'a>(
        self,
        kit: &'a Kit<'_>,
        spend: &Spend<S>,
        sign: impl Fn(&S::Message) -> Result<S::Signature> + 'a,
    ) -> Result<Self>;

    /// Append a coin at the address of `account_id` as the next input, with sequence zero.
    fn coin(self, kit: &Kit<'_>, account_id: Hash, coin: &Coin) -> Result<Self>;

    /// Append an output at the address of `account_id` that holds what the inputs hold beyond the
    /// outputs and `fee`, unless that is nothing. Refused if they hold less.
    fn change(self, kit: &Kit<'_>, account_id: Hash, fee: u64) -> Result<Self>;
}

impl<'a> TxContextExt<'a> for TxContext<'a> {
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

    fn spend_with<S: SigScheme + 'a>(
        self,
        kit: &'a Kit<'_>,
        spend: &Spend<S>,
        sign: impl Fn(&S::Message) -> Result<S::Signature> + 'a,
    ) -> Result<Self> {
        spend.append(self, kit, sign)
    }

    fn coin(self, kit: &Kit<'_>, account_id: Hash, coin: &Coin) -> Result<Self> {
        let unlock = kit.framework.address(account_id)?.signature_script().to_vec();
        Ok(self.input(coin.outpoint, coin.utxo.clone(), unlock, 0))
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
}
