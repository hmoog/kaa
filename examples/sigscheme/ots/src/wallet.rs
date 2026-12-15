//! A local signing journal for one chain of one-time keys.
//!
//! A covenant lets an output be spent once, but nothing on chain stops its key from signing two
//! different transactions before either confirms. Two signatures under one key can expose enough
//! chain values to forge a third. This file is the only thing that prevents it, so every rule here
//! fails closed.
//!
//! The design is kaspa-ots-chain's `chain-wallet`: one exclusively locked file, a guard table and
//! one preallocated record per key, a keyed tag over each, and a synced reservation before a
//! signature leaves the process. Two things differ. The record holds the exact signed message and
//! points at the stored transaction, so an interrupted payment can be sent again. And
//! [`Wallet::authorize`] runs the transaction in the script engine before it binds the key.
//!
//! A spend signs while its transaction is built, through the signing function it was appended with
//! ([`kaa_devkit_argent::Spend::append`]). The journal's is [`Wallet::signer`]. It signs with a key
//! bound to exactly the message it is given, and with a free key only while [`Wallet::authorize`]
//! builds the transaction.
//!
//! One file is one chain, and a chain belongs to one sigscheme. The journal does not know which one
//! that is. It signs for whichever spend presents its next guard, so give a chain's head to one
//! sigscheme only.
//!
//! # What is guaranteed
//!
//! On one local filesystem that honors file locks and durable writes, with one copy of the file:
//!
//! * One message per key. A signature is returned only after a record that binds its key to the
//!   exact message has been written and `sync_all` has returned. A bound key never signs another
//!   message. Asking again for the same message returns the identical signature. No function frees
//!   a record.
//! * No key for a transaction that did not run. [`Wallet::authorize`] builds the transaction, in
//!   which the spend checks itself and the transaction and the key signs in memory, and runs the
//!   complete transaction in the script engine under its committed budgets, the mass limits and the
//!   default relay fee floor. Only then is the key bound and the signature returned. A spend that
//!   fails any of that leaves the key free, and the signature made for it is dropped without
//!   leaving the process.
//! * Chain order. A key signs only after the key before it has signed. The guard a key opens comes
//!   to exist on chain through its predecessor's signature alone, so a request that skips ahead
//!   describes a sigscheme that cannot be live.
//! * Fail closed. A record that does not verify under the file's keyed tag never signs again,
//!   whatever it held. A damaged header or guard table refuses to open.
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
//! * Only the last key of a chain can install the head of another chain: the sigscheme's script
//!   takes a foreign guard from no other key. The journal checks that the replacement is nonzero
//!   and not a guard of its own. It cannot check that a fresh journal for it exists, is unused and
//!   is yours. A wrong replacement freezes the sigscheme.
//! * A crash while a record is being written can leave that slot damaged. No signature was released
//!   for it, and none ever will be. If it was the next key, the sigscheme's guard waits for a key
//!   that never signs, and no later key fits that guard: the chain stops.
//! * A stopped chain freezes an account that names this sigscheme directly: nothing else can spend
//!   the account. An account that names a recovery policy (kaa-examples-policy-recovery) with this
//!   sigscheme for its spend path has a second way: whatever that policy names for its recovery
//!   path replaces this one, and the account and its address stay.

use std::{
    cell::{Cell, RefCell},
    fs::{File, OpenOptions, TryLockError},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

use argent_runtime::TxContext;
use kaa_devkit_argent::Kit;
use kaa_devkit_wallet::{Result, Word};
use kaspa_consensus_core::tx::Transaction;

use crate::{
    SpendMessage,
    message::MessageBytes,
    one_time_signature::{Signature, SigningKey},
    spend::Spend,
};

mod authorized;
mod binding;
mod slot_status;

pub use authorized::Authorized;
use binding::Binding;
pub use slot_status::SlotStatus;

/// The signing journal of one chain of one-time keys: one exclusively locked file.
pub struct Wallet {
    /// The journal file, locked by this process.
    file: File,
    /// The secret every key and tag of the file derives from.
    master: Word,
    /// The guard of each slot, slot 1 first.
    guards: Vec<Word>,
    /// Whether [`Wallet::authorize`] is building a transaction. Only then does a free key sign.
    authorizing: Cell<bool>,
    /// The slot, the message and the signature a key gave while [`Wallet::authorize`] built its
    /// transaction. The slot is bound to the message once that transaction has run.
    released: RefCell<Option<(u32, MessageBytes, Signature)>>,
}

/// The public part only: the master and what derives from it stay out.
impl std::fmt::Debug for Wallet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Wallet").field("slots", &self.guards.len()).finish_non_exhaustive()
    }
}

impl Wallet {
    /// The file starts with the crate's name and the version of its format. A file of any other
    /// format is not read.
    const MAGIC: &[u8] = b"kaa-examples-sigscheme-ots/v1/wallet";
    // Every derivation is keyed BLAKE3 under the file's master, with a domain that carries the
    // crate's full name and the version of the format. The slot domain also takes the slot number,
    // so no two keys of a chain, no two versions and no two crates share a seed.
    /// The domain of a slot's key seed.
    const SLOT_DOMAIN: &[u8] = b"kaa-examples-sigscheme-ots/v1/wallet/slot";
    /// The domain of the guard table's tag.
    const TABLE_DOMAIN: &[u8] = b"kaa-examples-sigscheme-ots/v1/wallet/table";
    /// The domain of a record's tag.
    const RECORD_DOMAIN: &[u8] = b"kaa-examples-sigscheme-ots/v1/wallet/record";
    /// The domain of a stored transaction's tag.
    const PLAN_DOMAIN: &[u8] = b"kaa-examples-sigscheme-ots/v1/wallet/plan";
    /// Magic, slot count, master, guard table tag.
    const HEADER_LEN: u64 = Self::MAGIC.len() as u64 + 4 + 32 + 32;
    /// Free or bound, the signed message, where its stored transaction starts and how long it is.
    const RECORD_BODY: usize = 1 + SpendMessage::LEN + 8 + 4;
    /// A record: its body and the keyed tag over it.
    const RECORD_LEN: usize = Self::RECORD_BODY + 32;
    /// The zero guard, which the chain's last key commits to as its predecessor.
    const ZERO: Word = [0; 32];
    /// The most keys a wallet holds.
    pub const MAX_SLOTS: u32 = 4096;
    /// Stored transactions are public. This bound only stops a damaged length field from causing a
    /// huge allocation.
    const MAX_PLAN_LEN: u32 = 1 << 20;

    /// The refusal of a second message for a bound slot.
    const BOUND: &str = "slot already bound to a different message";
    /// The refusal of a replacement guard that is zero or one of the wallet's own.
    const NOT_NEW: &str = "a replacement must be nonzero and new to this wallet";

    /// Create a wallet with a fresh random master and `slots` one-time keys. Refuses to overwrite
    /// an existing file.
    pub fn create(path: &Path, slots: u32) -> Result<Self> {
        let mut master = Self::ZERO;
        getrandom::getrandom(&mut master)
            .map_err(|error| format!("operating system random source: {error}"))?;
        Self::create_with_master(path, slots, master)
    }

    /// Create a wallet from a caller-supplied master. For reproducible demos and tests only: a
    /// master known to anyone else protects nothing.
    pub fn create_with_master(path: &Path, slots: u32, master: Word) -> Result<Self> {
        if !(1..=Self::MAX_SLOTS).contains(&slots) {
            return Err(format!("slot count must be between 1 and {}", Self::MAX_SLOTS).into());
        }
        // kaspa-ots-chain's chain: the last key commits to a zero predecessor, every other key to
        // the guard that follows it.
        let mut table = Vec::with_capacity(slots as usize * 32);
        let mut guard = Self::ZERO;
        for slot in 1..=slots {
            guard = SigningKey::link(guard, Self::slot_key(&master, slot).public_key());
            table.extend_from_slice(&guard);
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
        let guards = table.as_chunks::<32>().0.to_vec();
        Ok(Self {
            file,
            master,
            guards,
            authorizing: Cell::new(false),
            released: RefCell::new(None),
        })
    }

    /// Open and exclusively lock a wallet, waiting for another signer to finish. The lock is held
    /// until the value is dropped, across every read, reservation and signature.
    pub fn open(path: &Path) -> Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        file.lock()?;
        Self::read(file)
    }

    /// As [`Wallet::open`], but refuse at once while another signer holds the file.
    pub fn try_open(path: &Path) -> Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        match file.try_lock() {
            Ok(()) => Self::read(file),
            Err(TryLockError::WouldBlock) => Err("wallet is locked by another signer".into()),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }

    /// Read the header and the guard table of an open wallet file, and check both.
    fn read(mut file: File) -> Result<Self> {
        let mut magic = [0; Self::MAGIC.len()];
        file.read_exact(&mut magic)?;
        if magic != Self::MAGIC {
            return Err("unrecognized wallet file".into());
        }
        let mut count = [0; 4];
        file.read_exact(&mut count)?;
        let count = u32::from_le_bytes(count);
        if !(1..=Self::MAX_SLOTS).contains(&count) {
            return Err("damaged wallet header".into());
        }
        // Stored transactions follow the fixed part, so the file may be longer.
        let fixed = Self::HEADER_LEN + u64::from(count) * (32 + Self::RECORD_LEN as u64);
        if file.metadata()?.len() < fixed {
            return Err("incomplete or damaged wallet".into());
        }
        let mut master = Self::ZERO;
        let mut tag = Self::ZERO;
        let mut table = vec![0; count as usize * 32];
        file.read_exact(&mut master)?;
        file.read_exact(&mut tag)?;
        file.read_exact(&mut table)?;
        if tag != Self::table_tag(&master, count, &table) {
            return Err("damaged wallet guard table".into());
        }
        let guards = table.as_chunks::<32>().0.to_vec();
        Ok(Self {
            file,
            master,
            guards,
            authorizing: Cell::new(false),
            released: RefCell::new(None),
        })
    }

    /// The guard to open a sigscheme with, or to install at another chain's last key.
    pub fn head(&self) -> Word {
        *self.guards.last().expect("a wallet has at least one slot")
    }

    /// The number of keys the wallet holds.
    pub fn slots(&self) -> u32 {
        self.guards.len() as u32
    }

    /// The slot whose guard is `guard`.
    fn slot(&self, guard: Word) -> Result<u32> {
        self.guards
            .iter()
            .position(|known| *known == guard)
            .map(|index| index as u32 + 1)
            .ok_or_else(|| "this wallet holds no key for the current guard".into())
    }

    /// The guard the key of `slot` links to: that of the slot below, zero for slot 1.
    fn predecessor(&self, slot: u32) -> Word {
        if slot == 1 { Self::ZERO } else { self.guards[slot as usize - 2] }
    }

    /// Where the record of `slot` starts in the file.
    fn offset(&self, slot: u32) -> u64 {
        Self::HEADER_LEN
            + 32 * self.guards.len() as u64
            + u64::from(slot - 1) * Self::RECORD_LEN as u64
    }

    /// The length of the fixed part of the file: the header, the guard table and the records.
    /// Stored transactions follow.
    fn fixed_len(&self) -> u64 {
        self.offset(self.slots() + 1)
    }

    /// What `slot` is bound to, read from its record and checked against its tag.
    fn binding(&self, slot: u32) -> Result<Option<Binding>> {
        let mut file = &self.file;
        file.seek(SeekFrom::Start(self.offset(slot)))?;
        let mut stored = [0; Self::RECORD_LEN];
        file.read_exact(&mut stored)?;
        let damaged = || -> Box<dyn std::error::Error> {
            "damaged reservation; this slot cannot sign".into()
        };
        let binding = match stored[0] {
            0 => None,
            1 => {
                let at = 1 + SpendMessage::LEN;
                Some(Binding {
                    message: stored[1..at].try_into()?,
                    plan_offset: u64::from_le_bytes(stored[at..at + 8].try_into()?),
                    plan_len: u32::from_le_bytes(stored[at + 8..at + 12].try_into()?),
                })
            }
            _ => return Err(damaged()),
        };
        // Recomputing the whole record also rejects a free slot with stray bytes.
        if stored != Self::record(&self.master, slot, binding.as_ref()) {
            return Err(damaged());
        }
        Ok(binding)
    }

    /// Bind `slot` to `message` durably, or confirm it is already bound to exactly that message.
    /// Returns only after the binding is synced.
    fn reserve(&self, slot: u32, message: &MessageBytes, plan: &[u8]) -> Result<()> {
        let mut file = &self.file;
        match self.binding(slot)? {
            Some(bound) if bound.message != *message => return Err(Self::BOUND.into()),
            Some(_) => {}
            None => {
                let plan_len = u32::try_from(plan.len())
                    .ok()
                    .filter(|len| *len <= Self::MAX_PLAN_LEN)
                    .ok_or("stored transaction too large")?;
                // The stored transaction goes to the end of the file first. A crash here leaves
                // unreferenced bytes and a free slot.
                let plan_offset = file.seek(SeekFrom::End(0))?.max(self.fixed_len());
                file.seek(SeekFrom::Start(plan_offset))?;
                file.write_all(plan)?;
                file.write_all(&Self::keyed(
                    &self.master,
                    Self::PLAN_DOMAIN,
                    &[&slot.to_le_bytes(), plan],
                ))?;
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

    /// Report the slot for `guard`, defaulting to the head.
    pub fn status(&self, guard: Option<Word>) -> Result<SlotStatus> {
        let slot = self.slot(guard.unwrap_or(self.head()))?;
        Ok(SlotStatus { slot, bound: self.binding(slot)?.is_some(), terminal: slot == 1 })
    }

    /// The `previous` word of a spend by the key that opens `guard`: the guard the sigscheme holds
    /// afterwards.
    ///
    /// With no `replacement` that is the commitment to the next key of this chain. The last key has
    /// no next key and needs a replacement: the head of a fresh wallet for another chain. No other
    /// key can install one, because the sigscheme's script accepts a guard from outside the chain
    /// from the last key only.
    pub fn previous(&self, guard: Word, replacement: Option<Word>) -> Result<Word> {
        match (self.slot(guard)?, replacement) {
            (1, None) => Err("the last key of a chain must install a replacement".into()),
            (1, Some(head)) if head == Self::ZERO || self.guards.contains(&head) => {
                Err(Self::NOT_NEW.into())
            }
            (1, Some(head)) => Ok(head),
            (_, Some(_)) => Err("only the last key of a chain can install a replacement".into()),
            (slot, None) => Ok(self.predecessor(slot)),
        }
    }

    /// The only successor a key may sign: the next guard of its own chain, or for the last key a
    /// guard this wallet has never held. Reinstalling one of this wallet's guards would ask a key
    /// to sign twice.
    fn check_successor(&self, slot: u32, previous: Word) -> Result<()> {
        if slot == 1 {
            if previous == Self::ZERO || self.guards.contains(&previous) {
                return Err(Self::NOT_NEW.into());
            }
        } else if previous != self.predecessor(slot) {
            return Err(
                "successor is not this chain's next guard; only the last key can install another"
                    .into(),
            );
        }
        Ok(())
    }

    /// Whether the key before `slot` has signed. Until it has, no sigscheme can hold the guard that
    /// `slot` opens.
    fn check_order(&self, slot: u32) -> Result<()> {
        if slot < self.slots() && self.binding(slot + 1)?.is_none() {
            return Err("an earlier key of this chain has not signed yet".into());
        }
        Ok(())
    }

    /// The key of `slot`, checked against `guard`, the guard it opens.
    fn key(&self, slot: u32, guard: Word) -> Result<SigningKey> {
        let key = Self::slot_key(&self.master, slot);
        if SigningKey::link(self.predecessor(slot), key.public_key()) != guard {
            return Err("signing implementation does not match this wallet's guard".into());
        }
        Ok(key)
    }

    /// The refusal of a free key outside [`Wallet::authorize`].
    const FREE: &str =
        "the key is not bound to this message: Wallet::authorize runs the transaction and binds it";
    /// The refusal of a second message in one transaction.
    const ONE_MESSAGE: &str = "the journal signs one message in a transaction";

    /// The journal's signing function, for [`kaa_devkit_argent::Spend::append`]. It signs `message`
    /// with the key that opens the message's guard, in two cases only:
    ///
    /// - the key is bound to exactly this message. Signing it again gives the same signature;
    /// - the key is free and [`Wallet::authorize`] is building the transaction. The signature then
    ///   stays in that transaction, which the journal hands out once it has run and the key is
    ///   bound. One transaction gets one message signed this way.
    ///
    /// So building a context outside [`Wallet::authorize`] releases no signature of a free key.
    pub fn signer(&self) -> impl Fn(&SpendMessage) -> Result<Signature> + '_ {
        move |message| {
            let slot = self.slot(message.guard)?;
            self.check_successor(slot, message.previous)?;
            let bytes = message.bytes()?;
            match self.binding(slot)? {
                Some(bound) if bound.message != bytes => return Err(Self::BOUND.into()),
                None if !self.authorizing.get() => return Err(Self::FREE.into()),
                _ => {}
            }
            // Two sigschemes that hold the same guard would have one key sign two messages.
            if self.released.borrow().as_ref().is_some_and(|(_, earlier, _)| *earlier != bytes) {
                return Err(Self::ONE_MESSAGE.into());
            }
            self.check_order(slot)?;
            let signature = self.key(slot, message.guard)?.sign(&bytes);
            if self.authorizing.get() {
                self.released.replace(Some((slot, bytes, signature.clone())));
            }
            Ok(signature)
        }
    }

    /// Reserve the key for the message of `spend` in the transaction `context` describes and sign
    /// it, after every check of the spend and the transaction ([`Spend::message`]). The unsigned
    /// transaction is stored beside the reservation and returned by [`Wallet::pending`]. Building
    /// `context` afterwards signs the same message again, through [`Wallet::signer`].
    ///
    /// Signing the same message again returns the same signature. Any other message for a bound key
    /// is refused.
    ///
    /// This binds a key without running the transaction. A spend whose transaction can never
    /// confirm uses the key up all the same. Prefer [`Wallet::authorize`].
    ///
    /// The journal signs a spend in a transaction and no bare message: a message carries the
    /// signing hash of a transaction the journal cannot see, and so could cover an account the
    /// caller did not name.
    pub fn sign(&self, kit: &Kit<'_>, spend: &Spend, context: &TxContext<'_>) -> Result<Signature> {
        let message = spend.message(kit, context)?;
        let slot = self.slot(message.guard)?;
        self.check_successor(slot, message.previous)?;
        let bytes = message.bytes()?;
        self.check_order(slot)?;
        let key = self.key(slot, message.guard)?;
        let unsigned = kit.build_unsigned(context)?.tx;
        self.reserve(slot, &bytes, &serde_json::to_vec(&unsigned)?)?;
        Ok(key.sign(&bytes))
    }

    /// Build the transaction `context` describes, in which a spend signs through
    /// [`Wallet::signer`], and return it executed. It is stored beside the reservation and returned
    /// by [`Wallet::pending`].
    ///
    /// The spend checks itself and the transaction, and the key signs in memory. The complete
    /// transaction is then run through the script engine, its mass limits and the default relay fee
    /// floor. Only then is the key bound and the transaction returned. A spend that could never
    /// confirm for a reason visible here leaves the key free.
    pub fn authorize(&self, kit: &Kit<'_>, context: &TxContext<'_>) -> Result<Authorized> {
        /// Ends the building of a transaction, however it ends.
        struct Building<'a>(&'a Cell<bool>);
        impl Drop for Building<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }

        self.released.replace(None);
        let proven = {
            self.authorizing.set(true);
            let _building = Building(&self.authorizing);
            kit.prove(context)
        };
        // Whatever was signed for a transaction that did not run is dropped here.
        let released = self.released.take();
        let transaction = proven?;
        let (slot, bytes, signature) =
            released.ok_or("no spend of the transaction signs through this journal")?;
        self.reserve(slot, &bytes, &serde_json::to_vec(&transaction)?)?;
        Ok(Authorized { signature, transaction })
    }

    /// The transaction stored when the key for `guard` was bound, if it is bound: the executed one
    /// [`Wallet::authorize`] returned, or the unsigned one [`Wallet::sign`] signed. Use it to send
    /// an interrupted payment again.
    pub fn pending(&self, guard: Word) -> Result<Option<Transaction>> {
        let slot = self.slot(guard)?;
        let Some(binding) = self.binding(slot)? else {
            return Ok(None);
        };
        if binding.plan_len > Self::MAX_PLAN_LEN || binding.plan_offset < self.fixed_len() {
            return Err("damaged reference to a stored transaction".into());
        }
        let mut stored = vec![0; binding.plan_len as usize + 32];
        let mut file = &self.file;
        file.seek(SeekFrom::Start(binding.plan_offset))?;
        file.read_exact(&mut stored).map_err(|_| "stored transaction is incomplete")?;
        let (plan, tag) = stored.split_at(binding.plan_len as usize);
        if tag != Self::keyed(&self.master, Self::PLAN_DOMAIN, &[&slot.to_le_bytes(), plan]) {
            return Err("stored transaction is damaged; build it again to retry".into());
        }
        Ok(Some(serde_json::from_slice(plan)?))
    }

    /// Keyed BLAKE3 under `master` of `domain`, then `parts`.
    fn keyed(master: &Word, domain: &[u8], parts: &[&[u8]]) -> Word {
        let mut hasher = blake3::Hasher::new_keyed(master);
        hasher.update(domain);
        for part in parts {
            hasher.update(part);
        }
        *hasher.finalize().as_bytes()
    }

    /// The one-time key of slot `slot`.
    fn slot_key(master: &Word, slot: u32) -> SigningKey {
        SigningKey::from_seed(Self::keyed(master, Self::SLOT_DOMAIN, &[&slot.to_le_bytes()]))
    }

    /// The keyed tag over a guard table of `count` guards.
    fn table_tag(master: &Word, count: u32, table: &[u8]) -> Word {
        Self::keyed(master, Self::TABLE_DOMAIN, &[Self::MAGIC, &count.to_le_bytes(), table])
    }

    /// The record of slot `slot`, free or bound, with its keyed tag.
    fn record(master: &Word, slot: u32, binding: Option<&Binding>) -> [u8; Self::RECORD_LEN] {
        let mut out = [0; Self::RECORD_LEN];
        if let Some(binding) = binding {
            out[0] = 1;
            out[1..1 + SpendMessage::LEN].copy_from_slice(&binding.message);
            let at = 1 + SpendMessage::LEN;
            out[at..at + 8].copy_from_slice(&binding.plan_offset.to_le_bytes());
            out[at + 8..at + 12].copy_from_slice(&binding.plan_len.to_le_bytes());
        }
        let tag = Self::keyed(
            master,
            Self::RECORD_DOMAIN,
            &[&slot.to_le_bytes(), &out[..Self::RECORD_BODY]],
        );
        out[Self::RECORD_BODY..].copy_from_slice(&tag);
        out
    }
}
