//! The spend of an account that a Schnorr sigscheme signs: a payment, or whatever else the
//! controllers between the account and this one let its key do.
//!
//! The builder is kaa-devkit-argent's [`kaa_devkit_argent::Spend`]. What this sigscheme adds to it
//! is its [`SigScheme`](kaa_devkit_argent::SigScheme) implementation on [`Schnorr`]: its key signs
//! the engine's signing hash of its input, and its witness carries the signature and the next key.

use crate::Schnorr;

/// One spend of an account that a Schnorr sigscheme signs: kaa-devkit-argent's builder with this
/// controller as the sigscheme. `next` holds the key the controller holds afterwards. It may be the
/// key it holds now.
pub type Spend = kaa_devkit_argent::Spend<Schnorr>;
