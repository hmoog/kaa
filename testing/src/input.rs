//! An input of a transaction built by hand, and the transaction built from such inputs.

use argent_runtime::covenant_engine_flags;
use kaa_core_account::{Account, AccountOperation, Address, CallerRef, RedeemScript};
use kaa_devkit_wallet::{AddressExt, Coin, Live};
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{ScriptPublicKey, Transaction, TransactionInput, TransactionOutput, UtxoEntry},
};
use kaspa_txscript::pay_to_script_hash_signature_script_with_flags;

use crate::{ScriptPublicKeyTestExt, TransactionTestExt, open::OpenController};

/// An input and the signature script that spends it.
#[derive(Clone)]
pub struct Input {
    /// The coin the input spends.
    pub coin: Coin,
    /// The signature script, empty while the witness is not written.
    pub signature_script: Vec<u8>,
}

impl Input {
    /// `account` with the witness of `operation`, whatever it names.
    pub fn account(account: &Live<Account>, operation: AccountOperation) -> Self {
        Self {
            signature_script: account.state.signature_script(operation).to_vec(),
            coin: account.coin.clone(),
        }
    }

    /// `account` with `pushes` for a witness, whatever they are: for a witness its library would
    /// not write.
    pub fn account_pushing(account: &Live<Account>, pushes: Vec<u8>) -> Self {
        let redeem = account.state.redeem_script().to_vec();
        let flags = covenant_engine_flags();
        Self {
            signature_script: pay_to_script_hash_signature_script_with_flags(redeem, pushes, flags)
                .unwrap(),
            coin: account.coin.clone(),
        }
    }

    /// `coin` at the address of the account `account_id`, with the witness of that address.
    pub fn address(account_id: Hash, coin: Coin) -> Self {
        Self {
            signature_script: Address::try_new(account_id).unwrap().signature_script().to_vec(),
            coin,
        }
    }

    /// `coin` with no witness yet.
    pub fn unsigned(coin: Coin) -> Self {
        Self { coin, signature_script: vec![] }
    }

    /// The open controller `controller` beside an account at input 0 that is only spent.
    pub fn controller(controller: &OpenController) -> Self {
        Self { signature_script: controller.signature_script(), coin: controller.coin.clone() }
    }

    /// The open controller `controller` beside the caller that `caller_ref` names.
    pub fn controller_asked(controller: &OpenController, caller_ref: CallerRef) -> Self {
        Self {
            signature_script: controller.signature_script_asked(caller_ref),
            coin: controller.coin.clone(),
        }
    }

    /// The ordinary coin `coin` with no witness yet: [`raw`] signs it.
    pub fn ordinary(coin: Coin) -> Self {
        Self::unsigned(coin)
    }
}

/// The transaction of `inputs`, with their witnesses, and `outputs`, laid out with no help from the
/// Argent runtime and with nothing run, and its spent entries. An ordinary coin with an empty
/// witness is signed last, over the whole transaction.
pub fn raw(inputs: &[Input], outputs: &[TransactionOutput]) -> (Transaction, Vec<UtxoEntry>) {
    raw_with(inputs, outputs, &[], 0)
}

/// As [`raw`], with the payload `payload` and the lock time `lock_time`.
pub fn raw_with(
    inputs: &[Input],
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
                input.signature_script.clone(),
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
