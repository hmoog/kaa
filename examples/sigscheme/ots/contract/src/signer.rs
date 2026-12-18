//! What holds the keys of a one-time-signature sigscheme.

use kaa_devkit_argent::Result;

use crate::{Signature, SigningRequest};

/// What holds the keys of a one-time-signature sigscheme and signs with them: the key of a spend
/// ([`kaa_devkit_argent::SigScheme::Key`]).
pub trait Signer {
    /// The signature `request` asks for.
    fn sign(&self, request: &SigningRequest) -> Result<Signature>;
}
