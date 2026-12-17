//! What a recovery policy names in its recovery slot.

use kaspa_consensus_core::Hash;

/// What a recovery policy names in its recovery slot. The slot holds one covenant ID, and the three
/// names differ in which.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    /// The recovery controller with this covenant ID: a sigscheme, or a recovery policy one level
    /// down.
    Controller(Hash),
    /// No recovery controller yet. The slot holds the spend controller's ID, and the spend
    /// controller opens the recovery path as well.
    NotYet,
    /// No recovery controller, ever. The slot holds zero, and the recovery path never opens.
    Never,
}
