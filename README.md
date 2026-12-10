# kaa: account abstraction for Kaspa

kaa is short for Kaspa account abstraction. It is a small framework on
Kaspa's covenants that separates what an account is from who may spend
it, with five example controllers: three sigschemes and two policies.

> **Status: experimental research code.** It is not audited and it is not
> production-ready financial infrastructure. Do not use it with real funds
> and do not deploy it to mainnet. Everything here is checked by running
> Rusty Kaspa's script engine locally with covenant rules on. Nothing has
> been submitted to a node. No claim of post-quantum security is made.

An **account** is one small output that holds no key. It names one other
output, its **controller**, and can be spent only together with it. Funds
sit at an ordinary address that names nothing but the account. Who may
spend, and how that is proven, is the controller's business: a signature
scheme, a spending policy, a recovery rule. A controller runs a script
that anybody can write and deploy. The framework needs no change for a
new one.

![An account, its controller and what it holds](crates/account/docs/images/account.svg)

## What is in this repository

One Cargo workspace with six packages. A package is named after its
folder: `kaa-account` is `crates/account/`, and `kaa-sigscheme-ots` is
`crates/sigscheme-ots/`.

| Folder | Package | What it is |
| --- | --- | --- |
| [`crates/account/`](crates/account/README.md) | `kaa-account` | The framework. Two scripts, the account (147 bytes) and the address (59 bytes), and the library a wallet builds transactions with, including the spend builder the three signing libraries share. An account holds KAS and KCC-20 tokens. The [guide for type authors](crates/account/docs/types.md) says what a controller owes the framework. |
| [`crates/sigscheme-ots/`](crates/sigscheme-ots/README.md) | `kaa-sigscheme-ots` | A sigscheme that verifies hash-based one-time signatures, with a copy of kaspa-ots-chain's signature scheme under tags of its own. One signature covers the whole transaction. It comes with a signing journal that releases one message per key. |
| [`crates/sigscheme-schnorr/`](crates/sigscheme-schnorr/README.md) | `kaa-sigscheme-schnorr` | A sigscheme that holds one x-only public key and is spent only under a BIP-340 signature by it over the engine's signing hash of its input, hash type "all", which the script fixes. The witness names the next key, which may be the same. One signature covers the whole transaction, the account included, without the script reading the account. |
| [`crates/sigscheme-schnorr-masked/`](crates/sigscheme-schnorr-masked/README.md) | `kaa-sigscheme-schnorr-masked` | A sigscheme that holds a BLAKE3 commitment to a Schnorr key instead of the key. A spend reveals the key, carries one BIP-340 signature by it over the whole transaction, and installs the commitment to another key. The key is not on chain until the spend that uses it. |
| [`crates/policy-recovery/`](crates/policy-recovery/README.md) | `kaa-policy-recovery` | A policy. It names a spend controller and a recovery controller and is spent only beside one of them. Such controllers nest, which gives chains of recoveries. |
| [`crates/policy-closed/`](crates/policy-closed/README.md) | `kaa-policy-closed` | The closed policy: a policy that names nothing and refuses every transaction. Whatever names it is closed for good: a slot of a policy, or an account, which then never moves again. The recovery policy's tests close slots with it. |
| `upstream/` | none | Argent, the compiler and runtime, and the KCC-20 reference token, as git submodules at pinned commits. Nothing in them is changed. |
| [`tools/`](tools/README.md) | none | The scripts that write the figures, and the script that checks the links and the cited test names of the documents. |

The five controllers are examples. None is part of the framework, and
each library depends on `kaa-account` alone. Packages take one another
only in their tests and examples: the recovery policy's tests and example
use the closed policy and the one-time-signature sigscheme, and the two Schnorr
packages test behind a recovery policy. Somebody else's controller is a
package of its own that depends on `kaa-account`.

## How the pieces compose

A controller is of one of two kinds
([crates/account/docs/types.md](crates/account/docs/types.md#controllers-sigschemes-and-policies)):

- A **sigscheme** checks a signature and names no other controller. It
  decides by itself. The one-time-signature sigscheme, the Schnorr
  sigscheme and the masked Schnorr sigscheme are the three of this
  workspace.
- A **policy** names other controllers and checks no signature. It asks
  for the output it names among the inputs. The recovery policy is
  one. A policy that wants a signature names a sigscheme. The closed
  policy names nothing and refuses every transaction, so whatever
  names it is closed for good.

An account names a sigscheme directly, or it names a policy that leads to
one.

![Where the one-time-signature sigscheme stands: right after the account when the account names it, or one input further back for each policy between the account and it.](crates/sigscheme-ots/docs/images/composition.svg)

A recovery policy has two slots. On its spend path it asks for
the output it names for spending and returns the account as it was. On
its recovery path it asks for the output it names for recovery and comes
back holding two new names. What it names for recovery can be another
recovery policy, so a stopped key chain is repaired from the
level below.

![Three levels of recovery policies and the inputs of the two repairs the walkthrough runs.](crates/policy-recovery/docs/images/repair.svg)

## Get it and build it

The upstream projects are submodules. Clone with them:

```sh
git clone --recurse-submodules <this repository>
```

In a clone made without them, `git submodule update --init` fetches
them.

From the root:

```sh
cargo test --workspace                                # 360 tests
cargo run -p kaa-sigscheme-ots --bin demo            # a walkthrough of nine steps
cargo run -p kaa-sigscheme-ots --bin bench           # the tables of crates/sigscheme-ots/docs/measurements.md
cargo run -p kaa-policy-recovery --example chain   # three levels, two repairs
```

Inside a package folder, `cargo test` runs that package alone: 59 tests
in `crates/account/`, 123 in `crates/sigscheme-ots/`, 81 in
`crates/policy-recovery/`, 6 in `crates/policy-closed/`, 42 in
`crates/sigscheme-schnorr/` and 49 in
`crates/sigscheme-schnorr-masked/`. The first build takes several minutes,
because it compiles Rusty Kaspa's script engine. Every key and coin in
the tests, the demo and the example is a public test value, and nothing
is submitted anywhere.

`cargo fmt` formats the six packages. Do not run it with `--all`:
that also rewrites the path dependencies under `upstream/`.

## Pinned versions

| Pinned | Version |
| --- | --- |
| Argent (compiler and runtime) | submodule `upstream/argent` at commit `427df7f` of `github.com/argent-lang/argent` |
| KCC-20 reference token (tests, demo and benchmark only) | submodule `upstream/kcc20-reference` at commit `27f8403` of `github.com/argent-lang/kcc20-reference`. Its public-mint program is compiled from source and taken only if it is the published program byte for byte. |
| `kaspa-consensus-core`, `kaspa-addresses`, `kaspa-txscript-errors` | `=2.1.0` |
| `kaspa-txscript` | `=2.2.0` |
| `silverscript-abi` | `=1.0.2` |
| `blake3` | `1.8.5` |
| `secp256k1` (the helper signature of `kaa-sigscheme-ots`, the signatures of `kaa-sigscheme-schnorr` and `kaa-sigscheme-schnorr-masked`, and tests) | `0.29` |
| Rust | 1.94.0 or later, edition 2024 (developed with 1.100.0) |

The versions stand once, in the [workspace manifest](Cargo.toml), and
one `Cargo.lock` is checked in. Argent is a path dependency into
`upstream/argent`.

The one-time signature is not a dependency. `kaa-sigscheme-ots` holds a
copy of the signature of kaspa-ots-chain
(`github.com/michaelsutton/kaspa-ots-chain`, commit `1ceab42`): the
signer in `src/ots.rs` and the verifier in `contracts/ots.ag`. The
structure is kept and the tags are the package's own
([crates/sigscheme-ots/docs/protocol.md](crates/sigscheme-ots/docs/protocol.md#tags)).

Tests fail if a checked-in generated script is not what the pinned
compiler produces (`tests/generated.rs` in each package).

## What it costs

Measured offline, in the script engine. Throughput cannot be inferred
from size alone: see
[crates/sigscheme-ots/docs/measurements.md](crates/sigscheme-ots/docs/measurements.md).

| Transaction | Bytes |
| --- | ---: |
| A payment of one coin, the one-time-signature sigscheme named by the account | 9,544 |
| The same payment behind one recovery policy | 9,929 |
| The same payment from kaspa-ots-chain's vault, for comparison | 9,530 |
| A payment of one coin, the Schnorr sigscheme named by the account | 1,029 |
| A payment of one coin, the masked Schnorr sigscheme named by the account | 1,088 |
| Level 2 repairs level 1 | 10,328 |
| Level 3 repairs levels 1 and 2 | 10,779 |

The first and the third row are the output of the benchmark. The two
Schnorr payments are asserted by `what_the_reference_payment_costs` in
[crates/sigscheme-schnorr/tests/measurements.rs](crates/sigscheme-schnorr/tests/measurements.rs)
and in
[crates/sigscheme-schnorr-masked/tests/measure.rs](crates/sigscheme-schnorr-masked/tests/measure.rs).
The others are asserted by `what_a_repair_costs` in
[crates/policy-recovery/tests/signed_chain.rs](crates/policy-recovery/tests/signed_chain.rs).

## Limits

Each package states its own in full. The ones that matter first:

- **Local execution only.** Mempool policy, relay and reorganizations
  are not exercised.
- **An account is exactly as sound as the controller it names.** The
  framework checks no signature
  ([crates/account/docs/security.md](crates/account/docs/security.md)).
- **A one-time key signs once.** A transaction that never confirms uses
  up its key. For an account that names the one-time-signature
  sigscheme directly, a stopped key chain is the end of the account
  ([crates/sigscheme-ots/docs/security.md](crates/sigscheme-ots/docs/security.md)).
- **A key chain named for recovery is a master key.** Nothing limits a
  repair by a delay or a veto. No script looks at what a new name
  leads to, and a library refuses only the names it can tell are wrong
  from what it is handed. The key chain of every lower level of
  recovery is one as well: it repairs the levels above it and moves the
  account in one transaction
  ([crates/policy-recovery/docs/security.md](crates/policy-recovery/docs/security.md)).
- **A Schnorr key is no post-quantum key.** The Schnorr sigscheme is
  exactly as strong as an ordinary Kaspa signature
  ([crates/sigscheme-schnorr/docs/security.md](crates/sigscheme-schnorr/docs/security.md)).
  The masked Schnorr sigscheme keeps its key off chain until the spend
  that uses it. From then until that spend confirms, whoever derives the
  secret key from it can spend in its place
  ([crates/sigscheme-schnorr-masked/docs/security.md](crates/sigscheme-schnorr-masked/docs/security.md)).
- **No independent review.** The composition of the scripts was tested
  with concrete transactions, not proven. That a one-time signature
  binds the transaction through the engine's signing hash is an
  argument, not reviewed
  ([crates/sigscheme-ots/docs/security.md](crates/sigscheme-ots/docs/security.md#the-binding-step)).

## Where to read on

| If you want to | Read |
| --- | --- |
| understand the account and the address | [crates/account/README.md](crates/account/README.md) |
| write a controller of your own | [crates/account/docs/types.md](crates/account/docs/types.md) |
| see a one-time signature scheme as a sigscheme | [crates/sigscheme-ots/README.md](crates/sigscheme-ots/README.md) |
| see a key that signs many times as a sigscheme | [crates/sigscheme-schnorr/README.md](crates/sigscheme-schnorr/README.md) |
| see a Schnorr key behind a commitment as a sigscheme | [crates/sigscheme-schnorr-masked/README.md](crates/sigscheme-schnorr-masked/README.md) |
| see recovery as a policy, and chains of it | [crates/policy-recovery/README.md](crates/policy-recovery/README.md) |
| close a slot or an account for good | [crates/policy-closed/README.md](crates/policy-closed/README.md) |
| know what a SPHINCS+ verifier would cost in script | [crates/sigscheme-ots/docs/open-questions.md](crates/sigscheme-ots/docs/open-questions.md#2-a-sphincs-verifier-in-script) |
