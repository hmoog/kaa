//! kaa-examples-sigscheme-slh-dsa-contract: the SLH-DSA sigscheme for
//! [kaa-core-account](../kaa_core_account/index.html).
//!
//! An [`SlhDsa`] holds one public key of SLH-DSA-SHA2-128s, the stateless hash-based signature
//! scheme of FIPS 205 in its smallest parameter set. It is spent only under a signature by that key
//! over the engine's signing hash of its own input, with hash type "all", which the script engine
//! verifies with the opcode `OpSphincs`. Its successor holds the key the witness names: another
//! key, or the same one. A key signs any number of spends.
//!
//! It is a sigscheme: it names no other controller and does not know who names it. An account names
//! it directly, or a policy does. A [`kaa_devkit_argent::Spend`] takes the policies between the
//! account and this sigscheme as a path of [`kaa_devkit_wallet::Policy`]s, which the crate of each
//! makes.
//!
//! This crate holds the script, what its output holds, and what this controller adds to a
//! [`kaa_devkit_argent::Spend`] ([`kaa_devkit_argent::SigScheme`]), the signature included. Keys
//! come from the caller.
//!
//! Experimental research code. See `README.md`.

mod slh_dsa;

pub use slh_dsa::SlhDsa;
