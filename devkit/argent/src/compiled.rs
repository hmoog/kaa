//! A controller's app, compiled.

use argent_runtime::Artifact;
use kaa_devkit_wallet::Result;

use crate::{Kit, kcc20::Token};

/// A controller's app, compiled from its crate's [`crate::Contracts`]: the artifact, and the
/// contract of the app that is the controller.
pub struct Compiled {
    /// The compiled app.
    pub artifact: Artifact,
    /// The contract of the app that is the controller.
    pub contract: &'static str,
}

impl Compiled {
    /// A kit over this app and the given apps: the controllers that stand between an account and
    /// this one, and whatever else a transaction of the account may contain.
    pub fn kit<'a>(&'a self, others: &[&'a Artifact]) -> Result<Kit<'a>> {
        self.kit_holding(others, &[])
    }

    /// As [`Compiled::kit`], for a wallet that also moves tokens of these KCC-20 programs.
    pub fn kit_holding<'a>(
        &'a self,
        others: &[&'a Artifact],
        tokens: &[&'a Token],
    ) -> Result<Kit<'a>> {
        let mut apps = vec![&self.artifact];
        apps.extend_from_slice(others);
        Kit::holding(&apps, tokens)
    }

    /// The length of the controller's compiled script, with its state left blank.
    pub fn script_len(&self) -> Result<usize> {
        Ok(self
            .artifact
            .sil_abi
            .contracts
            .get(self.contract)
            .ok_or_else(|| format!("missing {} contract", self.contract))?
            .compiled
            .bytecode
            .len())
    }
}
