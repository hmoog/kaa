//! The devkit's traits in one import: `use kaa_devkit::prelude::*;`.
//!
//! The extension traits give the devkit's methods to types of kaa-core-account, Rusty Kaspa and
//! Argent. [`Controller`] and [`SigScheme`] are what a controller's crate implements, and a wallet
//! calls their functions on its controllers.

pub use crate::{
    AccountExt, AddressExt, ArtifactExt, Controller, P2sh, SigScheme, TransactionExt, TxContextExt,
};
