//! What a recovery policy holds.

use std::collections::BTreeMap;

use argent_runtime::{ArtifactValue, state};
use kaa_devkit_wallet::Result;
use kaspa_consensus_core::Hash;

use crate::Recovery;

/// What a recovery policy holds: the two controllers it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecoverableState {
    /// The covenant ID of the spend controller.
    pub spend: Hash,
    /// The recovery controller, if any.
    pub recovery: Recovery,
}

impl RecoverableState {
    /// The covenant ID the recovery slot holds.
    pub fn recovery_id(&self) -> Hash {
        match self.recovery {
            Recovery::Controller(id) => id,
            Recovery::NotYet => self.spend,
            Recovery::Never => Hash::default(),
        }
    }

    /// The controller that opens the recovery path: the recovery controller, or the spend
    /// controller while there is none yet. `None` when the path never opens.
    pub fn recoverer(&self) -> Option<Hash> {
        match self.recovery {
            Recovery::Never => None,
            _ => Some(self.recovery_id()),
        }
    }

    /// The controllers the policy names: the spend controller, and the recovery controller if it is
    /// another output.
    pub fn named(&self) -> Vec<Hash> {
        match self.recovery {
            Recovery::Controller(id) => vec![self.spend, id],
            _ => vec![self.spend],
        }
    }

    /// The state as the Argent runtime takes it, for code that builds a transaction with this
    /// policy in it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { spend: self.spend.as_bytes(), recovery: self.recovery_id().as_bytes() }
    }

    /// Whether the names can be the two controllers of the recovery policy with covenant ID `id`.
    /// The script holds whatever 32 bytes it is given. A spend slot that holds zero closes the
    /// spend path, which no one wants. Zero and the spend controller's ID in the recovery slot have
    /// their own names, so neither is named by accident. The policy's own ID in the spend slot
    /// closes the spend path for every account: beside the account the policy carries the account's
    /// request, never its own. In the recovery slot it opens the recover entry to anybody: spent
    /// without its caller, the policy carries whatever request its witness gives, its own included.
    pub fn check(&self, id: Hash) -> Result<()> {
        if self.spend == Hash::default() {
            return Err(
                "the spend controller of a recovery policy has a nonzero covenant ID".into()
            );
        }
        if let Recovery::Controller(recovery) = self.recovery {
            if recovery == Hash::default() {
                return Err(
                    "a recovery controller has a nonzero covenant ID: Recovery::Never names none"
                        .into(),
                );
            }
            if recovery == self.spend {
                return Err("the spend controller and the recovery controller are two outputs: Recovery::NotYet leaves recovery to the spend controller".into());
            }
        }
        if self.named().contains(&id) {
            return Err("a recovery policy does not name itself".into());
        }
        Ok(())
    }
}
