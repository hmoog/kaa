//! One transaction of an account, signed by a one-time-signature
//! sigscheme: a payment, or whatever else the policies between the account
//! and this sigscheme let its key do.
//!
//! The builder is kaa-devkit-argent's [`kaa_devkit_argent::Spend`]. This file says what
//! is this sigscheme's own: the message its key signs, the arguments of
//! its witness, and what it refuses beyond the builder's checks.

use argent_runtime::{ArgValue, args};
use kaa_account::{Result, Word};
use kaa_devkit_argent::{Kit, SigScheme, SigningHash, kcc20::Transfer};

use crate::{
    message::{SpendMessage, helper_signature},
    ots::Signature,
    scripts::Ots,
};

/// One spend of an account that a one-time-signature sigscheme signs:
/// kaa-account's builder with this sigscheme as the signer. `next` is
/// the guard the sigscheme holds afterwards: the commitment to the key
/// that signs next, or the head of a fresh chain when this signature uses
/// a chain's last key. The wallet chooses it.
pub type Spend = kaa_devkit_argent::Spend<Ots>;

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
        Ok(args![account_input, spend.next.guard, signature.salt, signature.proof.clone(), m, helper_signature(&m)])
    }
}
