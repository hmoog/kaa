//! What a wallet asks of an account's script.

use kaa_core_account::Account;
use kaspa_consensus_core::Hash;

use crate::Result;

/// What a wallet asks of an [`Account`], which kaa-core-account defines and guards nothing.
pub trait AccountExt {
    /// Whether the account names a controller, refused for zero. Its bytes are open, and zero in
    /// the slot, as [`Account::default`] holds, is an account that is frozen: no input counts as an
    /// input of covenant zero.
    fn check_names_a_controller(&self) -> Result<()>;
}

impl AccountExt for Account {
    fn check_names_a_controller(&self) -> Result<()> {
        if self.controller == Hash::default() {
            return Err("an account names a nonzero controller: no output carries zero".into());
        }
        Ok(())
    }
}
