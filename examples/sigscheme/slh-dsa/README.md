# The SLH-DSA sigscheme

The SLH-DSA sigscheme is an example
[sigscheme](../../../README.md#two-kinds-of-controller) that holds one
public key of SLH-DSA, the stateless hash-based signature scheme of
[FIPS 205](https://csrc.nist.gov/pubs/fips/205/final), and is spent only
under a signature by that key over the whole transaction. The script
engine verifies the signature with the opcode `OpSphincs`.

A key signs any number of spends. That is what sets it apart from the
[one-time-signature sigscheme](../ots/README.md), whose keys sign once
each: this sigscheme needs no signing journal, and a backup of its key
is a backup of the sigscheme. It pays for that with the size of its
signature, 7,856 bytes in the smallest parameter set against 1,728.

Nothing here is a claim that the sigscheme is post-quantum secure. It
shows what such a sigscheme looks like as a module of the framework and
[what it costs](#what-it-costs).

## How it works

The sigscheme's state is one 32-byte public key of the parameter set
SLH-DSA-SHA2-128s: the key's public seed, then the root of its tree.
Its script has one entry, `authorize(caller_ref, signature, next_key)`,
and accepts a spend only if:

1. `signature`, 7,856 bytes, is a signature of SLH-DSA-SHA2-128s by the
   key over the engine's signing hash of the sigscheme's own input, with
   hash type "all";
2. the sigscheme comes back as exactly one output bound to its input,
   holding `next_key`.

The script takes the signing hash from the engine with `OpSigHash` and
hands it to `OpSphincs` with the signature, the key it holds and the
number of the parameter set, 0. Both opcodes are in Rusty Kaspa's branch
`pq` and in no release ([Limits](#limits)). The script spells the hash
type itself, so a witness cannot choose a weaker one that leaves inputs
or outputs out. The engine verifies pure SLH-DSA with an empty context:
the 32 bytes of the signing hash are the message.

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
choice of each spend, not a rule.

## Using it

The crate builds on `Spend` of
[kaa-devkit-argent](../../../devkit/argent/README.md) and adds the script,
the key and the signature.

| Item | What it is |
| --- | --- |
| `SlhDsa` | What the sigscheme holds: the key. `SlhDsa::of_key` takes it from a `slh_dsa::SigningKey<Sha2_128s>`. It is a `Controller` of kaa-devkit-argent: `genesis` opens one and `verify_genesis` checks an opening and gives its output, a `Live<SlhDsa>`, whose `successor` (`LiveExt`) reads it after a spend. `SlhDsa::artifact` reads the compiled script the crate ships, the app a kit is built over. It is a `SigScheme` too: its key is that signing key, and `SlhDsa::sign` its signature. `PARAMETER_SET` is the number the script hands `OpSphincs`, and `SIGNATURE_LEN` the length of a signature. |

A wallet follows the flow of the
[Schnorr sigscheme](../schnorr/README.md#using-it), with this key in
its place: open the sigscheme and the account that names it, start a
`Spend` with what the sigscheme holds afterwards, lay it into a
transaction, sign what the spend gives to sign for that transaction,
put the signature in, and take the account and the sigscheme as
`successors` returns them. Nothing is stored between two spends but
those two outputs.

```rust
use argent_runtime::TxContext;
use kaa_devkit_argent::{Controller, Kit, SigScheme, Spend, TxContextExt};
use kaa_examples_sigscheme_slh_dsa_contract::SlhDsa;

let app = SlhDsa::artifact()?;
let kit = Kit::new(&[&app])?;
let state = SlhDsa::of_key(&key);
let opening = state.genesis(&kit, &funding, signature_script, value, &[])?;
let controller = state.verify_genesis(&kit, &opening)?;

// `account` is the opened account that names `controller.id`.
let spend = Spend::new(&account, &controller, state).coins(coins);
let context = TxContext::new()
    .spend(&kit, &spend)?
    .output(payee, None, amount)
    .change(account.id, fee)?;
// Every check of the transaction, then 7,856 bytes, the same for the same transaction.
let signature = SlhDsa::sign(&key, &spend.message(&kit, &context)?)?;
// Runs every input, checks the relay fee floor.
let tx = kit.assemble_relayable(&context.signature(&spend, &signature)?)?;
let (account, controller) = spend.successors(&tx)?;
```

The signature is deterministic: the library adds no randomness, so the
same key and the same transaction always give the same bytes.

## What it costs

The [reference payment](../ots/README.md#what-it-costs), with
this sigscheme in its place:

| The reference payment | Measured |
| --- | ---: |
| Script of the sigscheme | 140 bytes |
| Witness of the sigscheme's input | 8,042 bytes |
| Script units of the sigscheme | 216,964 |
| Transaction | 8,736 bytes |
| Compute / transient / storage mass | 12,306 / 34,944 / 2,631 |
| Relay fee floor | 1,747,200 sompi |
| Transactions per block, by mass alone | 28 |

The witness is the signature and 186 bytes more: the pushes, the caller
reference, the next key, the entry's dispatch tag and the script.
`OpSphincs` costs a fixed 200,000 script units, whatever the parameter
set, and the rest of the script 16,964 more. The size is what the
payment pays for: the transient mass, four grams a byte, is the largest
of the three masses once each is set against its limit, so it sets the
relay fee floor. The same payment is 940 bytes with the Schnorr
sigscheme and 2,607 with the one-time-signature sigscheme, with relay
fee floors of 341,000 and 521,400 sompi. The masses use the pinned
mainnet parameters, and nothing was submitted to a node.
`cargo test -p kaa-examples-sigscheme-slh-dsa-contract --test costs -- --nocapture`
prints every number.

## Limits

- **The opcodes are in no release.** `OpSigHash` and `OpSphincs` are in
  Rusty Kaspa's branch `pq`, which this workspace
  [builds from](../../../docs/building.md#pinned-versions). The branch
  activates them on testnet 14 and on no other network, and the script
  fails wherever they are off: a sigscheme opened there cannot be spent.
  Whether they stay as the branch has them is open: the number of each
  parameter set, the script units and the context.
- **One parameter set.** The script names SLH-DSA-SHA2-128s. Another
  parameter set is another script, and so another sigscheme. The
  account can come to name it and keeps its address.
- **The key holds the account.** An account that names the sigscheme
  directly does whatever the key signs, naming another controller and
  closing the account included, and a lost key is its end. Behind a
  [recovery policy](../../policy/recovery/README.md), a recovery
  controller can replace the sigscheme.
- **Every spend shows the public key.** The script that holds it stands
  in the witness, and a spend that installs a key shows it as
  `next_key`.
- **The next key is the wallet's to get right.** Any 32 bytes are a
  public key of this parameter set, so the library cannot tell a key
  nobody can sign for from one somebody can. Such a key freezes the
  sigscheme and the account.
- **A key signs a bounded number of messages.** FIPS 205 sets the
  parameters for up to 2^64 signatures per key. A wallet will not reach
  that, and the sigscheme does not count.
- **The signing hash leaves out the amounts of the other inputs.** A
  wallet takes each amount from the transaction that created the
  outpoint, or it may pay another fee than it means to.

[docs/security.md](docs/security.md) says what is established, what is
assumed and what is not verified.

## Layout

The example is two crates. Keys come from the caller, as signing keys
of the crate `slh-dsa`, so no crate here holds a secret.

| Crate | What it holds |
| --- | --- |
| [`contract/`](contract), `kaa-examples-sigscheme-slh-dsa-contract` | The script, its state, and what the sigscheme adds to a spend, the signature included. |
| [`testing/`](testing), `kaa-examples-sigscheme-slh-dsa-testing` | What its tests share. Test keys only. |

| Path | What it holds |
| --- | --- |
| [`contract/sigscheme.ag`](contract/sigscheme.ag) | The script, in Argent. |
| [`contract/generated/`](contract/generated/SigScheme.sil) | What the pinned compiler makes of it, checked in: the Silverscript, and `artifact.json`, the compiled app the crate ships. `KAA_UPDATE_GENERATED=1 cargo test -p kaa-examples-sigscheme-slh-dsa-contract --test generated` rewrites both. |
| [`contract/src/lib.rs`](contract/src/lib.rs) | What the crate exports. |
| [`contract/src/slh_dsa.rs`](contract/src/slh_dsa.rs) | `SlhDsa`: what the sigscheme holds, and what it adds to the devkit's `Spend`: its signature and its witness. |
| [`contract/tests/spend.rs`](contract/tests/spend.rs) | Opening, a payment, one payment after another under the same key, and a replaced key. |
| [`contract/tests/refusals.rs`](contract/tests/refusals.rs) | A signed payment cannot be changed, and no other signature takes its place. |
| [`contract/tests/composition.rs`](contract/tests/composition.rs) | The sigscheme behind a recovery policy, with kaa-examples-policy-recovery-contract as a dev-dependency. |
| [`contract/tests/generated.rs`](contract/tests/generated.rs) | The checked-in Silverscript and artifact, the script's size and its opcodes. |
| [`contract/tests/costs.rs`](contract/tests/costs.rs) | The cost table above. |
| [`testing/src/lib.rs`](testing/src/lib.rs) | Fixtures: the test keys, openings, the scene of one account, and witnesses written by hand. |
| [`docs/security.md`](docs/security.md) | What the sigscheme guarantees, the evidence, the assumptions, and what is not verified. |

Signing with SLH-DSA-SHA2-128s takes about two million hashes, so the
[workspace manifest](../../../Cargo.toml) has the code that hashes
optimized in test builds as well.
