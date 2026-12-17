//! An input of a transaction built by hand, and the transaction built from such inputs.

use kaa_devkit_argent::Kit;
use kaa_devkit_wallet::{AccountCoin, Coin};
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{ScriptPublicKey, Transaction, TransactionInput, TransactionOutput, UtxoEntry},
};

use crate::{ScriptPublicKeyTestExt, TransactionTestExt};

/// An input and the signature script that spends it.
#[derive(Clone)]
pub struct Extra {
    /// The coin the input spends.
    pub coin: Coin,
    /// The signature script, empty while the witness is not written.
    pub unlock: Vec<u8>,
}

impl Extra {
    /// `account` with the witness that names `next_controller` for its successor.
    pub fn account(account: &AccountCoin, next_controller: Hash) -> Self {
        Self {
            unlock: account.account.signature_script(next_controller).to_vec(),
            coin: account.coin.clone(),
        }
    }

    /// `account` spent for the last time: its witness pushes nothing for the next controller.
    pub fn closing(account: &AccountCoin) -> Self {
        Self {
            unlock: account.account.closing_signature_script().to_vec(),
            coin: account.coin.clone(),
        }
    }

    /// `coin` at the address of the account `account_id`, with the witness of that address.
    pub fn address(kit: &Kit<'_>, account_id: Hash, coin: Coin) -> Self {
        Self {
            unlock: kit.framework.address(account_id).unwrap().signature_script().to_vec(),
            coin,
        }
    }

    /// `coin` with no witness yet.
    pub fn unsigned(coin: Coin) -> Self {
        Self { coin, unlock: vec![] }
    }

    /// The ordinary coin `coin` with no witness yet: [`raw`] signs it.
    pub fn ordinary(coin: Coin) -> Self {
        Self::unsigned(coin)
    }
}

/// The transaction of `inputs`, with their witnesses, and `outputs`, laid out with no help from the
/// Argent runtime and with nothing run, and its spent entries. An ordinary coin with an empty
/// witness is signed last, over the whole transaction.
pub fn raw(inputs: &[Extra], outputs: &[TransactionOutput]) -> (Transaction, Vec<UtxoEntry>) {
    raw_with(inputs, outputs, &[], 0)
}

/// As [`raw`], with the payload `payload` and the lock time `lock_time`.
pub fn raw_with(
    inputs: &[Extra],
    outputs: &[TransactionOutput],
    payload: &[u8],
    lock_time: u64,
) -> (Transaction, Vec<UtxoEntry>) {
    let entries: Vec<UtxoEntry> = inputs.iter().map(|input| input.coin.utxo.clone()).collect();
    let spent = inputs
        .iter()
        .map(|input| {
            TransactionInput::new_with_compute_budget(
                input.coin.outpoint,
                input.unlock.clone(),
                0,
                0,
            )
        })
        .collect();
    let mut tx = Transaction::new(
        TX_VERSION_TOCCATA,
        spent,
        outputs.to_vec(),
        lock_time,
        SUBNETWORK_ID_NATIVE,
        0,
        payload.to_vec(),
    );
    for (index, entry) in entries.iter().enumerate() {
        if entry.script_public_key == ScriptPublicKey::ordinary()
            && tx.inputs[index].signature_script.is_empty()
        {
            tx.sign_ordinary(&entries, index);
        }
    }
    (tx, entries)
}
