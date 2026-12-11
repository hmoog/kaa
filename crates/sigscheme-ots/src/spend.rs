//! One transaction of an account, signed by a one-time-signature
//! sigscheme: a payment, or whatever else the policies between the account
//! and this sigscheme let its key do.
//!
//! The builder is kaa-devkit-argent's [`kaa_devkit_argent::Spend`]. What
//! this sigscheme adds to it, the message its key signs, the arguments of
//! its witness and what it refuses beyond the builder's checks, is its
//! [`SigScheme`](kaa_devkit_argent::SigScheme) implementation on
//! [`Ots`].

use crate::Ots;

/// One spend of an account that a one-time-signature sigscheme signs:
/// kaa-devkit-argent's builder with this sigscheme as the signer. `next` is
/// the guard the sigscheme holds afterwards: the commitment to the key
/// that signs next, or the head of a fresh chain when this signature uses
/// a chain's last key. The wallet chooses it.
pub type Spend = kaa_devkit_argent::Spend<Ots>;
