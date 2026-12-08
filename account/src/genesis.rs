//! Verify that a funding transaction created exactly one output of a lineage.
//!
//! The account's safety argument starts here. Assets trust any input that
//! carries the account's covenant ID, and the account trusts any input that
//! carries the covenant ID of the controller it names. Each of those
//! lineages must therefore begin with one output running the expected
//! script and nothing else. This follows the bootstrap check in
//! kaspa-ots-chain's `advanced_genesis`.

use kaspa_consensus_core::{
    Hash,
    constants::{MAX_SOMPI, TX_VERSION_TOCCATA},
    hashing::{covenant_id::covenant_id, tx as tx_hash},
    tx::{ScriptPublicKey, Transaction},
};

use crate::{Account, AccountState, Coin, Kit, Result};

/// Verify that `tx` binds exactly one output, that it holds `script`, and
/// that it carries the covenant ID consensus derives for a lineage that
/// starts with it alone. Returns that ID and the output. `what` names the
/// lineage in errors.
///
/// An account type uses this for its controllers: "this controller is of
/// type T" means exactly that its genesis passed here with T's script.
///
/// The transaction may carry ordinary change at any index.
pub fn verify_singleton_genesis(tx: &Transaction, script: &ScriptPublicKey, what: &str) -> Result<(Hash, Coin)> {
    if tx.version != TX_VERSION_TOCCATA || tx.is_coinbase() {
        return Err("expected an ordinary Toccata funding transaction".into());
    }
    let mut bound =
        tx.outputs.iter().enumerate().filter_map(|(index, output)| output.covenant.map(|binding| (index, output, binding)));
    let (index, output, binding) = bound.next().ok_or("missing genesis covenant output")?;
    if bound.next().is_some() {
        return Err(format!("{what} genesis requires exactly one bound output").into());
    }
    if output.value == 0 || output.value > MAX_SOMPI {
        return Err(format!("invalid {what} reserve").into());
    }
    if output.script_public_key != *script {
        return Err(format!("genesis output is not the trusted {what} with this state").into());
    }
    let input = tx.inputs.get(usize::from(binding.authorizing_input)).ok_or("genesis references a missing funding input")?;
    let index = u32::try_from(index)?;
    if binding.covenant_id != covenant_id(input.previous_outpoint, std::iter::once((index, output))) {
        return Err("covenant ID does not commit to this singleton genesis".into());
    }
    if tx.id() != tx_hash::id(tx) {
        return Err("funding transaction ID does not match its contents".into());
    }
    Ok((binding.covenant_id, Coin::from_output(tx, index)?))
}

/// Verify the singleton account in an accepted funding transaction and
/// return it with its account ID.
///
/// The output must hold the account script naming `controller`. Verify that
/// controller first, with its type's own check: an account is exactly as
/// sound as the output it names.
///
/// The caller must separately establish that the transaction was accepted on
/// the intended network, and must pin the returned account ID. Anyone can
/// fund another genuine account that names the same controller.
pub fn verify_account_genesis(tx: &Transaction, kit: &Kit<'_>, controller: Hash) -> Result<Account> {
    let state = AccountState::naming(controller);
    state.check()?;
    let (id, coin) = verify_singleton_genesis(tx, &kit.account_script(&state)?, "account")?;
    Ok(Account { id, coin, state })
}
