//! The program section of a token configuration.

use serde::Deserialize;

/// The program section of a token configuration: where its artifact is.
#[derive(Deserialize)]
pub(super) struct Program {
    /// The artifact's file, relative to the configuration file.
    pub(super) artifact: String,
}
