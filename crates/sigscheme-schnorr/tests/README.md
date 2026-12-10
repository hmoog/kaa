# Tests

42 tests in nine files. Every transaction in them runs in Rusty
Kaspa's script engine with covenant rules on. That is local execution,
not acceptance by a node. Every key and coin is a public test value: a
key is the secret key whose 32 bytes all equal one seed byte.

```sh
cargo test                                           # everything
cargo test --test refusals                           # one file
cargo test --test measurements -- --nocapture        # prints the measured payment
KAA_UPDATE_GENERATED=1 cargo test --test generated   # rewrites contracts/generated/
```

| File | Tests | What it shows |
| --- | ---: | --- |
| [`spend.rs`](spend.rs) | 10 | The library. A controller is opened as one output that holds its key, and an account is opened on it. An account pays by one signature, and the account and the controller come back. Signing is deterministic, and the assembled transaction has the hash that was signed. The library signs and assembles only what it can see is right. The lock time is signed. The smallest spend is the account and its controller, and change can stay at the address and be spent again. The witness is four pushes: the signature, the next key, the tag and the script. The signing hash leaves out the amounts of the other inputs. |
| [`refusals.rs`](refusals.rs) | 7 | What nobody can do to a signed payment: redirect an output, change an amount or the fee, add or take away an input or an output. And what does not take the place of the owner's signature: a signature by another key, one for another transaction, one under a weaker hash type, one of another length. |
| [`binding.rs`](binding.rs) | 4 | The signature binds the account without the script reading it. It does not serve another account that names the same controller, nor another controller with the same key. Only the key changes the account's successor. The script passes where no account is. |
| [`successor.rs`](successor.rs) | 6 | The next key is fixed by the signature and nobody else changes it. The key may stay or be replaced. After a new key is installed, the old one spends nothing. A signature does not serve the controller's next state. The library refuses 32 bytes that are no key, as the next key and in an opening; built past it, they are installed, and then nothing signs. |
| [`necessity.rs`](necessity.rs) | 5 | Each of the two `require`s of `contracts/sigscheme.ag`, removed in a compiled copy: the transaction the shipped script refuses and the copy accepts. And a copy that takes the hash type from the witness. The script has no rule about where its successor stands: a payment the key signs with the successor behind the payee passes, and the library finds it there. The table at the top of the file lists rule, test and what gets through. One test counts the `require`s of the source against the cuts. |
| [`composition.rs`](composition.rs) | 3 | With `kaa-policy-recovery` as a dev-dependency: the controller as the spend controller behind a recovery policy pays, and as the recovery controller it repairs. As the spend controller of a second level it repairs the first, with the second level in front of the account. |
| [`tokens.rs`](tokens.rs) | 1 | With the KCC-20 reference program: tokens at the account's address and tokens held by its covenant ID move beside a payment in KAS under one signature, and what the account kept moves again. |
| [`generated.rs`](generated.rs) | 5 | The checked-in Silverscript is current. The app holds one actor with one entry. The source reads no account and no other input or output. The compiled script holds one signature check with the type byte appended. The script has the recorded size. |
| [`measurements.rs`](measurements.rs) | 1 | What the reference payment costs: script, witness and transaction bytes, script units, masses, the relay fee floor and transactions per block. It prints the table of [docs/measurements.md](../docs/measurements.md) and fails if a number changes. |

`generated.rs` runs no transaction. It compares files, sizes, sources
and opcodes.

## Fixtures

[`common/mod.rs`](common/mod.rs) opens controllers and accounts from
pretended funding transactions, signs, and runs inputs. A `Scene` is an
account that names a controller and holds one coin of 10 KAS, at
inputs 0, 1 and 2. Its `payment` pays 6 KAS to an ordinary script and
the rest, less the fee, back to the account's address, at outputs 2
and 3.

Transactions that pass are assembled by the library. A test that needs
a transaction the library would not build changes one that it did, or
builds one by hand: `sign_exactly` signs the exact signing hash of an
input with any key, `put_signature` writes any bytes as the signature,
and `put_framework_witnesses` writes the account's and the coins'
witnesses for a changed transaction.

## How a refusal is checked

`assert_refused_by(tx, entries, refusing)` names the inputs that refuse
a transaction. Every one of them must fail its own script with a
verification error, a false result or an index or covenant error of the
script, and every other input must pass. A transaction whose covenant
bindings are not well formed fails the test: in it no script runs, so
its failure would say nothing about any script.

So a test that says the controller refuses also says that the account,
the coin and every other input pass. Where the account refuses as
well, the test names both.

## What is not shown

- Acceptance by a node, relay and mempool policy.
- The ways around the signature with tokens in a transaction: those are
  tried for the one-time-signature sigscheme only.
- A chain of more than two levels, and a repair without the account.
- That no transaction other than those tried gets through a copy with a
  rule removed, or the shipped script.
