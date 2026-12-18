//! What is read of a published program artifact when its source is compiled again.

use serde::Deserialize;
use silverscript_abi::SilAbiArtifact;

/// A published program artifact, as far as the devkit reads it: the app's name and its Silverscript
/// part, which holds the scripts.
#[derive(Deserialize)]
pub(super) struct Published {
    /// The app's name.
    pub(super) app: String,
    /// The Silverscript part: the contracts and their compiled scripts.
    pub(super) sil_abi: SilAbiArtifact,
}
