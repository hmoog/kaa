//! The one-time-signature sigscheme as a controller, and what it adds to the spend builder.
//!
//! An [`Ots`] holds the guard of a chain of one-time keys and is spent by one signature of the next
//! key over the whole transaction. It is a sigscheme: it names no other controller. An account
//! names it directly, or a policy does.

use std::collections::BTreeMap;

use argent_runtime::{ArgValue, ArtifactValue, args};
use kaa_core_account::Request;
use kaa_devkit_argent::{Contracts, Controller, Kit, SigScheme, kcc20::Transfer};
use kaa_devkit_wallet::{Coin, Result, TransactionExt, Word};
use kaspa_consensus_core::{Hash, tx::Transaction};

use crate::{OtsState, Signature, Spend, SpendMessage};

/// The live output of one one-time-signature sigscheme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ots {
    /// Its covenant ID: what an account names, or a policy.
    pub id: Hash,
    /// The coin of its live output.
    pub coin: Coin,
    /// What it holds: its guard.
    pub state: OtsState,
}

impl Controller for Ots {
    type State = OtsState;
    const ACTOR: &'static str = "kaa_examples_sigscheme_ots::SigScheme";
    const WHAT: &'static str = "one-time-signature sigscheme";

    fn new(id: Hash, coin: Coin, state: OtsState) -> Self {
        Self { id, coin, state }
    }

    fn id(&self) -> Hash {
        self.id
    }

    fn coin(&self) -> &Coin {
        &self.coin
    }

    fn state(&self) -> &OtsState {
        &self.state
    }

    fn artifact(state: &OtsState) -> BTreeMap<String, ArtifactValue> {
        state.artifact()
    }

    /// A zero guard is refused: [`OtsState::check`].
    fn check_state(state: &OtsState, _id: Hash) -> Result<()> {
        state.check()
    }
}

impl Ots {
    /// The Argent sources of the sigscheme. `sigscheme.ag` imports `ots.ag`, the verifier, for its
    /// two helpers, and writes the tagged hashes and the body of the verifier out itself.
    pub const CONTRACTS: Contracts = Contracts {
        folder: concat!(env!("CARGO_MANIFEST_DIR"), "/contracts"),
        sources: &["sigscheme.ag", "ots.ag"],
        contract: "SigScheme",
    };

    /// The private key of the helper key: 1. It is public by design and approves nothing. Anyone
    /// can sign with it. A helper signature only shows the script that the `m` of a witness is the
    /// engine's signing hash of the transaction (docs/protocol.md).
    pub const HELPER_SECRET: Word = {
        let mut secret = [0; 32];
        secret[31] = 1;
        secret
    };

    /// The helper key's x-only public key, as the script holds it: the x coordinate of the
    /// secp256k1 generator.
    pub const HELPER_PUBLIC_KEY: Word = [
        0x79, 0xbe, 0x66, 0x7e, 0xf9, 0xdc, 0xbb, 0xac, 0x55, 0xa0, 0x62, 0x95, 0xce, 0x87, 0x0b,
        0x07, 0x02, 0x9b, 0xfc, 0xdb, 0x2d, 0xce, 0x28, 0xd9, 0x59, 0xf2, 0x81, 0x5b, 0x16, 0xf8,
        0x17, 0x98,
    ];

    /// The helper signature over `m`: BIP-340 by [`Ots::HELPER_SECRET`], without auxiliary
    /// randomness, so the same `m` always gives the same 64 bytes. The script appends the hash type
    /// byte itself.
    pub fn helper_signature(m: &Word) -> [u8; 64] {
        let keypair =
            secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, &Self::HELPER_SECRET)
                .expect("1 is a valid secret key");
        secp256k1::SECP256K1
            .sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(*m), &keypair)
            .serialize()
    }

    /// The signature script that spends a sigscheme holding `state` with `signature` over a message
    /// with `m`, beside the caller that asks `request` of it, for the account at input
    /// `account_input`, and leaves it holding the guard `previous`. It carries the helper signature
    /// over `m`. This is the direct form of what [`crate::Spend`] builds through the Argent
    /// runtime.
    pub fn unlock(
        kit: &Kit<'_>,
        state: &OtsState,
        request: &Request,
        account_input: usize,
        previous: Word,
        signature: &Signature,
        m: Word,
    ) -> Result<Vec<u8>> {
        Self::unlock_presenting(
            kit,
            state,
            request,
            account_input,
            previous,
            signature,
            m,
            &Self::helper_signature(&m),
        )
    }

    /// As [`Ots::unlock`], with `helper` in the place of the helper signature. Tests use it to
    /// present a wrong one. Only with the feature `test-hooks`, which only the tests turn on.
    #[cfg(feature = "test-hooks")]
    #[allow(clippy::too_many_arguments)]
    pub fn unlock_with_helper(
        kit: &Kit<'_>,
        state: &OtsState,
        request: &Request,
        account_input: usize,
        previous: Word,
        signature: &Signature,
        m: Word,
        helper: &[u8],
    ) -> Result<Vec<u8>> {
        Self::unlock_presenting(kit, state, request, account_input, previous, signature, m, helper)
    }

    /// The witness of [`Ots::unlock`], presenting `helper` as the helper signature.
    #[allow(clippy::too_many_arguments)]
    fn unlock_presenting(
        kit: &Kit<'_>,
        state: &OtsState,
        request: &Request,
        account_input: usize,
        previous: Word,
        signature: &Signature,
        m: Word,
        helper: &[u8],
    ) -> Result<Vec<u8>> {
        let args = [
            ArtifactValue::Bytes(request.number.to_vec()),
            ArtifactValue::Int(i64::try_from(account_input)?),
            ArtifactValue::Bytes(previous.to_vec()),
            ArtifactValue::Bytes(signature.salt.to_vec()),
            ArtifactValue::Bytes(signature.proof.clone()),
            ArtifactValue::Bytes(m.to_vec()),
            ArtifactValue::Bytes(helper.to_vec()),
        ];
        kit.unlock(Self::ACTOR, state.artifact(), "authorize", &args)
    }
}

impl SigScheme for Ots {
    type Message = SpendMessage;
    type Signature = Signature;
    const ENTRY: &'static str = "authorize";

    /// The guard moves on to a nonzero one, and no token input is open to borrowed receive: a key
    /// that signs once cannot afford an input that anyone may replace before the transaction
    /// confirms.
    fn check_spend(spend: &Spend, kit: &Kit<'_>) -> Result<()> {
        spend.next.check()?;
        if spend.next.guard == spend.signer.state.guard {
            return Err("a one-time guard cannot stay in place".into());
        }
        Transfer::check_closed_to_borrowing(kit, spend.account.id, &spend.transfers)
    }

    /// The sigscheme, the account, the guard the key opens, the guard the sigscheme holds
    /// afterwards and `m`.
    fn message(spend: &Spend, m: Word) -> Result<SpendMessage> {
        Ok(SpendMessage {
            controller_id: spend.signer.id.as_bytes(),
            account_id: spend.account.id.as_bytes(),
            guard: spend.signer.state.guard,
            previous: spend.next.guard,
            sighash: m,
        })
    }

    /// The index of the account's input in `tx`, the next guard, the signature, `m` and the helper
    /// signature over `m`.
    fn arguments(
        spend: &Spend,
        tx: &Transaction,
        signature: &Signature,
        m: Word,
    ) -> Result<Vec<ArgValue>> {
        let account_input = i64::try_from(tx.input_index(&spend.account.coin.outpoint)?)?;
        Ok(args![
            account_input,
            spend.next.guard,
            signature.salt,
            signature.proof.clone(),
            m,
            Self::helper_signature(&m)
        ])
    }
}
