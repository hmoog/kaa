//! Why a secret signs nothing.

/// What can go wrong with a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SigningError {
    /// 32 bytes that are no secret key of secp256k1.
    InvalidSecretKey,
}

impl std::fmt::Display for SigningError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSecretKey => write!(f, "not a secret key of secp256k1"),
        }
    }
}

impl std::error::Error for SigningError {}
