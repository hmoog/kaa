//! What holds the keys of a one-time-signature sigscheme.

use kaa_core_devkit::Result;

use crate::{Signature, SigningRequest};

/// What holds the keys of a one-time-signature sigscheme and signs with them: the key of a spend
/// ([`kaa_core_devkit::SigScheme::Key`]).
pub trait Signer {
    /// The signature `request` asks for.
    fn sign(&self, request: &SigningRequest) -> Result<Signature>;
}
