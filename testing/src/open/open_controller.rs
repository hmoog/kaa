//! The open controller: a controller whose script checks nothing.

use std::{collections::BTreeMap, path::Path, sync::OnceLock};

use argent_runtime::{Artifact, ArtifactValue, EntryCall, InputSigScript, args, state};
use kaa_core_account::CallerRef;
use kaa_devkit_argent::{ArtifactExt, Kit};
use kaa_devkit_wallet::{Coin, TransactionExt, Word};
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction},
};

use crate::{CoinTestExt, FEE, InputSigScriptTestExt, RESERVE, caller_at};

/// The live output of one open controller, of the script in `contracts/open.ag`.
#[derive(Clone, Debug)]
pub struct OpenController {
    /// Its covenant ID.
    pub id: Hash,
    /// Its live output.
    pub coin: Coin,
    /// The word it holds, which tells one open controller from another.
    pub tag: Word,
}

impl OpenController {
    /// Fund an open controller that holds `tag` in every byte and return it verified.
    pub fn open(kit: &Kit<'_>, tag: u8) -> Self {
        Self::funded_by(kit, tag, &Coin::funding(tag, 1, RESERVE + FEE))
    }

    /// Another open controller that holds the same word and the same value, funded by another coin.
    /// It is another lineage: nothing but its covenant ID tells it from `self`.
    pub fn twin(&self, kit: &Kit<'_>) -> Self {
        let twin = Self::funded_by(kit, self.tag[0], &Coin::funding(self.tag[0], 6, RESERVE + FEE));
        assert_eq!(twin.coin.utxo.script_public_key, self.coin.utxo.script_public_key);
        assert_ne!(twin.id, self.id);
        twin
    }

    /// The open controller's script, compiled as an app of its own.
    pub fn app() -> &'static Artifact {
        static BUILT: OnceLock<Artifact> = OnceLock::new();
        BUILT.get_or_init(|| {
            let directory = tempfile::tempdir().unwrap();
            let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts/open.ag");
            argent::build_file(source, directory.path().join("open")).unwrap()
        })
    }

    /// The open controller's entry, called with `caller_ref`, the reference to its caller.
    pub fn call(caller_ref: CallerRef) -> EntryCall<'static> {
        EntryCall::new("spend").args(args![ArtifactValue::Bytes(caller_ref.number().to_vec())])
    }

    /// The state the controller holds.
    pub fn state(&self) -> BTreeMap<String, ArtifactValue> {
        state! { tag: self.tag }
    }

    /// The script public key of the controller's output.
    pub fn script_public_key(&self, kit: &Kit<'_>) -> ScriptPublicKey {
        kit.script_public_key_for_actor(Self::ACTOR, self.state()).unwrap()
    }

    /// The signature script that spends this controller beside an account at input 0 that is only
    /// spent: [`OpenController::signature_script_asked`] with the reference to that account.
    pub fn signature_script(&self) -> Vec<u8> {
        self.signature_script_asked(caller_at(0, false))
    }

    /// The signature script that spends this controller beside the caller that `caller_ref` names.
    /// It holds nothing else: an open controller answers every caller.
    pub fn signature_script_asked(&self, caller_ref: CallerRef) -> Vec<u8> {
        let args = [ArtifactValue::Bytes(caller_ref.number().to_vec())];
        Self::app().entry_signature_script(Self::CONTRACT, self.state(), "spend", &args).unwrap()
    }

    /// The controller after a transaction that returns it as output 1.
    pub fn successor(&self, tx: &Transaction) -> Self {
        self.successor_at(tx, 1)
    }

    /// The controller after a transaction that returns it as output `index`.
    pub fn successor_at(&self, tx: &Transaction, index: usize) -> Self {
        let coin = Coin::from_output(tx, index as u32).unwrap();
        assert_eq!(coin.utxo.covenant_id, Some(self.id));
        Self { id: self.id, coin, tag: self.tag }
    }

    /// An open controller that holds `tag` in every byte, funded by `coin` and verified.
    fn funded_by(kit: &Kit<'_>, tag: u8, coin: &Coin) -> Self {
        let word = [tag; 32];
        let script = kit.script_public_key_for_actor(Self::ACTOR, state! { tag: word }).unwrap();
        let tx =
            kit.genesis(coin, InputSigScript::ordinary(), script.clone(), RESERVE, &[]).unwrap();
        let (id, coin) = tx.verify_singleton_genesis(&script).unwrap();
        Self { id, coin, tag: word }
    }

    /// The open controller's actor, qualified by its app.
    pub const ACTOR: &'static str = "kaa_open_type::Open";

    /// The actor's contract in its app.
    const CONTRACT: &'static str = "Open";
}
