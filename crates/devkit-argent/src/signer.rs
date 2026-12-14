//! A sigscheme whose key signs directly.

use kaa_devkit_wallet::Result;

use crate::SigScheme;

/// A sigscheme whose key the caller holds and signs with directly. The one-time-signature sigscheme
/// is none: its keys sign through a journal that binds each key to one message.
pub trait Signer: SigScheme {
    /// The key, as the caller holds it.
    type Key: ?Sized;

    /// `message` signed by `key`.
    fn sign(key: &Self::Key, message: &Self::Message) -> Result<Self::Signature>;
}
