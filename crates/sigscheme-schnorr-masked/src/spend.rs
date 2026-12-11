//! One transaction of an account, signed by a masked Schnorr sigscheme: a
//! payment, or whatever else the controllers between the account and this
//! one let its key do.
//!
//! The builder is kaa-devkit-argent's [`kaa_devkit_argent::Spend`]. This file says what
//! is this controller's own: its key signs the engine's signing hash of
//! its input, and its witness carries the key, the signature and the next
//! commitment.

use argent_runtime::{ArgValue, args};
use kaa_account::{Result, Word};
use kaa_devkit_argent::{Kit, SigScheme, Signer, SigningHash};

use crate::{scripts::SchnorrMasked, signing::MaskedSignature};

/// One spend of an account that a masked Schnorr sigscheme signs:
/// kaa-account's builder with this controller as the sigscheme. `next`
/// holds the commitment the controller holds afterwards: the
/// [`crate::commitment`] of the key that signs next. The script refuses the
/// current one. It cannot tell an older one, so a wallet must never give
/// the commitment of a key that has already signed.
pub type Spend = kaa_devkit_argent::Spend<SchnorrMasked>;

impl SigScheme for SchnorrMasked {
    /// The engine's signing hash of the controller's input, hash type
    /// "all", which the script fixes.
    type Message = SigningHash;
    type Signature = MaskedSignature;
    const ENTRY: &'static str = "authorize";

    /// The next commitment is nonzero
    /// ([`crate::SchnorrMaskedState::check`]) and not the one the
    /// controller holds, which the script refuses as well: the key that
    /// signs now is revealed by this spend.
    fn check_spend(spend: &Spend, _kit: &Kit<'_>) -> Result<()> {
        spend.next.check()?;
        if spend.next == spend.signer.state {
            return Err("the next commitment is the one the controller holds".into());
        }
        Ok(())
    }

    fn message(_spend: &Spend, m: SigningHash) -> Result<SigningHash> {
        Ok(m)
    }

    /// The key, the signature and the next commitment.
    fn arguments(spend: &Spend, signature: &MaskedSignature, _m: Word) -> Result<Vec<ArgValue>> {
        Ok(args![signature.key, signature.signature, spend.next.commitment])
    }
}

impl Signer for SchnorrMasked {
    /// A secret key of secp256k1, 32 bytes.
    type Key = Word;

    fn sign(secret: &Word, m: &SigningHash) -> Result<MaskedSignature> {
        Ok(MaskedSignature::sign(secret, m)?)
    }
}
