# kaa-sigscheme-schnorr

The Schnorr sigscheme is a
[sigscheme](../../README.md#two-kinds-of-controller) that holds one
Schnorr public key and is spent only under a BIP-340 signature by that
key over the whole transaction. It is the closest thing to an ordinary
Kaspa key, as a module of the framework: an account that names it pays
with one signature, as an ordinary Schnorr address does, and its key
can be [replaced](../../README.md#keys-change-the-account-stays) while
the account keeps its address.

## How it works

The sigscheme holds one value: a 32-byte x-only public key. Its script
has one entry, `authorize(signature, next_key)`, and accepts a spend
only if:

1. `signature`, 64 bytes, is a BIP-340 signature by the key over the
   engine's signing hash of the sigscheme's own input, with hash type
   "all";
2. the sigscheme comes back as exactly one output bound to its input,
   with its value, holding `next_key`.

The engine's own `OpCheckSig` checks the signature, against the
signing hash an ordinary Kaspa signature uses. The script appends the
hash type byte for "all" itself, so a witness cannot choose a weaker
hash type that leaves inputs or outputs out.

With hash type "all", the hash covers every input by its outpoint, the
sigscheme's own amount and script, every output by its value, its
script and its covenant binding, and the lock time, the subnetwork, the
gas and the payload. So one signature authenticates everything the
transaction does, as [a controller must](../../README.md#the-controller-decides):
the payments, the fee, the controller the account names next and the
key the sigscheme holds next. In the root README's payment, the Schnorr
sigscheme is controller C:

![A payment, and which script checks what](../../docs/images/transaction.svg)

The script never reads the account. The signature covers the account's
input and the account's successor like any other input and output, so
a signature made for one account is good for no other. The script
fixes no place either: where the sigscheme stands is the rule of
whatever names it, and its successor is the one output bound to its
input, wherever the key signed it.

`next_key` may be the key the sigscheme holds: replacing the key is the
choice of each spend, not a rule. The script does not judge `next_key`.
32 bytes that are no key on the curve are installed like a key, and
then nothing signs again; the library refuses them before anything is
signed. [docs/security.md](docs/security.md#what-the-tests-show) lists
the tests behind each of these statements.

## Using it

The crate builds on kaa-account's spend builder and adds the script,
the key and the signature.

| Item | What it is |
| --- | --- |
| `Scripts` | The compiled script. `Scripts::compile` builds it, and `kit` puts it into a kaa-account `Kit` beside the framework and the scripts of any policy the account goes through. `kit_holding` adds KCC-20 token programs. |
| `SchnorrState` | What the sigscheme holds: the key. `SchnorrState::of_key` takes it from a `secp256k1::Keypair`. |
| `Schnorr` | One live Schnorr sigscheme, as kaa-account's `Controller`: `genesis` opens one, `verify_genesis` checks an opening, `successor` reads it after a spend. |
| `Spend` | `kaa_account::Spend<Schnorr>`: one spend of an account that this sigscheme signs. |

A wallet opens the sigscheme first, then an account that names its
covenant ID (kaa-account's `Account::genesis` with
`AccountState::naming`), and verifies both openings. A payment is one
spend; `next` is the state the sigscheme holds afterwards, with the
same key or a new one:

```rust
let kit = scripts.kit(&framework, &[])?;
let state = SchnorrState::of_key(&keypair);
let opening = Schnorr::genesis(&kit, &funding, unlock, &state, reserve, &[])?;
let controller = Schnorr::verify_genesis(&opening, &kit, &state)?;

let spend = account.spend(controller, next).coins(coins).outputs(outputs);
let signature = spend.sign(&kit, &keypair)?; // 64 bytes, the same for the same spend
let tx = spend.prove(&kit, &signature)?;     // runs every input, checks the relay fee floor
let (account, controller) = spend.successors(&tx)?;
```

The same builder changes the account: `next_controller` points it at
another controller, `path` puts the policies between the account and
this sigscheme (with `repair` for a spend that changes one of them),
and `transfers` moves tokens. Before anything is signed it refuses
every mistake it can see: kaa-account's checks, and here a key that is
no x-only public key, as `next` or in an opening. The crate holds no
key: the caller passes its `Keypair` to `sign`.

## What it costs

The reference payment of the
[one-time-signature sigscheme](../sigscheme-ots/README.md)'s benchmark,
with this sigscheme in its place: the account names the sigscheme
directly, one coin of 100 KAS pays 60 KAS to a payee and the rest less
the fee comes back to the address as change.

| The reference payment | Measured |
| --- | ---: |
| Script of the sigscheme | 137 bytes |
| Witness of the sigscheme's input | 242 bytes |
| Transaction | 1,029 bytes |
| Compute, transient, storage mass | 3,499 / 4,116 / 2,631 |
| Relay fee floor | 349,900 sompi |
| Transactions per block, by mass alone | 142 |

The witness is the signature, the next key, the entry's dispatch tag
and the script, each with its push, so replacing the key costs nothing
extra. The same payment with the one-time-signature sigscheme is 9,544
bytes. The masses use the pinned mainnet parameters, and nothing was
submitted to a node.
`cargo test --offline -p kaa-sigscheme-schnorr --test measurements -- --nocapture`
prints every number.

## Limits

- **The key holds the account.** An account that names the sigscheme
  directly does whatever the key signs, naming another controller
  included, and a lost key is its end. Behind a
  [recovery policy](../policy-recovery/README.md), a recovery
  controller can replace the sigscheme.
- **Every spend shows the public key.** The script that holds it stands
  in the witness, and a spend that installs a key shows it as
  `next_key`. Whoever derives the secret key holds the sigscheme. The
  [masked Schnorr sigscheme](../sigscheme-schnorr-masked/README.md)
  keeps the key behind a hash until it is used.
- **The next key is the wallet's to get right.** A key nobody can sign
  for freezes the sigscheme and the account. The library refuses bytes
  that are no x-only public key, but it cannot see a lost secret.
- **The signing hash leaves out the amounts of the other inputs.** A
  wallet takes each amount from the transaction that created the
  outpoint, or it may pay another fee than it means to.
- **The key can sign two spends of the same outputs.** Only one of them
  confirms.

## Layout

| Path | What it holds |
| --- | --- |
| [`contracts/sigscheme.ag`](contracts/sigscheme.ag) | The script, in Argent. |
| [`contracts/generated/`](contracts/generated/SigScheme.sil) | The Silverscript the pinned compiler makes of it, checked in. `KAA_UPDATE_GENERATED=1 cargo test --test generated` rewrites it. |
| [`src/lib.rs`](src/lib.rs) | `Scripts`, `SchnorrState` and `Schnorr`. |
| [`src/spend.rs`](src/spend.rs) | `Spend`, and what the sigscheme adds to kaa-account's builder: its signature, its witness and its check of the next key. |
| [`tests/spend.rs`](tests/spend.rs) | Opening, a payment, the witness and the library's checks. |
| [`tests/refusals.rs`](tests/refusals.rs) | A signed payment cannot be changed, and no other signature takes its place. |
| [`tests/binding.rs`](tests/binding.rs) | The signature binds the account without the script reading it. |
| [`tests/successor.rs`](tests/successor.rs) | The next key. |
| [`tests/necessity.rs`](tests/necessity.rs) | Each rule removed in a compiled copy, and what then gets through. |
| [`tests/composition.rs`](tests/composition.rs) | The sigscheme behind a recovery policy, with kaa-policy-recovery as a dev-dependency. |
| [`tests/tokens.rs`](tests/tokens.rs) | KCC-20 tokens beside KAS under one signature. |
| [`tests/generated.rs`](tests/generated.rs) | The checked-in Silverscript, the script's size and its opcodes. |
| [`tests/measurements.rs`](tests/measurements.rs) | The cost table above. |
| [`tests/common/mod.rs`](tests/common/mod.rs) | Fixtures: public test keys, openings, and the check of which inputs refuse a transaction. |
| [`docs/security.md`](docs/security.md) | What the tests show, the assumptions, and what is not verified. |
