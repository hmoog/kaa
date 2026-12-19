//! What a policy adds to a controller.

use argent_runtime::ArtifactValue;
use kaspa_consensus_core::Hash;

use crate::{Controller, Result};

/// A controller that names other controllers and checks no signature: it stands on the way from an
/// account to the sigscheme that signs, and asks the controller that follows it. Its crate says,
/// for each way a caller may take it, what only its author knows: the entry, its arguments, what
/// the policy holds afterwards, which controller it asks and whether it answers a caller that is
/// changed. [`crate::Live::call`] makes a [`crate::PolicyCall`] of a live output and one such way.
pub trait Policy: Controller {
    /// The entry of the policy's script that `call` takes.
    fn entry(call: &Self::Call) -> &'static str;

    /// The arguments of that entry after the reference to the policy's caller.
    fn arguments(&self, call: &Self::Call) -> Result<Vec<ArtifactValue>>;

    /// What the policy holds after `call`.
    fn next_state(&self, call: &Self::Call) -> Self;

    /// The controller the policy's script asks through `call`: the one that stands after it on the
    /// way to the sigscheme that signs. Refused for a call whose entry never opens.
    fn asks(&self, call: &Self::Call) -> Result<Hash>;

    /// Whether the entry of `call` answers a caller that is changed.
    fn answers_change(call: &Self::Call) -> bool;

    /// The controllers a policy holding this state names.
    fn names(&self) -> Vec<Hash>;

    /// One way through the policy's script: an entry, with what it takes.
    type Call;
}
