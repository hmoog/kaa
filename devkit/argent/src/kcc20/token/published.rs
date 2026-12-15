//! What is read of a published program artifact when its source is compiled again.

use serde::Deserialize;
use silverscript_abi::SilAbiArtifact;

/// A published program artifact, as far as [`crate::kcc20::Token::load_with`] reads it: the app's
/// name and its Silverscript part, which holds the scripts. That part is written in Silverscript's
/// format. The rest of an artifact is in the format of the Argent that built it.
#[derive(Deserialize)]
pub(super) struct Published {
    /// The app's name.
    pub(super) app: String,
    /// The Silverscript part: the contracts and their compiled scripts.
    pub(super) sil_abi: SilAbiArtifact,
}
