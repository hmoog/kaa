//! The one-time-signature sigscheme: what it holds, and what it adds to a [`Spend`].
//!
//! An [`Ots`] holds the guard of a chain of one-time keys and is spent by one signature of the next
//! key over the whole transaction, which the script engine verifies. It is a sigscheme: it names no
//! other controller. An account names it directly, or a policy does.

use std::collections::BTreeMap;

use argent_runtime::{ArgValue, ArtifactValue, args, state};
use kaa_devkit_argent::{Contracts, Controller, Result, SigScheme, Spend, kcc20::Transfer};
use kaa_devkit_wallet::{TransactionExt, Word};
use kaspa_consensus_core::{Hash, tx::Transaction};

use crate::{Error, Signature, SpendMessage, Wallet};

/// What a one-time-signature sigscheme holds: the guard of its key chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ots {
    /// `link(previous guard, next one-time public key)` ([`crate::SigningKey::link`]). The chain's
    /// last key commits to a zero predecessor.
    pub guard: Word,
}

impl Controller for Ots {
    fn values(&self) -> BTreeMap<String, ArtifactValue> {
        state! { guard: self.guard }
    }

    /// Refuses a zero guard.
    fn check(&self, _id: Hash) -> Result<()> {
        // A script holds whatever 32 bytes it is given.
        if self.guard == [0; 32] {
            return Err(Error::ZeroGuard.into());
        }
        Ok(())
    }

    const ACTOR: &'static str = "kaa_examples_sigscheme_ots::SigScheme";
    const CONTRACTS: Contracts = Contracts {
        folder: concat!(env!("CARGO_MANIFEST_DIR"), "/contracts"),
        sources: &["sigscheme.ag"],
    };
}

impl SigScheme for Ots {
    /// Refuses a guard that stays in place, and a token input that is open to borrowed receive.
    fn check_spend(spend: &Spend<Self>) -> Result<()> {
        if spend.next_state.guard == spend.signer.state.guard {
            return Err(Error::GuardUnchanged.into());
        }
        // A key that signs once cannot afford an input that anyone may replace before the
        // transaction confirms.
        Transfer::check_closed_to_borrowing(spend.account.id, &spend.transfers)
    }

    /// The sigscheme, the account, the guard the key opens, the guard the sigscheme holds
    /// afterwards and `m`.
    fn message(spend: &Spend<Self>, m: Word) -> Result<SpendMessage> {
        Ok(SpendMessage {
            controller_id: spend.signer.id.as_bytes(),
            account_id: spend.account.id.as_bytes(),
            guard: spend.signer.state.guard,
            previous: spend.next_state.guard,
            sighash: m,
        })
    }

    fn sign(wallet: &Wallet, message: &SpendMessage) -> Result<Signature> {
        Ok(wallet.sign_message(message)?)
    }

    /// The index of the account's input in `tx`, the next guard, the one-time public key and the
    /// signature as `OpWotsC` takes it. The script takes the signing hash from the engine.
    fn arguments(
        spend: &Spend<Self>,
        tx: &Transaction,
        signature: &Signature,
        _m: Word,
    ) -> Result<Vec<ArgValue>> {
        let account_input = i64::try_from(tx.input_index(&spend.account.coin.outpoint)?)?;
        Ok(args![account_input, spend.next_state.guard, signature.public_key, signature.bytes()])
    }

    /// The signing journal of the key chain.
    type Key = Wallet;
    type Message = SpendMessage;
    type Signature = Signature;
}
