//! The one-time-signature sigscheme: what it holds, and what it adds to a [`Spend`].
//!
//! An [`Ots`] holds the guard of a chain of one-time keys and is spent by one signature of the next
//! key over the whole transaction. It is a sigscheme: it names no other controller. An account
//! names it directly, or a policy does.

use std::collections::BTreeMap;

use argent_runtime::{ArgValue, ArtifactValue, args, state};
use kaa_devkit_argent::{Contracts, Controller, Kit, SigScheme, Spend, kcc20::Transfer};
use kaa_devkit_wallet::{Result, TransactionExt, Word};
use kaspa_consensus_core::{Hash, tx::Transaction};
use secp256k1::{Keypair, Message, SECP256K1};

use crate::{Signature, SpendMessage, Wallet};

/// What a one-time-signature sigscheme holds: the guard of its key chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ots {
    /// `link(previous guard, next one-time public key)` ([`crate::SigningKey::link`]). The chain's
    /// last key commits to a zero predecessor.
    pub guard: Word,
}

impl Ots {
    /// The helper signature over `m`: BIP-340 by [`Ots::HELPER_SECRET`], without auxiliary
    /// randomness, so the same `m` always gives the same 64 bytes. It holds no hash type byte.
    pub fn helper_signature(m: &Word) -> [u8; 64] {
        let keypair = Keypair::from_seckey_slice(SECP256K1, &Self::HELPER_SECRET)
            .expect("1 is a valid secret key");
        SECP256K1.sign_schnorr_no_aux_rand(&Message::from_digest(*m), &keypair).serialize()
    }

    /// The private key of the helper key: 1. It is public by design and approves nothing. Anyone
    /// can sign with it. A helper signature only shows the script that the `m` of a witness is the
    /// engine's signing hash of the transaction (docs/protocol.md).
    pub const HELPER_SECRET: Word = secp256k1::constants::ONE;

    /// The helper key's x-only public key, as the script holds it: the x coordinate of the
    /// secp256k1 generator.
    pub const HELPER_PUBLIC_KEY: Word = secp256k1::constants::GENERATOR_X;
}

impl Controller for Ots {
    fn values(&self) -> BTreeMap<String, ArtifactValue> {
        state! { guard: self.guard }
    }

    /// Refuses a zero guard.
    fn check(&self, _id: Hash) -> Result<()> {
        // A script holds whatever 32 bytes it is given.
        if self.guard == [0; 32] {
            return Err("a one-time-signature sigscheme needs a nonzero guard".into());
        }
        Ok(())
    }

    const ACTOR: &'static str = "kaa_examples_sigscheme_ots::SigScheme";
    const NAME: &'static str = "one-time-signature sigscheme";
    /// `sigscheme.ag`, and `ots.ag`, the verifier it imports.
    const CONTRACTS: Contracts = Contracts {
        folder: concat!(env!("CARGO_MANIFEST_DIR"), "/contracts"),
        sources: &["sigscheme.ag", "ots.ag"],
    };
}

impl SigScheme for Ots {
    /// Refuses a guard that stays in place, and a token input that is open to borrowed receive.
    fn check_spend(spend: &Spend<Self>, kit: &Kit<'_>) -> Result<()> {
        if spend.next_state.guard == spend.signer.state.guard {
            return Err(SpendMessage::GUARD_UNCHANGED.into());
        }
        // A key that signs once cannot afford an input that anyone may replace before the
        // transaction confirms.
        Transfer::check_closed_to_borrowing(kit, spend.account.id, &spend.transfers)
    }

    /// The sigscheme, the account, the guard the key opens, the guard the sigscheme holds
    /// afterwards and `m`.
    fn message(spend: &Spend<Self>, m: Word) -> Result<SpendMessage> {
        Ok(SpendMessage {
            controller_id: spend.signer.id.as_bytes(),
            account_id: spend.account.id.as_bytes(),
            guard: spend.signer.state.guard,
            previous: spend.next_state.guard,
            sighash: m,
        })
    }

    fn sign(wallet: &Wallet, message: &SpendMessage) -> Result<Signature> {
        wallet.sign_message(message)
    }

    /// The index of the account's input in `tx`, the next guard, the signature, `m` and the helper
    /// signature over `m`.
    fn arguments(
        spend: &Spend<Self>,
        tx: &Transaction,
        signature: &Signature,
        m: Word,
    ) -> Result<Vec<ArgValue>> {
        let account_input = i64::try_from(tx.input_index(&spend.account.coin.outpoint)?)?;
        Ok(args![
            account_input,
            spend.next_state.guard,
            signature.salt,
            signature.proof.clone(),
            m,
            Self::helper_signature(&m)
        ])
    }

    /// The signing journal of the key chain.
    type Key = Wallet;
    type Message = SpendMessage;
    type Signature = Signature;
}
