//! Why the masked Schnorr sigscheme's library refuses.

/// Why this crate refuses a state or a spend of a masked Schnorr sigscheme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The commitment a controller holds is zero.
    #[error("a masked Schnorr sigscheme holds a nonzero commitment")]
    ZeroCommitment,

    /// The commitment a controller would hold after a spend is the one it holds.
    #[error("the next commitment is the one the controller holds")]
    SameCommitment,
}

/// A refusal of this crate is one of a controller's own library.
impl From<Error> for kaa_devkit_argent::Error {
    fn from(error: Error) -> Self {
        Self::controller(error)
    }
}
