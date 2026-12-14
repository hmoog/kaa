//! What a sigscheme adds to the spend builder.

use std::fmt::Debug;

use argent_runtime::ArgValue;
use kaa_devkit_wallet::{Result, Word};
use serde::{Serialize, de::DeserializeOwned};

use crate::{Controller, Kit, SigningHash, Spend};

/// A controller that checks a signature and names no other controller, and signs a spend: the one
/// the account's path ends in. Its crate says what its key signs, what its witness carries, and
/// what it refuses beyond the builder's own checks.
pub trait SigScheme:
    Controller + Clone + Debug + PartialEq + Eq + Serialize + DeserializeOwned
{
    /// What its key signs for a spend.
    type Message;

    /// What its witness carries of a signature.
    type Signature;

    /// The entry of its script that a spend calls.
    const ENTRY: &'static str;

    /// What the sigscheme refuses in `spend` beyond what the builder checks: its own successor, and
    /// inputs its key cannot afford. The builder runs it before anything is signed.
    fn check_spend(spend: &Spend<Self>, kit: &Kit<'_>) -> Result<()>;

    /// What its key signs for `spend`, whose signing hash is `m`.
    fn message(spend: &Spend<Self>, m: SigningHash) -> Result<Self::Message>;

    /// The arguments of [`SigScheme::ENTRY`] for `spend`, carrying `signature` over the message
    /// whose signing hash is `m`.
    fn arguments(
        spend: &Spend<Self>,
        signature: &Self::Signature,
        m: Word,
    ) -> Result<Vec<ArgValue>>;
}
