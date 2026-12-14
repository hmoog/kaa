//! The configuration file of a compiled token program.

use serde::Deserialize;

use crate::kcc20::token::{Entrypoints, Program};

#[derive(Deserialize)]
pub(super) struct Configuration {
    pub(super) program: Program,
    pub(super) entrypoints: Entrypoints,
    pub(super) owner_schemes: Vec<u8>,
    pub(super) max_token_inputs: usize,
    pub(super) max_token_outputs: usize,
}
