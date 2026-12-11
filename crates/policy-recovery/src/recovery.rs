//! What a recovery policy names in its recovery slot.

use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

/// What a recovery policy names in its recovery slot. The script holds a
/// covenant ID there and asks for an input that carries it, so the three
/// names differ only in which ID the slot holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Recovery {
    /// The recovery controller with this covenant ID: a sigscheme, or a
    /// recovery policy one level down.
    Controller(Hash),
    /// No recovery controller yet. The slot holds the spend controller's
    /// ID, so the spend controller opens the recovery path as well, and
    /// may name a recovery controller later. Until then it holds the
    /// account completely: through the recovery path it may also move the
    /// account or close it.
    NotYet,
    /// No recovery controller, ever. The slot holds zero, and no input
    /// carries covenant ID zero, an ordinary coin included, so the
    /// recovery path never opens and the names never change.
    Never,
}
