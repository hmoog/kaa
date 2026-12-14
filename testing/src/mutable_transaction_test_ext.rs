//! What a witness built inside the Argent runtime signs with.

use kaspa_consensus_core::{
    hashing::sighash_type::SIG_HASH_ALL,
    sign::sign_input,
    tx::{MutableTransaction, Transaction},
};

/// What a witness built inside the Argent runtime signs with: the transaction as the runtime hands
/// it to a witness.
pub trait MutableTransactionTestExt {
    /// What a KCC-20 key owner's witness carries for input `index`: a signature by `secret` over
    /// the whole transaction, then the signature-hash type.
    fn signature_by(&self, index: usize, secret: &[u8; 32]) -> Vec<u8>;
}

impl MutableTransactionTestExt for MutableTransaction<Transaction> {
    fn signature_by(&self, index: usize, secret: &[u8; 32]) -> Vec<u8> {
        let script = sign_input(&self.as_verifiable(), index, secret, SIG_HASH_ALL);
        assert_eq!(
            (script.len(), script[0]),
            (66, 65),
            "expected one push of a signature and its type"
        );
        script[1..].to_vec()
    }
}
