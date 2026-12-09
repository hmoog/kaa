# kaa: account abstraction for Kaspa

kaa is short for Kaspa account abstraction. It is a small framework on
Kaspa's covenants that separates what an account is from who may spend
it, with two example controllers.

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

![An account, its controller and what it holds](account/docs/images/account.svg)

## What is in this repository

One Cargo workspace with five packages. A package is named after its
folder: `kaa-account` is `account/`, and `kaa-controller-ots` is
`controller/ots/`.

| Folder | Package | What it is |
| --- | --- | --- |
| [`account/`](account/README.md) | `kaa-account` | The framework. Two scripts, the account (153 bytes) and the asset (59 bytes), and the library a wallet builds transactions with, including the spend builder the three signing libraries share. An account holds KAS and KCC-20 tokens. The [guide for type authors](account/docs/types.md) says what a controller owes the framework. |
| [`controller/ots/`](controller/ots/README.md) | `kaa-controller-ots` | A controller that verifies hash-based one-time signatures, with the signature scheme of kaspa-ots-chain. One signature covers the whole transaction. It comes with a signing journal that releases one message per key. |
| [`controller/schnorr/`](controller/schnorr/README.md) | `kaa-controller-schnorr` | A controller that holds one x-only public key and is spent only under a BIP-340 signature by it over the engine's signing hash of its input, hash type "all", which the script fixes. The witness names the next key, which may be the same. One signature covers the whole transaction, the account included, without the script reading the account. |
| [`controller/masked-schnorr/`](controller/masked-schnorr/README.md) | `kaa-controller-masked-schnorr` | A controller that holds a BLAKE3 commitment to a Schnorr key instead of the key. A spend reveals the key, carries one BIP-340 signature by it over the whole transaction, and installs the commitment to another key. The key is not on chain until the spend that uses it. |
| [`controller/recoverable/`](controller/recoverable/README.md) | `kaa-controller-recoverable` | A controller that holds no key. It names a spend controller and a recovery controller and is spent only beside one of them. Such controllers nest, which gives chains of recoveries. |
| `upstream/` | none | The three projects this one builds on, as git submodules at pinned commits. Nothing in them is changed. |
| [`tools/`](tools/README.md) | none | The scripts that write the figures, and the script that checks the links and the cited test names of the documents. |

The two controllers are examples. Neither is part of the framework, and
neither library depends on the other. Somebody else's controller is a
package of its own that depends on `kaa-account`.

## How the pieces compose

The framework has two words for controllers
([account/docs/types.md](account/docs/types.md#endpoints-and-steps)):

- An **endpoint** names nobody and decides by itself. The
  one-time-signature controller and the two Schnorr controllers are
  endpoints.
- A **step** stands between the account and an endpoint. It checks no
  signature and asks for the output it names among the inputs. The
  recoverable controller is one.

An account names an endpoint directly, or it names a step that leads to
one.

![Where the one-time-signature controller stands: right after the account when the account names it, or one input further back for each step between the account and it.](controller/ots/docs/images/composition.svg)

A recoverable controller has two slots. On its spend path it asks for
the output it names for spending and returns the account as it was. On
its recovery path it asks for the output it names for recovery and comes
back holding two new names. What it names for recovery can be another
recoverable controller, so a stopped key chain is repaired from the
level below.

![Three levels of recoverable controllers and the inputs of the two repairs the walkthrough runs.](controller/recoverable/docs/images/repair.svg)

## Get it and build it

The upstream projects are submodules. Clone with them:

```sh
git clone --recurse-submodules <this repository>
```

In a clone made without them, `git submodule update --init` fetches
them.

From the root:

```sh
cargo test --workspace                                # 345 tests
cargo run -p kaa-controller-ots --bin demo            # a walkthrough of nine steps
cargo run -p kaa-controller-ots --bin bench           # the tables of controller/ots/docs/measurements.md
cargo run -p kaa-controller-recoverable --example chain   # three levels, two repairs
```

Inside a package folder, `cargo test` runs that package alone: 55 tests
in `account/`, 122 in `controller/ots/`, 82 in
`controller/recoverable/`, 42 in `controller/schnorr/` and 44 in
`controller/masked-schnorr/`. The first build takes several minutes,
because it compiles Rusty Kaspa's script engine. Every key and coin in
the tests, the demo and the example is a public test value, and nothing
is submitted anywhere.

`cargo fmt` formats the five packages. Do not run it with `--all`:
that also rewrites the path dependencies under `upstream/`.

## Pinned versions

| Pinned | Version |
| --- | --- |
| Argent (compiler and runtime) | submodule `upstream/argent-lang/argent` at commit `427df7f` of `github.com/argent-lang/argent` |
| kaspa-ots-chain (verifier, signer, link rule) | submodule `upstream/kaspa-ots-chain` at commit `1ceab42` of `github.com/michaelsutton/kaspa-ots-chain`. Its `contracts/ots.ag` has BLAKE3 `d45dfe8a17ce2f9a2f0e6915443a8f03a8d6b082b7a99f822eef728c8fb1f0db`. |
| KCC-20 reference token (tests, demo and benchmark only) | submodule `upstream/kcc20-reference` at commit `27f8403` of `github.com/argent-lang/kcc20-reference`. Its public-mint program is compiled from source and taken only if it is the published program byte for byte. |
| `kaspa-consensus-core`, `kaspa-addresses`, `kaspa-txscript-errors` | `=2.1.0` |
| `kaspa-txscript` | `=2.2.0` |
| `silverscript-abi` | `=1.0.2` |
| `blake3` | `1.8.5` |
| `secp256k1` (the helper signature of `kaa-controller-ots`, the signatures of `kaa-controller-schnorr` and `kaa-controller-masked-schnorr`, and tests) | `0.29` |
| Rust | 1.94.0 or later, edition 2024 (developed with 1.100.0) |

The versions stand once, in the [workspace manifest](Cargo.toml), and
one `Cargo.lock` is checked in. Argent and kaspa-ots-chain are path
dependencies into `upstream/`. kaspa-ots-chain's own manifest looks for
Argent beside itself, which is why the two cannot be fetched by cargo
and stand under `upstream/` in that layout.

Tests fail if the upstream verifier file is not the one at the pinned
commit, or if a checked-in generated script is not what the pinned
compiler produces (`tests/generated.rs` in each package).

## What it costs

Measured offline, in the script engine. Throughput cannot be inferred
from size alone: see
[controller/ots/docs/measurements.md](controller/ots/docs/measurements.md).

| Transaction | Bytes |
| --- | ---: |
| A payment of one asset, the one-time-signature controller named by the account | 9,603 |
| The same payment behind one recoverable controller | 9,998 |
| The same payment from kaspa-ots-chain's vault, for comparison | 9,530 |
| A payment of one asset, the Schnorr controller named by the account | 1,041 |
| A payment of one asset, the masked Schnorr controller named by the account | 1,122 |
| Level 2 repairs level 1 | 10,407 |
| Level 3 repairs levels 1 and 2 | 10,868 |

The first and the third row are the output of the benchmark. The two
Schnorr payments are asserted by `what_the_reference_payment_costs` in
[controller/schnorr/tests/measurements.rs](controller/schnorr/tests/measurements.rs)
and in
[controller/masked-schnorr/tests/measure.rs](controller/masked-schnorr/tests/measure.rs).
The others are asserted by `what_a_repair_costs` in
[controller/recoverable/tests/signed_chain.rs](controller/recoverable/tests/signed_chain.rs).

## Limits

Each package states its own in full. The ones that matter first:

- **Local execution only.** Mempool policy, relay and reorganizations
  are not exercised.
- **An account is exactly as sound as the controller it names.** The
  framework checks no signature
  ([account/docs/security.md](account/docs/security.md)).
- **A one-time key signs once.** A transaction that never confirms uses
  up its key. For an account that names the one-time-signature
  controller directly, a stopped key chain is the end of the account
  ([controller/ots/docs/security.md](controller/ots/docs/security.md)).
- **A key chain named for recovery is a master key.** Nothing limits a
  repair by a delay or a veto. No script looks at what a new name
  leads to, and a library refuses only the names it can tell are wrong
  from what it is handed. The key chain of every lower level of
  recovery is one as well: it repairs the levels above it and moves the
  account in one transaction
  ([controller/recoverable/docs/security.md](controller/recoverable/docs/security.md)).
- **A Schnorr key is no post-quantum key.** The Schnorr controller is
  exactly as strong as an ordinary Kaspa signature
  ([controller/schnorr/docs/security.md](controller/schnorr/docs/security.md)).
  The masked Schnorr controller keeps its key off chain until the spend
  that uses it. From then until that spend confirms, whoever derives the
  secret key from it can spend in its place
  ([controller/masked-schnorr/docs/security.md](controller/masked-schnorr/docs/security.md)).
- **No independent review.** The composition of the scripts was tested
  with concrete transactions, not proven. That a one-time signature
  binds the transaction through the engine's signing hash is an
  argument, not reviewed
  ([controller/ots/docs/security.md](controller/ots/docs/security.md#the-binding-step)).

## Where to read on

| If you want to | Read |
| --- | --- |
| understand the account and the asset | [account/README.md](account/README.md) |
| write a controller of your own | [account/docs/types.md](account/docs/types.md) |
| see a signature scheme as a controller | [controller/ots/README.md](controller/ots/README.md) |
| see a key that signs many times as a controller | [controller/schnorr/README.md](controller/schnorr/README.md) |
| see a Schnorr key behind a commitment as a controller | [controller/masked-schnorr/README.md](controller/masked-schnorr/README.md) |
| see recovery as a controller, and chains of it | [controller/recoverable/README.md](controller/recoverable/README.md) |
| know what a SPHINCS+ verifier would cost in script | [controller/ots/docs/open-questions.md](controller/ots/docs/open-questions.md#2-a-sphincs-verifier-in-script) |
