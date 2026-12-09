//! One transaction of an account, signed by a one-time-signature
//! controller: a payment, or whatever else the controllers between the
//! account and this one let its key do.
//!
//! The builder is kaa-account's [`kaa_account::Spend`]. This file says what
//! is this controller's own: the message its key signs, the arguments of
//! its witness, and what it refuses beyond the builder's checks.

use argent_runtime::{ArgValue, args};
use kaa_account::{Endpoint, Kit, Result, SigningHash, Word, kcc20::Transfer};
use kaspa_ots_chain::ots::Signature;

use crate::{
    message::{SpendMessage, helper_signature},
    scripts::OtsController,
};

/// One spend of an account that a one-time-signature controller signs:
/// kaa-account's builder with this controller as the endpoint. `next` is
/// the guard the controller holds afterwards: the commitment to the key
/// that signs next, or the head of a fresh chain when this signature uses
/// a chain's last key. The wallet chooses it.
pub type Spend = kaa_account::Spend<OtsController>;

impl Endpoint for OtsController {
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

    /// The controller, the account, the guard the key opens, the guard the
    /// controller holds afterwards and `m`.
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
        Ok(args![account_input, spend.next.guard, signature.salt, signature.proof.clone(), m, helper_signature(&m)])
    }
}
