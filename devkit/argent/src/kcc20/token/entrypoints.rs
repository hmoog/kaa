//! The entrypoints of a token program.

use serde::Deserialize;

/// The names of a token program's transfer entrypoints.
#[derive(Deserialize)]
pub(super) struct Entrypoints {
    /// The entry a transfer's leading input runs.
    pub(super) transfer: String,
    /// The entry every other token input of a transfer runs.
    pub(super) delegator: String,
}
