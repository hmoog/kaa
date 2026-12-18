//! Why the one-time-signature sigscheme's library refuses.

use crate::Wallet;

/// Why this crate refuses a state, a spend or a journal.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// What the kit refuses.
    #[error(transparent)]
    Devkit(kaa_devkit_argent::Error),

    /// The journal file could not be read or written.
    #[error(transparent)]
    Io(#[from] std::io::Error),

    /// A stored transaction could not be written as JSON, or read back.
    #[error(transparent)]
    Json(#[from] serde_json::Error),

    /// The operating system gave no random bytes for a master.
    #[error("operating system random source: {0}")]
    Random(getrandom::Error),

    /// The public key a sigscheme holds is zero.
    #[error("a one-time-signature sigscheme needs a nonzero public key")]
    ZeroPublicKey,

    /// The public key a sigscheme would hold after a spend is the one it holds now.
    #[error("a one-time public key cannot stay in place")]
    PublicKeyUnchanged,

    /// A wallet is asked for no key, or for more than [`Wallet::MAX_SLOTS`].
    #[error("slot count must be between 1 and {max}, and {0} was asked for", max = Wallet::MAX_SLOTS)]
    SlotCount(u32),

    /// Another signer holds the lock on the wallet file.
    #[error("wallet is locked by another signer")]
    Locked,

    /// The file does not start as a wallet file does.
    #[error("unrecognized wallet file")]
    Unrecognized,

    /// The header of the wallet file gives a slot count no wallet has.
    #[error("damaged wallet header")]
    DamagedHeader,

    /// The wallet file is shorter than its header says.
    #[error("incomplete or damaged wallet")]
    Incomplete,

    /// The key table of the wallet file is not what its tag covers.
    #[error("damaged wallet key table")]
    DamagedKeys,

    /// The record of a slot is not what its tag covers.
    #[error("damaged reservation; this slot cannot sign")]
    DamagedSlot,

    /// The record of a slot points outside what the file can hold of a stored transaction.
    #[error("damaged reference to a stored transaction")]
    DamagedReference,

    /// The file ends before the stored transaction a slot points to.
    #[error("stored transaction is incomplete")]
    IncompleteTransaction,

    /// A stored transaction is not what its tag covers.
    #[error("stored transaction is damaged; build it again to retry")]
    DamagedTransaction,

    /// A transaction is larger than the journal stores.
    #[error("stored transaction too large")]
    TransactionTooLarge,

    /// The wallet holds no key with the public key.
    #[error("this wallet holds no key for the current public key")]
    NoKey,

    /// The key a slot derives does not have the slot's public key.
    #[error("signing implementation does not match this wallet's public key")]
    KeyMismatch,

    /// The key is bound to another message.
    #[error("slot already bound to a different message")]
    Bound,

    /// The key is free, and no transaction is being built that would bind it.
    #[error(
        "the key is not bound to this message: Wallet::authorize runs the transaction and binds it"
    )]
    Free,

    /// A second message is to be signed in one transaction.
    #[error("the journal signs one message in a transaction")]
    OneMessage,

    /// No spend of a transaction signed through the journal.
    #[error("no spend of the transaction signs through this journal")]
    NothingSigned,

    /// The key before this one in its chain has not signed.
    #[error("an earlier key of this chain has not signed yet")]
    OutOfOrder,

    /// The last key of a chain is asked to sign without a replacement public key.
    #[error("the last key of a chain must install a replacement")]
    NeedsReplacement,

    /// A key that is not the last of its chain is given a replacement public key.
    #[error("only the last key of a chain can install a replacement")]
    NoReplacement,

    /// A replacement public key is zero or a public key of this wallet.
    #[error("a replacement must be nonzero and new to this wallet")]
    ReplacementNotNew,

    /// The public key a sigscheme would hold after a spend is not the next of the key's chain.
    #[error("successor is not this chain's next public key; only the last key can install another")]
    NotNextKey,
}

/// What the kit refuses, and what this crate refused inside it as itself.
impl From<kaa_devkit_argent::Error> for Error {
    fn from(error: kaa_devkit_argent::Error) -> Self {
        match error {
            kaa_devkit_argent::Error::Controller(own) => match own.downcast::<Self>() {
                Ok(own) => *own,
                Err(other) => Self::Devkit(kaa_devkit_argent::Error::Controller(other)),
            },
            error => Self::Devkit(error),
        }
    }
}

/// What the wallet kit refuses is the kit's refusal.
impl From<kaa_devkit_wallet::Error> for Error {
    fn from(error: kaa_devkit_wallet::Error) -> Self {
        Self::Devkit(error.into())
    }
}

/// A refusal of this crate is one of a controller's own library, and what the kit refused inside it
/// stays the kit's.
impl From<Error> for kaa_devkit_argent::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::Devkit(error) => error,
            error => Self::controller(error),
        }
    }
}
