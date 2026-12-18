//! The SLH-DSA sigscheme: what it holds, and what it adds to a [`Spend`].

use std::collections::BTreeMap;

use ::slh_dsa::{Sha2_128s, SigningKey, signature::Signer};
use argent_runtime::{ArgValue, ArtifactValue, args, state};
use kaa_devkit_argent::{Controller, Error, Result, SigScheme, Spend};
use kaa_devkit_wallet::Word;

/// What an SLH-DSA sigscheme holds: the key that signs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlhDsa {
    /// A public key of SLH-DSA-SHA2-128s: its public seed, then the root of its tree, 16 bytes
    /// each.
    pub key: Word,
}

impl SlhDsa {
    /// The state that holds the public key of `key`.
    pub fn of_key(key: &SigningKey<Sha2_128s>) -> Self {
        Self { key: key.as_ref().to_bytes().into() }
    }

    /// The number `OpSphincs` takes for the parameter set of the script: SLH-DSA-SHA2-128s.
    pub const PARAMETER_SET: u8 = 0;

    /// The length of a signature of SLH-DSA-SHA2-128s.
    pub const SIGNATURE_LEN: usize = 7_856;
}

impl Controller for SlhDsa {
    fn values(&self) -> BTreeMap<String, ArtifactValue> {
        state! { key: self.key }
    }

    const ACTOR: &'static str = "kaa_examples_sigscheme_slh_dsa_contract::SigScheme";
    const ARTIFACT: &'static str = include_str!("../contracts/generated/artifact.json");
}

impl SigScheme for SlhDsa {
    fn message(_spend: &Spend<Self>, m: Word) -> Result<Word> {
        Ok(m)
    }

    /// A signature of pure SLH-DSA with an empty context and no added randomness: the same key and
    /// the same signing hash always give the same bytes.
    fn sign(key: &SigningKey<Sha2_128s>, m: &Word) -> Result<[u8; SlhDsa::SIGNATURE_LEN]> {
        Ok(key.try_sign(m).map_err(Error::controller)?.to_bytes().into())
    }

    /// The signature and the next key.
    fn arguments(
        spend: &Spend<Self>,
        signature: &[u8; SlhDsa::SIGNATURE_LEN],
    ) -> Result<Vec<ArgValue>> {
        Ok(args![signature.to_vec(), spend.next_state.key])
    }

    type Key = SigningKey<Sha2_128s>;
    /// The engine's signing hash of the controller's input, hash type "all", which the script
    /// fixes.
    type Message = Word;
    /// The 7,856 bytes `OpSphincs` takes as the signature.
    type Signature = [u8; SlhDsa::SIGNATURE_LEN];
}
