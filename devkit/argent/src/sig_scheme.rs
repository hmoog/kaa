//! What a sigscheme adds to a spend.

use std::fmt::Debug;

use argent_runtime::ArgValue;
use kaa_devkit_wallet::{Result, Word};
use kaspa_consensus_core::tx::Transaction;

use crate::{Controller, Kit, Spend};

/// A controller that checks a signature and names no other controller, and signs a spend: the one
/// the account's path ends in. Its crate says what its key signs, what its witness carries, and
/// what it refuses beyond the spend's own checks.
pub trait SigScheme: Controller + Clone + Debug + PartialEq + Eq {
    /// What its key signs for a spend.
    type Message;

    /// What its witness carries of a signature.
    type Signature;

    /// The entry of its script that a spend calls. Its first argument is the request of the
    /// sigscheme's caller, `byte[2]`, as every controller's entry takes it.
    const ENTRY: &'static str;

    /// What the sigscheme refuses in `spend` beyond what the spend checks: its own successor, and
    /// inputs its key cannot afford. [`Spend::check`] runs it before anything is signed.
    fn check_spend(spend: &Spend<Self>, kit: &Kit<'_>) -> Result<()>;

    /// What its key signs for `spend`, whose transaction has the engine's signing hash `m` at the
    /// sigscheme's input. The spend calls it after every check.
    fn message(spend: &Spend<Self>, m: Word) -> Result<Self::Message>;

    /// The arguments of [`SigScheme::ENTRY`] after the request of the sigscheme's caller, which
    /// the spend puts first: those for `spend` in the unsigned transaction `tx`, carrying
    /// `signature` over the message whose signing hash is `m`.
    fn arguments(
        spend: &Spend<Self>,
        tx: &Transaction,
        signature: &Self::Signature,
        m: Word,
    ) -> Result<Vec<ArgValue>>;
}
