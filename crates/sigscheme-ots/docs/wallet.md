# The signing journal

A one-time key must sign one message. The script lets a key open the
sigscheme once, but nothing on chain stops a key from signing two
different transactions before either confirms, and two signatures under
one key can reveal enough to forge a third. The journal, `Wallet` in
[`src/wallet.rs`](../src/wallet.rs), prevents that. It is a local file,
and everything it guarantees is local.

One file holds one key chain, and a key chain belongs to one sigscheme.
The journal does not know which one: it signs for whichever spend
presents its next guard. Give a chain's head to one sigscheme only.

The design is kaspa-ots-chain's signing journal: one exclusively locked
file, one preallocated record per key, a keyed tag over every record,
and a synced reservation before a signature leaves the process. Here a
record also holds the exact signed message and points at the stored
spend, and `Wallet::authorize` runs the transaction before it binds the
key.

## What it guarantees

On one local filesystem that honours file locks and durable writes, with
exactly one copy of the file:

- **One message per key.** A key's signature is released for one message
  at most, and only after a record that binds the key to that exact
  160-byte message has been written and synced. Asking again for the same
  message returns the same signature.
- **Never unreserved.** No function frees a record. A key bound to a
  transaction that never confirms is used up.
- **No key for a spend that does not run.** `Wallet::authorize` checks
  the spend, signs it in memory, and runs the whole transaction in the
  script engine, under its committed budgets, the mass limits and the
  default relay fee floor. Only then does it bind the key. A spend that
  fails leaves the key free, and its signature never leaves the process.
- **Chain order.** A key signs only after the key before it has signed.
- **Fail closed.** A record whose tag does not verify never signs again.
  A damaged header or guard table refuses to open.
- **Resumable.** The spend is stored beside the reservation. After a
  crash `Wallet::pending` returns it, and authorizing it again returns
  the same signature.

## What it does not

> **Never restore an older copy or snapshot of a journal, and never run
> two writable copies of one.** A copy taken before a signature has no
> record of it and signs another message with the same key. A local file
> cannot detect either.

- A local file journal does not solve filesystem rollback, virtual
  machine snapshots or synchronisation across devices.
- The file holds the master secret unencrypted, and every key derives
  from it. On Unix the file is created with mode 0600. Encrypt and
  restrict it at the storage layer, and never put a journal, its master
  or a key into a log or a committed file. The library itself writes no
  secret into errors, `Debug` output or stored spends.
- It does not talk to a node. The engine runs on the UTXO entries the
  caller supplies, so the journal cannot know that an input exists or is
  unspent. Give it only inputs that are final: a payment received that is
  reorganized away, or double-spent by its sender, takes the signed spend
  with it.
- Nobody can raise the fee of a signed transaction: the same payment with
  a higher fee is another message. `authorize` requires the default relay
  fee floor, which does not promise a confirmation.
- A crash while a record is being written can leave that key's record
  damaged. No signature was released for it, and none will be.

A key that is used up, or whose record is damaged, stops the chain: the
sigscheme's guard waits for that key, and no later key fits it. An
account that names the sigscheme directly then cannot be spent again. A
[recovery policy](../../policy-recovery/README.md) in front of the
sigscheme can replace a stopped chain, with a second key chain and a
journal of its own.

## Using it

```rust
let mut wallet = Wallet::create(path, 64)?;              // 64 one-time keys from a fresh random master
let state = OtsState { guard: wallet.head() };           // open the sigscheme holding this guard

let previous = wallet.previous(signer.state.guard, None)?;
let spend = account.spend(signer, OtsState { guard: previous }).coins(coins).outputs(outputs);
let authorized = wallet.authorize(&kit, &spend)?;        // binds one key
```

| Function | What it does |
| --- | --- |
| `Wallet::create(path, slots)` | A new journal with a fresh random master and between 1 and 4,096 keys. Refuses to overwrite a file. |
| `Wallet::open(path)`, `Wallet::try_open(path)` | Open and lock the file exclusively. `open` waits for another signer, `try_open` refuses at once. The lock holds until the value is dropped. |
| `Wallet::head()` | The first guard: to open a sigscheme with, or for another chain's last key to install. |
| `Wallet::previous(guard, replacement)` | The guard that follows `guard`: the `previous` of the spend by the key that opens `guard`. |
| `Wallet::authorize(kit, spend)` | Check, sign, run, bind, return the transaction. The way to sign. |
| `Wallet::sign(kit, spend)` | Check the spend and bind its key without running the transaction. A spend that can never confirm uses the key up all the same. |
| `Wallet::pending(guard)` | The stored spend of a bound key, as JSON, to rebuild an interrupted payment. |
| `Wallet::status(guard)` | Where a guard, or with `None` the head, sits in the chain, and whether its key is bound. |

`Wallet::create_with_master` takes the master from the caller, for
reproducible demos and tests. A master anyone else knows protects
nothing.

Both `authorize` and `sign` take a `Spend`, never a bare message: a
message carries the signing hash of a transaction the journal cannot
see. A transaction without an account is no `Spend`, and the journal
does not sign it.

### The last key

The last key commits to no further guard. Its spend installs the head of
another chain:

```rust
let fresh = Wallet::create(next_path, 64)?;
let previous = wallet.previous(signer.state.guard, Some(fresh.head()))?;
```

The journal refuses a replacement from any other key, a zero head and a
head of its own chain. It cannot check that a journal for the head
exists, is unused and is yours. A wrong head locks the sigscheme for
good.

### Moving the account

`Spend::next_controller` points the account at another controller. The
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
key. `sign` runs no script: a key it binds to a spend that a policy
refuses is used up. A spend that changes a policy, a repair, has to say
so (`Spend::repair`), and a wallet that sets it shows which policies
change and into what.

## File layout

The file starts with the crate's name and the version of its format,
`kaa-sigscheme-ots/v1/wallet`, 27 bytes of ASCII. Integers are
little-endian.

| Part | Bytes | Content |
| --- | ---: | --- |
| Header | 95 | the name and version (27), the number of keys (4), the master (32), the tag over the guard table (32) |
| Guard table | 32 per key | the guard of each key. Key 1 is the last key, the highest is the head. |
| Records | 205 per key | free or bound (1), the signed message (160), where the stored spend starts (8) and its length (4), the tag (32) |
| Stored spends | variable | each spend as JSON, followed by its 32-byte tag |

The signed message is the one in [the protocol](protocol.md#the-message).
Its last word is `m`, so a record binds its key to one transaction. The
stored spend rebuilds that transaction: its coins with their outpoints
and amounts, its outputs and its token transfers. It holds no secret.

Every seed and every tag is keyed BLAKE3 under the file's master, with a
domain that carries the crate's full name and the format's version, so
that no two crates or versions derive the same key:

| Domain | Derives |
| --- | --- |
| `kaa-sigscheme-ots/v1/wallet/slot` | the seed of one one-time key, from its number |
| `kaa-sigscheme-ots/v1/wallet/table` | the tag over the guard table |
| `kaa-sigscheme-ots/v1/wallet/record` | the tag over one record, with its number |
| `kaa-sigscheme-ots/v1/wallet/plan` | the tag over one stored spend |

Each file has its own master, so two journals share no key. A file of
another format, version or crate does not open.
