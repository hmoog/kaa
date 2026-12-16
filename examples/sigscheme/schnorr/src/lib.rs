//! kaa-examples-sigscheme-schnorr: the Schnorr sigscheme for
//! [kaa-core-account](../kaa_core_account/index.html).
//!
//! A [`Schnorr`] holds one x-only public key. It is spent only under a BIP-340 signature by that
//! key over the engine's signing hash of its own input, with hash type "all", and its successor
//! holds the key the witness names: another key, or the same one.
//!
//! It is a sigscheme: it names no other controller and does not know who names it. An account names
//! it directly, or a policy does. A [`kaa_devkit_argent::Spend`] takes the policies between the
//! account and this sigscheme as a path of [`kaa_devkit_wallet::Policy`]s, which the crate of each
//! makes. This crate knows no policy.
//!
//! This crate holds the script, what its output holds, and what this controller adds to a
//! [`kaa_devkit_argent::Spend`] ([`kaa_devkit_argent::SigScheme`]), the signature included. It
//! holds no key: keys come from the caller.
//!
//! Experimental research code. See `README.md`.

mod schnorr;

pub use schnorr::Schnorr;
