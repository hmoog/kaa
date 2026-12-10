# kaa: account abstraction for Kaspa

kaa gives a Kaspa account an identity on chain that outlives its keys.
The signature scheme becomes a module: it can be rotated, replaced or put
behind a recovery rule, while the account keeps its address and
everything it holds.

> **Status: experimental research code.** Not audited, not for real
> funds, not deployed. Every transaction here is executed locally in
> Rusty Kaspa's script engine with covenant rules on. Nothing here is a
> claim that any signature scheme is post-quantum secure.

## Why

On Kaspa today an address is a key. That works for a key that can sign
forever. Many post-quantum signature schemes cannot: they are stateful,
and hash-based one-time signatures need a new key for every spend. If
the address is the key, the address changes with every payment, and
every sender has to learn the new one.

kaa separates the account from the key, without changing how Kaspa
transactions work: senders pay an ordinary address, the owner signs one
ordinary transaction, and a wallet supports a new scheme by adding a
module, not a new processing pipeline. [Motivation and goals](docs/motivation.md).

## The idea

An ordinary address ties three things together. kaa keeps them apart:

```mermaid
flowchart LR
    coins["<b>Funds</b><br/>coins at the account's address"]
    account["<b>Identity</b><br/>the account: a fixed ID<br/>that names one controller"]
    controller["<b>Authority</b><br/>the controller:<br/>decides every spend"]
    coins -- "move only with" --> account
    account -- "names" --> controller
    classDef fund fill:#eef0f3,stroke:#6b7280,color:#111
    classDef acc fill:#dbe8fb,stroke:#1d4ed8,color:#111
    classDef ctl fill:#fdf0d5,stroke:#b45309,color:#111
    class coins fund
    class account acc
    class controller ctl
```

- **Funds** sit at an ordinary address derived from the account ID.
  Receiving never touches the account.
- **Identity** is the account: one small output whose ID never changes.
- **Authority** is the controller the account names. A controller is a
  **sigscheme**, which checks a signature, or a **policy**, which
  combines other controllers under a rule such as recovery.

Nothing about the protocol changes. The address is an ordinary P2SH
address, funds are ordinary UTXOs, and transactions use Kaspa's covenant
rules as they are. The only difference is what unlocks a coin: instead
of a signature check, its script requires the account in the same
transaction, and the account requires its controller, which
authenticates the transaction.

## Goals

- **Ordinary transactions.** A payment is one transaction, signed over
  exactly what it does. No intents, no malleability, no inbox to sweep.
- **Parallel receives.** Paying an account is a plain payment to its
  address. Any number of payers can pay at once.
- **Composable transactions.** Several accounts in one transaction,
  outputs in any order, no limit on inputs or outputs from script loops.
- **Modularity.** Anyone can deploy a sigscheme or a policy. The
  framework does not change.
- **Wallet neutrality.** Senders need nothing new. Owners use one library
  interface for every sigscheme and policy.

## How it works

The [design](docs/design.md) explains the account, the address, a
transaction, and how controllers are changed and combined, one concept
at a time.

## This repository

| Crate | What it is |
| --- | --- |
| [`kaa-account`](crates/account/README.md) | The framework: the account and address scripts, and the library wallets build transactions with. |
| [`kaa-sigscheme-ots`](crates/sigscheme-ots/README.md) | Example sigscheme: hash-based one-time signatures. |
| [`kaa-sigscheme-schnorr`](crates/sigscheme-schnorr/README.md) | Example sigscheme: a Schnorr key. |
| [`kaa-sigscheme-schnorr-masked`](crates/sigscheme-schnorr-masked/README.md) | Example sigscheme: a Schnorr key kept behind a commitment until it signs. |
| [`kaa-policy-recovery`](crates/policy-recovery/README.md) | Example policy: a spend controller and a recovery controller. |
| [`kaa-policy-closed`](crates/policy-closed/README.md) | Example policy: refuses everything, to close a slot or an account for good. |

The scripts are written in [Argent](https://github.com/argent-lang/argent),
the libraries in Rust.

## Build

```sh
git clone --recurse-submodules https://github.com/hmoog/kaa
cd kaa
cargo test --workspace
```

The first build compiles Rusty Kaspa's script engine and takes several
minutes. [Building and pinned versions](docs/building.md).
