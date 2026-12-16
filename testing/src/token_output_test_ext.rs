//! The token outputs of the tests.

use kaa_devkit_argent::kcc20::{TokenOutput, TokenState};

use crate::KAS;

/// The token outputs of the tests.
pub trait TokenOutputTestExt {
    /// A token output holding `state` and [`TokenOutputTestExt::SOMPI`].
    fn of(state: TokenState) -> Self;

    /// The sompi a token output carries in the tests.
    const SOMPI: u64 = KAS;
}

impl TokenOutputTestExt for TokenOutput {
    fn of(state: TokenState) -> Self {
        TokenOutput { state, value: Self::SOMPI }
    }
}
