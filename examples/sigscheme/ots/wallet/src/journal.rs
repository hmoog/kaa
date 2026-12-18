//! A local signing journal for one chain of one-time keys.
//!
//! A covenant lets an output be spent once, but nothing on chain stops its key from signing two
//! different transactions before either confirms. Two signatures under one key can expose enough
//! chain values to forge a third. This file is the only thing that prevents it, so every rule here
//! fails closed.
//!
//! The design is kaspa-ots-chain's `chain-journal`: one exclusively locked file, a key table and
//! one preallocated record per key, a keyed tag over each, and a synced reservation before a
//! signature leaves the process. Two things differ. The record holds the signed message, the
//! signing hash of the sigscheme's input, and points at the stored transaction, so an interrupted
//! payment can be sent again. And [`Journal::authorize`] runs the transaction in the script engine
//! before it binds the key.
//!
//! A spend signs while its transaction is built, with the key it was appended with
//! ([`kaa_devkit_argent::TxContextExt::spend`]). The journal signs through
//! [`Journal::sign_request`]: with a key bound to exactly the message it is given, and with a free
//! key only while [`Journal::authorize`] builds the transaction.
//!
//! One file is one chain, and a chain belongs to one sigscheme. The journal does not know which one
//! that is. It signs for whichever spend presents its next public key, so give a chain's head to
//! one sigscheme only.
//!
//! # What is guaranteed
//!
//! On one local filesystem that honors file locks and durable writes, with one copy of the file:
//!
//! * One message per key. A signature is returned only after a record that binds its key to the
//!   exact message has been written and `sync_all` has returned. A bound key never signs another
//!   message. Asking again for the same message returns the identical signature. No function frees
//!   a record.
//! * No key for a transaction that did not run. [`Journal::authorize`] builds the transaction, in
//!   which the spend checks itself and the transaction and the key signs in memory, and runs the
//!   complete transaction in the script engine under its committed budgets, the mass limits and the
//!   default relay fee floor. Only then is the key bound and the signature returned. A spend that
//!   fails any of that leaves the key free, and the signature made for it is dropped without
//!   leaving the process.
//! * Chain order. A key signs only after the key before it has signed, and only a spend that leaves
//!   the sigscheme holding the chain's next public key. A key's public key comes to exist on chain
//!   through its predecessor's signature alone, so a request that skips ahead describes a sigscheme
//!   that cannot be live. The order is the journal's rule alone: the sigscheme's script takes
//!   whatever public key a key signs.
//! * Fail closed. A record that does not verify under the file's keyed tag never signs again,
//!   whatever it held. A damaged header or key table refuses to open.
//!
//! # What is not
//!
//! WARNING: never restore an older copy of this file, and never run a second writable copy of it. A
//! copy taken before a signature has no memory of that signature and will sign another message with
//! the same key. A local file cannot detect either, and it does not solve filesystem rollback or
//! synchronization between devices.
//!
//! * The master secret is stored unencrypted, and is not wiped from memory. Anyone who can read the
//!   file derives every key. On Unix the file is created with mode 0600. Encrypt and control access
//!   at the storage layer.
//! * The engine runs against the UTXO entries the caller supplies. Nothing here talks to a node, so
//!   the journal cannot know that an input exists or is unspent. A key bound to a transaction that
//!   never confirms is used up, and the chain stops there: there is no skip branch, and
//!   kaspa-ots-chain has none either. The fee of a signed transaction cannot be raised: not by
//!   signing again, and not by anybody else, because the signature covers the whole transaction.
//! * Only the last key of a chain installs the head of another chain. The journal checks that the
//!   replacement is nonzero and not a public key of its own. It cannot check that a fresh journal
//!   for it exists, is unused and is yours. A wrong replacement freezes the sigscheme.
//! * A crash while a record is being written can leave that slot damaged. No signature was released
//!   for it, and none ever will be. If it was the next key, the sigscheme's public key waits for a
//!   key that never signs, and no later key fits that public key: the chain stops.
//! * A stopped chain freezes an account that names this sigscheme directly: nothing else can spend
//!   the account. An account that names a recovery policy with this sigscheme for its spend path
//!   has a second way: whatever that policy names for its recovery path replaces this one, and the
//!   account and its address stay.

use std::{
    cell::{Cell, RefCell},
    fs::{File, OpenOptions, TryLockError},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

use argent_runtime::TxContext;
use kaa_devkit_argent::{Kit, Spend};
use kaa_devkit_wallet::Word;
use kaa_examples_sigscheme_ots_contract::{Ots, Signature, Signer, SigningRequest};
use kaspa_consensus_core::tx::Transaction;

use crate::{Error, Result, SigningKey};

mod authorized;
mod binding;
mod slot_status;

pub use authorized::Authorized;
use binding::Binding;
pub use slot_status::SlotStatus;

/// The signing journal of one chain of one-time keys: one exclusively locked file.
pub struct Journal {
    /// The journal file, locked by this process.
    file: File,
    /// The secret every key and tag of the file derives from.
    master: Word,
    /// The public key of each slot, slot 1 first.
    public_keys: Vec<Word>,
    /// Whether [`Journal::authorize`] is building a transaction.
    authorizing: Cell<bool>,
    /// The slot, message and signature of the key that signed while [`Journal::authorize`] built.
    released: RefCell<Option<(u32, Word, Signature)>>,
}

impl Journal {
    /// Create a journal with a fresh random master and `slots` one-time keys. Refuses to overwrite
    /// an existing file.
    pub fn create(path: &Path, slots: u32) -> Result<Self> {
        let mut master = Self::ZERO;
        getrandom::getrandom(&mut master).map_err(Error::Random)?;
        Self::create_with_master(path, slots, master)
    }

    /// Create a journal with `slots` one-time keys, all derived from `master`. Refuses to overwrite
    /// an existing file.
    pub fn create_with_master(path: &Path, slots: u32, master: Word) -> Result<Self> {
        if !(1..=Self::MAX_SLOTS).contains(&slots) {
            return Err(Error::SlotCount(slots));
        }
        let mut table = Vec::with_capacity(slots as usize * 32);
        for slot in 1..=slots {
            table.extend_from_slice(&Self::slot_key(&master, slot).public_key());
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(path)?;
        file.lock()?;
        file.write_all(Self::MAGIC)?;
        file.write_all(&slots.to_le_bytes())?;
        file.write_all(&master)?;
        file.write_all(&Self::table_tag(&master, slots, &table))?;
        file.write_all(&table)?;
        for slot in 1..=slots {
            file.write_all(&Self::record(&master, slot, None))?;
        }
        file.sync_all()?;
        #[cfg(unix)]
        {
            let parent = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            File::open(parent)?.sync_all()?;
        }
        Ok(Self::over(file, master, &table))
    }

    /// Open and exclusively lock a journal, waiting for another signer to finish. The lock is held
    /// until the value is dropped, across every read, reservation and signature.
    pub fn open(path: &Path) -> Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        file.lock()?;
        Self::read(file)
    }

    /// As [`Journal::open`], but refuse at once while another signer holds the file.
    pub fn try_open(path: &Path) -> Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        match file.try_lock() {
            Ok(()) => Self::read(file),
            Err(TryLockError::WouldBlock) => Err(Error::Locked),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }

    /// Build the transaction `context` describes, in which a spend signs through
    /// [`Journal::sign_request`], run it, and return it with the signature.
    ///
    /// The key is bound, and the transaction stored beside the reservation, only after the complete
    /// transaction has passed the script engine, its mass limits and the default relay fee floor. A
    /// transaction that fails leaves the key free. Refused if no spend of the transaction signs
    /// through this journal.
    pub fn authorize(&self, kit: &Kit<'_>, context: &TxContext<'_>) -> Result<Authorized> {
        /// Ends the building of a transaction, however it ends.
        struct Building<'a>(&'a Cell<bool>);
        impl Drop for Building<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }

        self.released.replace(None);
        let assembled = {
            self.authorizing.set(true);
            let _building = Building(&self.authorizing);
            kit.assemble_relayable(context)
        };
        // Whatever was signed for a transaction that did not run is dropped here.
        let released = self.released.take();
        let transaction = assembled?;
        let (slot, message, signature) = released.ok_or(Error::NothingSigned)?;
        self.reserve(slot, &message, &serde_json::to_vec(&transaction)?)?;
        Ok(Authorized { signature, transaction })
    }

    /// Reserve the key for the message of `spend` in the transaction `context` describes and sign
    /// it, after every check of the spend and the transaction ([`Spend::message`]). The unsigned
    /// transaction is stored beside the reservation.
    ///
    /// Signing the same message again returns the same signature. Any other message for a bound key
    /// is refused.
    ///
    /// The key is bound without the transaction being run: a spend whose transaction can never
    /// confirm uses the key up all the same.
    pub fn sign(
        &self,
        kit: &Kit<'_>,
        spend: &Spend<Ots>,
        context: &TxContext<'_>,
    ) -> Result<Signature> {
        let message = spend.message(kit, context)?;
        let slot = self.slot(message.public_key)?;
        self.check_successor(slot, message.next_public_key)?;
        self.check_order(slot)?;
        let key = self.key(slot, message.public_key)?;
        let unsigned = kit.build_unsigned(context).map_err(kaa_devkit_argent::Error::from)?.tx;
        self.reserve(slot, &message.sighash, &serde_json::to_vec(&unsigned)?)?;
        Ok(key.sign(&message.sighash))
    }

    /// The signature over `message` by the key with the message's public key, in two cases only:
    ///
    /// - the key is bound to exactly this message. Signing it again gives the same signature;
    /// - the key is free and [`Journal::authorize`] is building the transaction. One transaction
    ///   gets one message signed this way.
    pub fn sign_request(&self, message: &SigningRequest) -> Result<Signature> {
        let slot = self.slot(message.public_key)?;
        self.check_successor(slot, message.next_public_key)?;
        let hash = message.sighash;
        match self.binding(slot)? {
            Some(bound) if bound.message != hash => return Err(Error::Bound),
            // An earlier process may have died after writing the record and before syncing it.
            Some(_) => self.file.sync_all()?,
            None if !self.authorizing.get() => return Err(Error::Free),
            None => {}
        }
        // Two sigschemes that hold the same public key would have one key sign two messages.
        if self.released.borrow().as_ref().is_some_and(|(_, earlier, _)| *earlier != hash) {
            return Err(Error::OneMessage);
        }
        self.check_order(slot)?;
        let signature = self.key(slot, message.public_key)?.sign(&hash);
        if self.authorizing.get() {
            self.released.replace(Some((slot, hash, signature.clone())));
        }
        Ok(signature)
    }

    /// What a sigscheme that holds `now` holds after its key signs: the next public key of this
    /// chain. Refused for a public key this journal holds no key for, and for the last key of the
    /// chain, which has no next public key.
    pub fn next(&self, now: &Ots) -> Result<Ots> {
        Ok(Ots { public_key: self.next_public_key(now.public_key, None)? })
    }

    /// The next public key of a spend by the key with `public_key`: what the sigscheme holds
    /// afterwards.
    ///
    /// With no `replacement` that is the public key of the next key of this chain. The last key has
    /// no next key and needs a replacement: the head of a fresh journal for another chain, nonzero
    /// and not a public key of this journal. A replacement is refused for every other key.
    pub fn next_public_key(&self, public_key: Word, replacement: Option<Word>) -> Result<Word> {
        let slot = self.slot(public_key)?;
        match (self.following(slot), replacement) {
            (None, None) => Err(Error::NeedsReplacement),
            (None, Some(head)) => self.check_successor(slot, head).map(|()| head),
            (Some(_), Some(_)) => Err(Error::NoReplacement),
            (Some(next), None) => Ok(next),
        }
    }

    /// The transaction stored when the key for `public_key` was bound, or `None` if it is free: the
    /// executed one [`Journal::authorize`] returned, or the unsigned one [`Journal::sign`] signed.
    pub fn pending(&self, public_key: Word) -> Result<Option<Transaction>> {
        let slot = self.slot(public_key)?;
        let Some(binding) = self.binding(slot)? else {
            return Ok(None);
        };
        if binding.plan_len > Self::MAX_PLAN_LEN || binding.plan_offset < self.fixed_len() {
            return Err(Error::DamagedReference);
        }
        let mut stored = vec![0; binding.plan_len as usize + 32];
        let mut file = &self.file;
        file.seek(SeekFrom::Start(binding.plan_offset))?;
        file.read_exact(&mut stored).map_err(|_| Error::IncompleteTransaction)?;
        let (plan, tag) = stored.split_at(binding.plan_len as usize);
        if tag != Self::plan_tag(&self.master, slot, plan) {
            return Err(Error::DamagedTransaction);
        }
        Ok(Some(serde_json::from_slice(plan)?))
    }

    /// Report the slot for `public_key`, defaulting to the head.
    pub fn status(&self, public_key: Option<Word>) -> Result<SlotStatus> {
        let slot = self.slot(public_key.unwrap_or(self.head()))?;
        let (bound, terminal) = (self.binding(slot)?.is_some(), slot == self.slots());
        Ok(SlotStatus { slot, bound, terminal })
    }

    /// The head of the chain: the public key of the key that signs first.
    pub fn head(&self) -> Word {
        *self.public_keys.first().expect("a journal has at least one slot")
    }

    /// The number of keys the journal holds.
    pub fn slots(&self) -> u32 {
        self.public_keys.len() as u32
    }

    /// Read the header and the key table of an open journal file, and check both.
    fn read(mut file: File) -> Result<Self> {
        let mut magic = [0; Self::MAGIC.len()];
        file.read_exact(&mut magic)?;
        if magic != Self::MAGIC {
            return Err(Error::Unrecognized);
        }
        let mut count = [0; 4];
        file.read_exact(&mut count)?;
        let count = u32::from_le_bytes(count);
        if !(1..=Self::MAX_SLOTS).contains(&count) {
            return Err(Error::DamagedHeader);
        }
        // Stored transactions follow the fixed part, so the file may be longer.
        let fixed = Self::HEADER_LEN + u64::from(count) * (32 + Self::RECORD_LEN as u64);
        if file.metadata()?.len() < fixed {
            return Err(Error::Incomplete);
        }
        let mut master = Self::ZERO;
        let mut tag = Self::ZERO;
        let mut table = vec![0; count as usize * 32];
        file.read_exact(&mut master)?;
        file.read_exact(&mut tag)?;
        file.read_exact(&mut table)?;
        if tag != Self::table_tag(&master, count, &table) {
            return Err(Error::DamagedKeys);
        }
        Ok(Self::over(file, master, &table))
    }

    /// The journal over the locked `file`, which holds `master` and the key table `table`.
    fn over(file: File, master: Word, table: &[u8]) -> Self {
        Self {
            file,
            master,
            public_keys: table.as_chunks::<32>().0.to_vec(),
            authorizing: Cell::new(false),
            released: RefCell::new(None),
        }
    }

    /// The slot whose public key is `public_key`, or an error if the journal holds none.
    fn slot(&self, public_key: Word) -> Result<u32> {
        self.public_keys
            .iter()
            .position(|known| *known == public_key)
            .map(|index| index as u32 + 1)
            .ok_or(Error::NoKey)
    }

    /// The public key that follows the one of `slot` in the chain: that of the next slot. None
    /// follows the last.
    fn following(&self, slot: u32) -> Option<Word> {
        self.public_keys.get(slot as usize).copied()
    }

    /// Where the record of `slot` starts in the file.
    fn offset(&self, slot: u32) -> u64 {
        Self::HEADER_LEN
            + 32 * self.public_keys.len() as u64
            + u64::from(slot - 1) * Self::RECORD_LEN as u64
    }

    /// The length of the fixed part of the file: the header, the key table and the records. Stored
    /// transactions follow.
    fn fixed_len(&self) -> u64 {
        self.offset(self.slots() + 1)
    }

    /// What `slot` is bound to, or `None` if it is free: its record, checked against its tag.
    fn binding(&self, slot: u32) -> Result<Option<Binding>> {
        let mut file = &self.file;
        file.seek(SeekFrom::Start(self.offset(slot)))?;
        let mut stored = [0; Self::RECORD_LEN];
        file.read_exact(&mut stored)?;
        let binding = match stored[0] {
            0 => None,
            1 => {
                let at = 1 + Self::MESSAGE_LEN;
                let damaged = |_| Error::DamagedSlot;
                let (offset, len) = (&stored[at..at + 8], &stored[at + 8..at + 12]);
                Some(Binding {
                    message: stored[1..at].try_into().map_err(damaged)?,
                    plan_offset: u64::from_le_bytes(offset.try_into().map_err(damaged)?),
                    plan_len: u32::from_le_bytes(len.try_into().map_err(damaged)?),
                })
            }
            _ => return Err(Error::DamagedSlot),
        };
        // Recomputing the whole record also rejects a free slot with stray bytes.
        if stored != Self::record(&self.master, slot, binding.as_ref()) {
            return Err(Error::DamagedSlot);
        }
        Ok(binding)
    }

    /// Bind `slot` to `message` durably and store `plan`, its transaction, or confirm that the slot
    /// is already bound to exactly that message. Refused if it is bound to another message. Returns
    /// only after the binding is synced.
    fn reserve(&self, slot: u32, message: &Word, plan: &[u8]) -> Result<()> {
        let mut file = &self.file;
        match self.binding(slot)? {
            Some(bound) if bound.message != *message => return Err(Error::Bound),
            Some(_) => {}
            None => {
                let plan_len = u32::try_from(plan.len())
                    .ok()
                    .filter(|len| *len <= Self::MAX_PLAN_LEN)
                    .ok_or(Error::TransactionTooLarge)?;
                // The stored transaction goes to the end of the file first. A crash here leaves
                // unreferenced bytes and a free slot.
                let plan_offset = file.seek(SeekFrom::End(0))?.max(self.fixed_len());
                file.seek(SeekFrom::Start(plan_offset))?;
                file.write_all(plan)?;
                file.write_all(&Self::plan_tag(&self.master, slot, plan))?;
                file.sync_all()?;
                let binding = Binding { message: *message, plan_offset, plan_len };
                file.seek(SeekFrom::Start(self.offset(slot)))?;
                file.write_all(&Self::record(&self.master, slot, Some(&binding)))?;
            }
        }
        // An earlier process may have died after writing and before syncing. Make even a matching
        // record durable before any secret is exposed.
        file.sync_all()?;
        Ok(())
    }

    /// Refuses every successor but the one the key of `slot` may sign: the next public key of its
    /// own chain, or for the last key a nonzero public key this journal has never held.
    fn check_successor(&self, slot: u32, next_public_key: Word) -> Result<()> {
        match self.following(slot) {
            Some(following) if next_public_key != following => Err(Error::NotNextKey),
            // Reinstalling one of this journal's public keys would ask a key to sign twice.
            None if next_public_key == Self::ZERO
                || self.public_keys.contains(&next_public_key) =>
            {
                Err(Error::ReplacementNotNew)
            }
            _ => Ok(()),
        }
    }

    /// Whether the key before `slot` has signed.
    fn check_order(&self, slot: u32) -> Result<()> {
        if slot > 1 && self.binding(slot - 1)?.is_none() {
            return Err(Error::OutOfOrder);
        }
        Ok(())
    }

    /// The key of `slot`, refused unless `public_key` is its public key.
    fn key(&self, slot: u32, public_key: Word) -> Result<SigningKey> {
        let key = Self::slot_key(&self.master, slot);
        if key.public_key() != public_key {
            return Err(Error::KeyMismatch);
        }
        Ok(key)
    }

    /// The keyed tag over the stored transaction `plan` of slot `slot`.
    fn plan_tag(master: &Word, slot: u32, plan: &[u8]) -> Word {
        SigningKey::keyed_hash(master, &[Self::PLAN_DOMAIN, &slot.to_le_bytes(), plan])
    }

    /// The one-time key of slot `slot`.
    fn slot_key(master: &Word, slot: u32) -> SigningKey {
        SigningKey::from_seed(SigningKey::keyed_hash(
            master,
            &[Self::SLOT_DOMAIN, &slot.to_le_bytes()],
        ))
    }

    /// The keyed tag over a key table of `count` public keys.
    fn table_tag(master: &Word, count: u32, table: &[u8]) -> Word {
        let count = count.to_le_bytes();
        SigningKey::keyed_hash(master, &[Self::TABLE_DOMAIN, Self::MAGIC, &count, table])
    }

    /// The record of slot `slot`, free or bound, with its keyed tag.
    fn record(master: &Word, slot: u32, binding: Option<&Binding>) -> [u8; Self::RECORD_LEN] {
        let mut out = [0; Self::RECORD_LEN];
        if let Some(binding) = binding {
            out[0] = 1;
            out[1..1 + Self::MESSAGE_LEN].copy_from_slice(&binding.message);
            let at = 1 + Self::MESSAGE_LEN;
            out[at..at + 8].copy_from_slice(&binding.plan_offset.to_le_bytes());
            out[at + 8..at + 12].copy_from_slice(&binding.plan_len.to_le_bytes());
        }
        let body = &out[..Self::RECORD_BODY];
        let tag = SigningKey::keyed_hash(master, &[Self::RECORD_DOMAIN, &slot.to_le_bytes(), body]);
        out[Self::RECORD_BODY..].copy_from_slice(&tag);
        out
    }

    /// The most keys a journal holds.
    pub const MAX_SLOTS: u32 = 4096;

    /// What the file starts with: the crate's name and the version of its format.
    const MAGIC: &[u8] = b"kaa-examples-sigscheme-ots-wallet/v1/journal";
    // Every derivation is keyed BLAKE3 under the file's master, with a domain that carries the
    // crate's full name and the version of the format. The slot domain also takes the slot number,
    // so no two keys of a chain, no two versions and no two crates share a seed.
    /// The domain of a slot's key seed.
    const SLOT_DOMAIN: &[u8] = b"kaa-examples-sigscheme-ots-wallet/v1/journal/slot";
    /// The domain of the key table's tag.
    const TABLE_DOMAIN: &[u8] = b"kaa-examples-sigscheme-ots-wallet/v1/journal/table";
    /// The domain of a record's tag.
    const RECORD_DOMAIN: &[u8] = b"kaa-examples-sigscheme-ots-wallet/v1/journal/record";
    /// The domain of a stored transaction's tag.
    const PLAN_DOMAIN: &[u8] = b"kaa-examples-sigscheme-ots-wallet/v1/journal/plan";
    /// The length of the header: magic, slot count, master, key table tag.
    const HEADER_LEN: u64 = Self::MAGIC.len() as u64 + 4 + 32 + 32;
    /// The length of the message a record holds: a signing hash.
    const MESSAGE_LEN: usize = 32;
    /// The length of a record's body: free or bound, the signed message, where its stored
    /// transaction starts and how long it is.
    const RECORD_BODY: usize = 1 + Self::MESSAGE_LEN + 8 + 4;
    /// The length of a record: its body and the keyed tag over it.
    const RECORD_LEN: usize = Self::RECORD_BODY + 32;
    /// The zero word, which is no public key.
    const ZERO: Word = [0; 32];

    // Stored transactions are public: the bound only stops a damaged length field from causing a
    // huge allocation.
    /// The most bytes of a stored transaction.
    const MAX_PLAN_LEN: u32 = 1 << 20;
}

/// The journal signs a spend of the sigscheme: [`Journal::sign_request`].
impl Signer for Journal {
    fn sign(&self, request: &SigningRequest) -> kaa_devkit_argent::Result<Signature> {
        Ok(self.sign_request(request)?)
    }
}

/// The public part only: the master and what derives from it stay out.
impl std::fmt::Debug for Journal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Journal").field("slots", &self.public_keys.len()).finish_non_exhaustive()
    }
}
