//! The one-time-signature sigscheme as a controller, and what it adds to
//! the spend builder.
//!
//! An [`Ots`] holds the guard of a chain of one-time keys and is spent by
//! one signature of the next key over the whole transaction. It is a
//! sigscheme: it names no other controller. An account names it directly,
//! or a policy does.

use std::collections::BTreeMap;

use argent_runtime::{ArgValue, ArtifactValue, args};
use kaa_devkit_argent::{
    Coin, Controller, Kit, Result, SigScheme, SigningHash, Word, kcc20::Transfer,
};
use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

use crate::{OTS, OtsState, Signature, Spend, SpendMessage, message::helper_signature};

/// The live output of one one-time-signature sigscheme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ots {
    /// Its covenant ID: what an account names, or a policy.
    pub id: Hash,
    pub coin: Coin,
    pub state: OtsState,
}

impl Controller for Ots {
    type State = OtsState;
    const ACTOR: &'static str = OTS;
    const WHAT: &'static str = "one-time-signature sigscheme";

    fn new(id: Hash, coin: Coin, state: OtsState) -> Self {
        Self { id, coin, state }
    }

    fn id(&self) -> Hash {
        self.id
    }

    fn coin(&self) -> &Coin {
        &self.coin
    }

    fn state(&self) -> &OtsState {
        &self.state
    }

    fn artifact(state: &OtsState) -> BTreeMap<String, ArtifactValue> {
        state.artifact()
    }

    /// A zero guard is refused: [`OtsState::check`].
    fn check_state(state: &OtsState, _id: Hash) -> Result<()> {
        state.check()
    }
}

impl Ots {
    /// The signature script that spends a sigscheme holding `state` with
    /// `signature` over a message with `m`, for the account at input
    /// `account_input`, and leaves it holding the guard `previous`. It
    /// carries the helper signature over `m`. This is the direct form of
    /// what [`crate::Spend`] builds through the Argent runtime.
    pub fn unlock(
        kit: &Kit<'_>,
        state: &OtsState,
        account_input: usize,
        previous: Word,
        signature: &Signature,
        m: Word,
    ) -> Result<Vec<u8>> {
        Self::unlock_presenting(
            kit,
            state,
            account_input,
            previous,
            signature,
            m,
            &helper_signature(&m),
        )
    }

    /// As [`Ots::unlock`], with `helper` in the place of the helper
    /// signature. Tests use it to present a wrong one. Only with the
    /// feature `test-hooks`, which only the tests turn on.
    #[cfg(feature = "test-hooks")]
    pub fn unlock_with_helper(
        kit: &Kit<'_>,
        state: &OtsState,
        account_input: usize,
        previous: Word,
        signature: &Signature,
        m: Word,
        helper: &[u8],
    ) -> Result<Vec<u8>> {
        Self::unlock_presenting(kit, state, account_input, previous, signature, m, helper)
    }

    /// The witness of [`Ots::unlock`], presenting `helper` as the helper
    /// signature.
    fn unlock_presenting(
        kit: &Kit<'_>,
        state: &OtsState,
        account_input: usize,
        previous: Word,
        signature: &Signature,
        m: Word,
        helper: &[u8],
    ) -> Result<Vec<u8>> {
        let args = [
            ArtifactValue::Int(i64::try_from(account_input)?),
            ArtifactValue::Bytes(previous.to_vec()),
            ArtifactValue::Bytes(signature.salt.to_vec()),
            ArtifactValue::Bytes(signature.proof.clone()),
            ArtifactValue::Bytes(m.to_vec()),
            ArtifactValue::Bytes(helper.to_vec()),
        ];
        kit.unlock(OTS, state.artifact(), "authorize", &args)
    }
}

impl SigScheme for Ots {
    type Message = SpendMessage;
    type Signature = Signature;
    const ENTRY: &'static str = "authorize";

    /// The guard moves on to a nonzero one, and no token input is open to
    /// borrowed receive: a key that signs once cannot afford an input that
    /// anyone may replace before the transaction confirms.
    fn check_spend(spend: &Spend, kit: &Kit<'_>) -> Result<()> {
        spend.next.check()?;
        if spend.next.guard == spend.signer.state.guard {
            return Err("a one-time guard cannot stay in place".into());
        }
        Transfer::check_closed_to_borrowing(kit, spend.account.id, &spend.transfers)
    }

    /// The sigscheme, the account, the guard the key opens, the guard the
    /// sigscheme holds afterwards and `m`.
    fn message(spend: &Spend, m: SigningHash) -> Result<SpendMessage> {
        Ok(SpendMessage {
            controller_id: spend.signer.id.as_bytes(),
            account_id: spend.account.id.as_bytes(),
            guard: spend.signer.state.guard,
            previous: spend.next.guard,
            sighash: m.bytes(),
        })
    }

    /// The index of the account's input, the next guard, the signature,
    /// `m` and the helper signature over `m`.
    fn arguments(spend: &Spend, signature: &Signature, m: Word) -> Result<Vec<ArgValue>> {
        let account_input = i64::try_from(spend.account_index())?;
        Ok(args![
            account_input,
            spend.next.guard,
            signature.salt,
            signature.proof.clone(),
            m,
            helper_signature(&m)
        ])
    }
}
