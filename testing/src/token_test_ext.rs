//! The KCC-20 reference token. The token program is the reference implementation's: its source,
//! read from its checkout under `upstream/` and compiled here.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use kaa_devkit_argent::{Result, kcc20::Token};
use kaa_devkit_wallet::Word;

/// The KCC-20 reference token, compiled from its source.
pub trait TokenTestExt: Sized {
    /// The checkout of the KCC-20 reference implementation.
    fn checkout() -> PathBuf;

    /// The reference token's KCC-20 configuration file.
    fn configuration() -> PathBuf;

    /// The token of `configuration`, its program compiled from `source` into `out` and accepted
    /// only if the result is the program it publishes ([`Token::load_with`]). Panics if `source`
    /// does not compile.
    fn compile(configuration: &Path, source: &Path, out: &Path) -> Result<Self>;

    /// The reference token, recompiled from its source into `out` and accepted only if the result
    /// is the program it publishes.
    fn rebuild(out: &Path) -> Self;

    /// The reference token, compiled once and shared. The artifact is held in memory.
    fn reference() -> Arc<Self>;

    /// The extension commitment of the reference token's outputs in the tests.
    const EXTENSION: Word = [0; 32];
}

impl TokenTestExt for Token {
    fn checkout() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../upstream/kcc20-reference")
    }

    fn configuration() -> PathBuf {
        Self::checkout().join("fixtures/public-mint/kcc20.json")
    }

    fn compile(configuration: &Path, source: &Path, out: &Path) -> Result<Self> {
        Token::load_with(configuration, argent::build_file(source, out).unwrap())
    }

    fn rebuild(out: &Path) -> Self {
        Self::compile(
            &Self::configuration(),
            &Self::checkout().join("contracts/public_mint.ag"),
            out,
        )
        .unwrap()
    }

    fn reference() -> Arc<Self> {
        static BUILT: OnceLock<Arc<Token>> = OnceLock::new();
        let built = || Arc::new(Self::rebuild(tempfile::tempdir().unwrap().path()));
        BUILT.get_or_init(built).clone()
    }
}
