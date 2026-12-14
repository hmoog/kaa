//! The entrypoints of a token program.

use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Entrypoints {
    pub(super) transfer: String,
    pub(super) delegator: String,
}
