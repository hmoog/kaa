//! The configuration file of a compiled token program.

use serde::Deserialize;

use crate::kcc20::token::{Entrypoints, Program};

/// A token's KCC-20 configuration file, as far as the devkit reads it.
#[derive(Deserialize)]
pub(super) struct Configuration {
    /// Where the compiled program is.
    pub(super) program: Program,
    /// The names of the program's transfer entrypoints.
    pub(super) entrypoints: Entrypoints,
    /// The KCC-2 owner schemes the token accepts.
    pub(super) owner_schemes: Vec<u8>,
    /// Token inputs one transfer may have.
    pub(super) max_token_inputs: usize,
    /// Token outputs one transfer may have.
    pub(super) max_token_outputs: usize,
}
