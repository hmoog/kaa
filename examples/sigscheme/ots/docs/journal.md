# The signing journal

The journal, `Journal` in [`wallet/src/journal.rs`](../wallet/src/journal.rs), makes each
one-time key sign one message, which no script can
([a key signs once](../README.md#a-key-signs-once)). It is a local file,
and everything it guarantees is local.

One file holds one key chain, and a key chain belongs to one sigscheme.
The journal does not know which one: it signs for whichever spend
presents its next public key. Give a chain's head to one sigscheme only.

The journal is one exclusively locked file with one preallocated record
per key and a keyed tag over every record. It writes and syncs a
reservation before a signature leaves the process. A record holds the
exact signed message and points at the stored transaction, and
`Journal::authorize` runs the transaction before it binds the key.

## What it guarantees

On one local filesystem that honors file locks and durable writes, with
exactly one copy of the file:

- **One message per key.** A key's signature is released for one message
  at most, and only after a record that binds the key to that exact
  message, the signing hash of a transaction, has been written and
  synced. Asking again for the same message returns the same signature.
- **Never unreserved.** No function frees a record. A key bound to a
  transaction that never confirms is used up.
- **No key for a transaction that does not run.** `Journal::authorize`
  has the spend check the transaction, signs in memory, and runs the
  whole signed transaction in the script engine, under its committed
  budgets, the mass limits and the default relay fee floor. Only then
  does it bind the key. A transaction that fails leaves the key free,
  and its signature never leaves the process.
- **Nothing beside the spend.** The journal signs for a spend in the
  spend's own transaction, which holds the spend and no other input,
  with lock time zero. An input of somebody else's, an ordinary coin
  that pays the fee say, could be spent elsewhere first, and the key
  would stay bound to a transaction that can never confirm.
- **No free key outside that run.** Asked for a signature over a bare
  message (`Journal::sign_request`), the journal signs only with a key
  that is bound to exactly that message, which gives the signature it
  released before.
- **Chain order.** A key signs only after the key before it has signed,
  and only a spend that leaves the sigscheme holding the chain's next
  public key. This is the journal's rule alone: the sigscheme's script takes
  whatever public key a key signs.
- **Fail closed.** A record whose tag does not verify never signs again.
  A damaged header or key table refuses to open.
- **Resumable.** The transaction is stored beside the reservation,
  complete with its signature. After a crash `Journal::pending` returns
  it, and authorizing the same transaction again returns the same
  signature.

## What it does not

> **Never restore an older copy or snapshot of a journal, and never run
> two writable copies of one.** A copy taken before a signature has no
> record of it and signs another message with the same key. A local file
> cannot detect either.

- A local file journal does not solve filesystem rollback, virtual
  machine snapshots or synchronization across devices.
- The file holds the master secret unencrypted, and every key derives
  from it. On Unix the file is created with mode 0600. Encrypt and
  restrict it at the storage layer, and never put a journal, its master
  or a key into a log or a committed file. The library itself writes no
  secret into errors, `Debug` output or stored transactions.
- It does not talk to a node. The engine runs on the UTXO entries the
  caller supplies, so the journal cannot know that an input exists or is
  unspent. Give it only inputs that are final: a payment received that is
  reorganized away, or double-spent by its sender, takes the signed spend
  with it.
- Nobody can raise the fee of a signed transaction: the same payment with
  a higher fee is another message. `authorize` requires the default relay
  fee floor, which does not promise a confirmation.
- A crash while a record is being written can leave that key's record
  damaged. No signature was released for it, and none will be, so the
  chain stops there.

## Using it

```rust
let journal = Journal::create(path, 64)?;                  // 64 one-time keys from a fresh random master
let state = Ots { public_key: journal.head() };                // open the sigscheme holding this public key

let spend = Spend::new(&account, &sigscheme, journal.next(&sigscheme.state)?)
    .coins(coins)
    .outputs(vec![payee])
    .fee(fee);                                             // what is left comes back at the address
let authorized = journal.authorize(&spend)?;               // signs, runs, binds one key
```

| Function | What it does |
| --- | --- |
| `Journal::create(path, slots)` | A new journal with a fresh random master and between 1 and 4,096 keys. Refuses to overwrite a file. |
| `Journal::open(path)`, `Journal::try_open(path)` | Open and lock the file exclusively. `open` waits for another signer, `try_open` refuses at once. The lock holds until the value is dropped. |
| `Journal::head()` | The first public key: to open a sigscheme with, or for another chain's last key to install. |
| `Journal::next(now)` | What a sigscheme holding `now` holds after its key signs: the next public key of the chain. Refused for the last key, which installs a replacement through `next_public_key`. |
| `Journal::next_public_key(public_key, replacement)` | The public key that follows `public_key` in the chain: what the spend by the key with `public_key` installs. |
| `Journal::sign_request(message)` | The signature over a message its key is bound to: the one the journal released for it. The journal is the key of the sigscheme (`SigScheme::sign`), and as that it signs with no free key. |
| `Journal::authorize(spend)` | Have the spend check its own transaction, the spend and nothing beside it, sign in memory, run the signed transaction, bind the key, return the transaction. The way to sign. |
| `Journal::sign(spend)` | Check the spend and its own transaction and bind the key without running the transaction. A transaction that can never confirm uses the key up all the same. Asked again for the same transaction, it gives the same signature. |
| `Journal::pending(public_key)` | The stored transaction of a bound key, to send an interrupted payment again. |
| `Journal::status(public_key)` | Where a public key, or with `None` the head, sits in the chain, and whether its key is bound. |

`Journal::create_with_master` takes the master from the caller, for
reproducible demos and tests. A master anyone else knows protects
nothing.

Both `authorize` and `sign` take the spend, never a
bare message: a message carries the signing hash of a transaction the
journal cannot see, and so could cover an account the caller did not
name. `sign_request` takes a bare message, and so it signs with no free
key: only with a key that is bound to exactly that message.

### The last key

The last key has no key after it. Its spend installs the head of
another chain:

```rust
let fresh = Journal::create(next_path, 64)?;
let next_public_key = journal.next_public_key(sigscheme.state.public_key, Some(fresh.head()))?;
```

The journal refuses a replacement from any other key, a zero head and a
head of its own chain. It cannot check that a journal for the head
exists, is unused and is yours. A wrong head freezes the sigscheme.

### Moving the account

`Spend::change_controller` points the account at another controller. The
journal signs such a spend like any other and binds one key to it. Where
the account names this sigscheme directly, nothing else has a say. The
library refuses zero and the account's own ID as the next controller.
It cannot check that the controller named is live, is what it is taken
for, or is yours. Afterwards the journal refuses to sign for that account
and uses no key for it.

### Spends behind policies

A spend can carry the policies between the account and the sigscheme in
its `path`. `authorize` runs every input, the policies included, before
it binds the key, so a path that does not lead to this sigscheme costs no
key. `sign` runs no script: a key it binds to a transaction that a
policy refuses is used up. A spend that changes a policy, a repair,
carries that policy in its path (`Policy::changed`), and a wallet that
builds one shows which policies change and into what.

## File layout

The file starts with the crate's name and the version of its format,
`kaa-examples-sigscheme-ots-wallet/v1/journal`, 44 bytes of ASCII. Integers are
little-endian.

| Part | Bytes | Content |
| --- | ---: | --- |
| Header | 112 | the name and version (44), the number of keys (4), the master (32), the tag over the key table (32) |
| Key table | 32 per key | the public key of each key. Key 1 is the head, whose key signs first, and the highest is the last key. |
| Records | 77 per key | free or bound (1), the signed message (32), where the stored transaction starts (8) and its length (4), the tag (32) |
| Stored transactions | variable | each transaction as JSON, followed by its 32-byte tag |

The signed message is `m`, the signing hash of the sigscheme's input
([the protocol](protocol.md#what-the-key-signs)), so a record binds its
key to one transaction. The
stored transaction is that one: the executed transaction `authorize`
returned, with its signature, or the unsigned one `sign` signed. It
holds no secret.

Every seed and every tag is keyed BLAKE3 under the file's master, with a
domain that carries the crate's full name and the format's version, so
that no two crates or versions derive the same key:

| Domain | Derives |
| --- | --- |
| `kaa-examples-sigscheme-ots-wallet/v1/journal/slot` | the seed of one one-time key, from its number |
| `kaa-examples-sigscheme-ots-wallet/v1/journal/table` | the tag over the key table |
| `kaa-examples-sigscheme-ots-wallet/v1/journal/record` | the tag over one record, with its number |
| `kaa-examples-sigscheme-ots-wallet/v1/journal/plan` | the tag over one stored transaction |

Each file has its own master, so two journals share no key. A file of
another format, version or crate does not open.
