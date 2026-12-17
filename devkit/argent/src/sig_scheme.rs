//! What a sigscheme adds to a spend.

use argent_runtime::ArgValue;
use kaa_devkit_wallet::{Result, Word};
use kaspa_consensus_core::tx::Transaction;

use crate::{Controller, Kit, Spend};

/// A controller that checks a signature and names no other controller, and signs a spend: the one
/// the account's path ends in. Its crate says what its key signs, how it signs, what its witness
/// carries, and what it refuses beyond the spend's own checks.
pub trait SigScheme: Controller {
    /// What the sigscheme refuses in `spend` beyond what the spend checks: nothing, unless its
    /// crate says so.
    fn check_spend(_spend: &Spend<Self>, _kit: &Kit<'_>) -> Result<()> {
        Ok(())
    }

    /// What its key signs for `spend`, where `m` is the engine's signing hash of its input.
    fn message(spend: &Spend<Self>, m: Word) -> Result<Self::Message>;

    /// The signature by `key` over `message`.
    fn sign(key: &Self::Key, message: &Self::Message) -> Result<Self::Signature>;

    /// The arguments of [`SigScheme::ENTRY`] after the reference to the sigscheme's caller, for
    /// `spend` in the unsigned transaction `tx`, carrying `signature` over the message whose
    /// signing hash is `m`.
    fn arguments(
        spend: &Spend<Self>,
        tx: &Transaction,
        signature: &Self::Signature,
        m: Word,
    ) -> Result<Vec<ArgValue>>;

    /// What signs: a key, or whatever holds one.
    type Key: ?Sized;

    /// What its key signs for a spend.
    type Message;

    /// What its witness carries of a signature.
    type Signature;

    /// The entry of its script that a spend calls. Its first argument is the reference to the
    /// sigscheme's caller, `byte[2]`, as every controller's entry takes it.
    const ENTRY: &'static str = "authorize";
}
