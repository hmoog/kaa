//! What a wallet asks of an account's script.

use argent_runtime::InputSigScript;
use kaa_core_account::Account;
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput},
};

use crate::{Coin, Error, Live, P2sh, Result, TransactionExt};

/// What a wallet asks of an [`Account`].
pub trait AccountExt: Sized {
    /// The account naming `controller` ([`Account::new`]). Refused for zero.
    fn try_new(controller: Hash) -> Result<Self>;

    /// Whether the account names a controller, refused for zero: an account that names zero, as
    /// [`Account::default`] does, is frozen.
    fn check_names_a_controller(&self) -> Result<()>;

    /// Fund this account, which names a controller already open, with `value` sompi out of
    /// `funding`: its opening, [`Coin::genesis`] under the account's script. Refused for an account
    /// that names zero.
    fn genesis(
        &self,
        funding: &Coin,
        signature_script: InputSigScript<'_>,
        value: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction>;

    /// The account that the funding transaction `tx` opens holding this script, with its account
    /// ID: the lineage starts with one output, and that output holds this script. Refused for an
    /// account that names zero.
    ///
    /// It does not establish that the controller it names exists, or that a network accepted `tx`.
    /// Anyone can fund another genuine account that names the same controller, with another account
    /// ID.
    fn verify_genesis(&self, tx: &Transaction) -> Result<Live<Account>>;
}

impl AccountExt for Account {
    fn try_new(controller: Hash) -> Result<Self> {
        let account = Account::new(controller);
        account.check_names_a_controller()?;
        Ok(account)
    }

    fn check_names_a_controller(&self) -> Result<()> {
        if self.controller == Hash::default() {
            return Err(Error::ZeroController);
        }
        Ok(())
    }

    fn genesis(
        &self,
        funding: &Coin,
        signature_script: InputSigScript<'_>,
        value: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        self.check_names_a_controller()?;
        funding.genesis(signature_script, self.script_public_key(), value, change)
    }

    fn verify_genesis(&self, tx: &Transaction) -> Result<Live<Account>> {
        self.check_names_a_controller()?;
        let (id, coin) = tx.verify_singleton_genesis(&self.script_public_key())?;
        Ok(Live { id, coin, state: *self })
    }
}
