//! The KCC-20 reference token. The token program is the reference implementation's: its source,
//! read from its checkout under `upstream/` and compiled here.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use kaa_devkit_argent::kcc20::Token;
use kaa_devkit_wallet::{Result, Word};

/// The KCC-20 reference token, compiled from its source.
pub trait TokenTestExt: Sized {
    /// The extension commitment of the reference token's outputs in the tests.
    const EXTENSION: Word = [0; 32];

    /// The checkout of the KCC-20 reference implementation.
    fn checkout() -> PathBuf;

    /// The reference token's KCC-20 configuration file.
    fn configuration() -> PathBuf;

    /// The token of `configuration`, its program compiled from `source` into `out` and accepted
    /// only if the result is the program it publishes ([`Token::with_artifact`]).
    fn compile(configuration: &Path, source: &Path, out: &Path) -> Result<Self>;

    /// The reference token, recompiled from its source into `out` and accepted only if the result
    /// is the program it publishes.
    fn rebuild(out: &Path) -> Self;

    /// The reference token, compiled once. The artifact is held in memory.
    fn reference() -> &'static Self;
}

impl TokenTestExt for Token {
    fn checkout() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../upstream/kcc20-reference")
    }

    fn configuration() -> PathBuf {
        Self::checkout().join("fixtures/public-mint/kcc20.json")
    }

    fn compile(configuration: &Path, source: &Path, out: &Path) -> Result<Self> {
        let published = Token::load(configuration)?;
        published.with_artifact(argent::build_file(source, out)?)
    }

    fn rebuild(out: &Path) -> Self {
        Self::compile(
            &Self::configuration(),
            &Self::checkout().join("contracts/public_mint.ag"),
            out,
        )
        .unwrap()
    }

    fn reference() -> &'static Self {
        static BUILT: OnceLock<Token> = OnceLock::new();
        BUILT.get_or_init(|| Self::rebuild(tempfile::tempdir().unwrap().path()))
    }
}
