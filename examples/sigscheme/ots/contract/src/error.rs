//! Why the one-time-signature sigscheme's library refuses a state or a spend.

/// Why this crate refuses a state or a spend.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The public key a sigscheme holds is zero.
    #[error("a one-time-signature sigscheme needs a nonzero public key")]
    ZeroPublicKey,

    /// The public key a sigscheme would hold after a spend is the one it holds now.
    #[error("a one-time public key cannot stay in place")]
    PublicKeyUnchanged,
}

/// A refusal of this crate is one of a controller's own library.
impl From<Error> for kaa_devkit_argent::Error {
    fn from(error: Error) -> Self {
        Self::controller(error)
    }
}
