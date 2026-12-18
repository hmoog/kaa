# The Schnorr sigscheme

The Schnorr sigscheme is an example
[sigscheme](../../../README.md#two-kinds-of-controller) that holds one
Schnorr public key and is spent only under a BIP-340 signature by that
key over the whole transaction. It is the closest thing to an ordinary
Kaspa key, as a module of the framework: an account that names it pays
with one signature, as an ordinary Schnorr address does, and its key
can be [replaced](../../../README.md#keys-change-the-account-stays) while
the account keeps its address.

## How it works

The sigscheme's state is one 32-byte x-only public key. Its script has
one entry, `authorize(caller_ref, signature, next_key)`, and accepts a
spend only if:

1. `signature`, 64 bytes, is a BIP-340 signature by the key over the
   engine's signing hash of the sigscheme's own input, with hash type
   "all";
2. the sigscheme comes back as exactly one output bound to its input,
   holding `next_key`.

The engine's own `OpCheckSig` checks the signature, against the
signing hash an ordinary Kaspa signature uses. The script appends the
hash type byte for "all" itself, so a witness cannot choose a weaker
hash type that leaves inputs or outputs out.

With hash type "all", the hash covers the version, every input by its
outpoint and sequence, the sigscheme's own amount and script, every
output by its value, its script and its covenant binding, and the lock
time, the subnetwork, the gas and the payload. So one signature
authenticates everything the transaction does, as
[a controller must](../../../README.md#the-controller-decides): the
payments, the fee, the controller the account names next and the key
the sigscheme holds next.

`caller_ref` is the
[reference](../../../core/account/README.md#the-caller-reference) to
whatever names the sigscheme, which every controller's entry takes
first. The script does not read it: the signature covers the caller's
successor, so the sigscheme answers every caller.

The script never reads the account. The signature covers the account's
input and the account's successor like any other input and output, so
a signature made for one account is good for no other. The script
fixes no place either: whatever names the sigscheme finds it by its
covenant ID, and its successor is the one output bound to its input,
wherever the key signed it.

`next_key` may be the key the sigscheme holds: replacing the key is the
choice of each spend, not a rule. The script does not judge `next_key`
([Limits](#limits)).

## Using it

The crate builds on `Spend` of
[kaa-devkit-argent](../../../devkit/argent/README.md) and adds the script,
the key and the signature.

| Item | What it is |
| --- | --- |
| `Schnorr` | What the sigscheme holds: the key. `Schnorr::of_key` takes it from a `secp256k1::Keypair`. It is a `Controller` of kaa-devkit-argent: `genesis` opens one and `verify_genesis` checks an opening and gives its output, a `Live<Schnorr>`, whose `successor` (`LiveExt`) reads it after a spend. `Schnorr::artifact` reads the compiled script the crate ships, the app a kit is built over. It is a `SigScheme` too: its key is a `secp256k1::Keypair`, and `Schnorr::sign` its signature. |

A wallet follows this flow:

1. **Open.** `Schnorr::genesis` opens the sigscheme and
   `Schnorr::verify_genesis` checks the opening. Then the devkit opens
   the account that names its covenant ID (`Kit::account_genesis` with
   `AccountExt::try_new`) and checks it (`AccountExt::verify_genesis`).
2. **Pay.** `Spend::new(&account, &controller, next)` starts a `Spend`, where
   `next` is what the sigscheme holds afterwards: the same key, or a new
   one that replaces it. `coins` and `transfers` add what the spend
   takes. `TxContextExt::spend` lays the spend into an Argent `TxContext`
   and leaves the witness of the sigscheme open, and the caller adds the
   payees and the change to that context. `Spend::message` checks the
   transaction and gives what the key signs, `Schnorr::sign` signs it
   with the caller's `Keypair` (the crate holds no key), and
   `TxContextExt::signature` puts the signature into the witness.
   `Kit::assemble_relayable` builds the transaction and runs it.
   `successors` gives the account and the sigscheme afterwards.
3. **Change the controller.** `change_controller` points the account at
   another controller. The key approves that like any other part of the
   spend. `close` ends the account for good instead, and the transaction
   pays out its reserve.

Behind policies, `path` puts them between the account and this
sigscheme, and the spend writes each controller the reference to the
input before it
([kaa-examples-policy-recovery-contract](../../policy/recovery/README.md)).

```rust
use argent_runtime::TxContext;
use kaa_devkit_argent::{Controller, Kit, Spend, TxContextExt};
use kaa_examples_sigscheme_schnorr_contract::Schnorr;

let app = Schnorr::artifact()?;
let kit = Kit::new(&[&app])?;
let state = Schnorr::of_key(&keypair);
let opening = state.genesis(&kit, &funding, signature_script, value, &[])?;
let controller = state.verify_genesis(&kit, &opening)?;

// `account` is the opened account that names `controller.id`.
let spend = Spend::new(&account, &controller, state).coins(coins);
let context = TxContext::new()
    .spend(&kit, &spend)?
    .output(payee, None, amount)
    .change(account.id, fee)?;
// Every check of the transaction, then 64 bytes, the same for the same transaction.
let signature = Schnorr::sign(&keypair, &spend.message(&kit, &context)?)?;
// Runs every input, checks the relay fee floor.
let tx = kit.assemble_relayable(&context.signature(&spend, &signature)?)?;
let (account, controller) = spend.successors(&tx)?;
```

## What it costs

The [reference payment](../ots/README.md#what-it-costs), with
this sigscheme in its place:

| The reference payment | Measured |
| --- | ---: |
| Script of the sigscheme | 138 bytes |
| Witness of the sigscheme's input | 246 bytes |
| Script units of the sigscheme | 101,397 |
| Transaction | 940 bytes |
| Compute / transient / storage mass | 3,410 / 3,760 / 2,631 |
| Relay fee floor | 341,000 sompi |
| Transactions per block, by mass alone | 146 |

The witness is the caller reference, the signature, the next key, the
entry's dispatch tag and the script, each with its push, so replacing
the key costs nothing extra. The same payment with the
one-time-signature sigscheme is 2,607 bytes. The masses use the pinned
mainnet parameters, and nothing was submitted to a node.
`cargo test -p kaa-examples-sigscheme-schnorr-contract --test costs -- --nocapture`
prints every number.

## Limits

- **The key holds the account.** An account that names the sigscheme
  directly does whatever the key signs, naming another controller and
  closing the account included, and a lost key is its end. Behind a
  [recovery policy](../../policy/recovery/README.md), a recovery
  controller can replace the sigscheme.
- **Every spend shows the public key.** The script that holds it stands
  in the witness, and a spend that installs a key shows it as
  `next_key`. Whoever derives the secret key holds the sigscheme. The
  [masked Schnorr sigscheme](../schnorr-masked/README.md)
  keeps the key behind a hash until it is used.
- **The next key is the wallet's to get right.** A key nobody can sign
  for freezes the sigscheme and the account. The library refuses bytes
  that are no x-only public key, but it cannot see a lost secret.
- **The signing hash leaves out the amounts of the other inputs.** A
  wallet takes each amount from the transaction that created the
  outpoint, or it may pay another fee than it means to.

[docs/security.md](docs/security.md) says what is established, what is
assumed and what is not verified.

## Layout

The example is two crates. Keys come from the caller, as key pairs of
`secp256k1`, so no crate here holds a secret.

| Crate | What it holds |
| --- | --- |
| [`contract/`](contract), `kaa-examples-sigscheme-schnorr-contract` | The script, its state, and what the sigscheme adds to a spend, the signature included. |
| [`testing/`](testing), `kaa-examples-sigscheme-schnorr-testing` | What its tests share. Test keys only. |

| Path | What it holds |
| --- | --- |
| [`contract/sigscheme.ag`](contract/sigscheme.ag) | The script, in Argent. |
| [`contract/generated/`](contract/generated/SigScheme.sil) | What the pinned compiler makes of it, checked in: the Silverscript, and `artifact.json`, the compiled app the crate ships. `KAA_UPDATE_GENERATED=1 cargo test -p kaa-examples-sigscheme-schnorr-contract --test generated` rewrites both. |
| [`contract/src/lib.rs`](contract/src/lib.rs) | What the crate exports. |
| [`contract/src/schnorr.rs`](contract/src/schnorr.rs) | `Schnorr`: what the sigscheme holds, and what it adds to the devkit's `Spend`: its signature, its witness and its check of a key. |
| [`contract/tests/spend.rs`](contract/tests/spend.rs) | Opening, a payment, the witness, closing the account, and what a spend signs beside. |
| [`contract/tests/refusals.rs`](contract/tests/refusals.rs) | A signed payment cannot be changed, and no other signature takes its place. |
| [`contract/tests/successor.rs`](contract/tests/successor.rs) | The next key. |
| [`contract/tests/composition.rs`](contract/tests/composition.rs) | The sigscheme behind a recovery policy, with kaa-examples-policy-recovery-contract as a dev-dependency. |
| [`contract/tests/generated.rs`](contract/tests/generated.rs) | The checked-in Silverscript, the script's size and its opcodes. |
| [`contract/tests/costs.rs`](contract/tests/costs.rs) | The cost table above. |
| [`testing/src/lib.rs`](testing/src/lib.rs) | Fixtures: the test keys, openings, the scene of one account, and transactions and witnesses written by hand. |
| [`docs/security.md`](docs/security.md) | What the sigscheme guarantees, the evidence, the assumptions, and what is not verified. |
