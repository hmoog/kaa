//! The program section of a token configuration.

use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Program {
    pub(super) artifact: String,
}
