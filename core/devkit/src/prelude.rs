//! The devkit's traits in one import: `use kaa_core_devkit::prelude::*;`.
//!
//! The extension traits give the devkit's methods to types of kaa-core-account, Rusty Kaspa and
//! Argent. [`Controller`], [`SigScheme`] and [`Policy`] are what a controller's crate implements,
//! and a wallet calls their functions on its controllers.

pub use crate::{
    AccountExt, AddressExt, ArtifactExt, Controller, P2sh, Policy, SigScheme, TransactionExt,
    TxContextExt,
};
