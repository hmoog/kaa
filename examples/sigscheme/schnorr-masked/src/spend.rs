//! The spend of an account that a masked Schnorr sigscheme signs: a payment, or whatever else the
//! controllers between the account and this one let its key do.
//!
//! The builder is kaa-devkit-argent's [`kaa_devkit_argent::Spend`]. What this sigscheme adds to it
//! is its [`SigScheme`](kaa_devkit_argent::SigScheme) implementation on [`SchnorrMasked`]: its key
//! signs the engine's signing hash of its input, and its witness carries the key, the signature and
//! the next commitment.

use crate::SchnorrMasked;

/// One spend of an account that a masked Schnorr sigscheme signs: kaa-devkit-argent's builder with
/// this controller as the sigscheme. `next` holds the commitment the controller holds afterwards:
/// the [`crate::SchnorrMaskedState::commitment`] of the key that signs next. The script refuses the
/// current one. It cannot tell an older one, so a wallet must never give the commitment of a key
/// that has already signed.
pub type Spend = kaa_devkit_argent::Spend<SchnorrMasked>;
