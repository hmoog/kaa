# kaa: account abstraction for Kaspa

kaa is a framework for accounts on Kaspa whose identity outlives their
keys. How a spend is authorized becomes a module: a **sigscheme** that
checks a signature, or a **policy** that combines other modules under a
rule such as recovery. Keys can be rotated, schemes replaced and a lost
key replaced, while the account keeps its address and everything it
holds.

kaa changes nothing about the protocol. It uses Kaspa's covenant rules
as they are: addresses are ordinary P2SH addresses, funds are ordinary
UTXOs, and a payment is one ordinary transaction.

> **Status: experimental research code.** Not audited, not for real
> funds, not deployed. Every transaction here is executed locally in
> Rusty Kaspa's script engine with covenant rules on. Nothing here is a
> claim that any signature scheme is post-quantum secure.

## Why

On Kaspa today an address names a lock: a key, or the hash of a script.
Another key is another address. That works for a key that can sign
forever. Some post-quantum signature schemes cannot: hash-based one-time
and few-time keys are stateful, and a one-time key signs exactly once.
If the address is the key, every payment ends at a new address, and
every sender has to learn it.

So an account needs an identity on chain that does not depend on its
key, and the signature scheme should be a replaceable part of it rather
than the account itself. [Motivation](docs/motivation.md) sets out the
requirements and the trade-offs.

## How it works

kaa builds on Kaspa's covenant rules
([KIP-20](https://github.com/kaspanet/kips/blob/master/kip-0020.md)). An
output can carry a **covenant ID**, which consensus derives when the
covenant starts. When such an output is spent, the output that continues
it is bound to that input and carries the same ID: it is the input's
**successor**. A script can read the covenant ID of every input of its
transaction. The account, its controller and every policy below are
covenants of this kind, and each comes back as exactly one successor.

### An account owns assets

An account is a small output on chain. Its covenant ID is the **account
ID**, fixed when the account is opened and never changed. The account
owns two kinds of assets:

- **KAS**, as coins at the account's address. The address is an ordinary
  P2SH address. Its script holds the account ID and has one rule: the
  coin is spent only in a transaction that also spends the account.
- **KCC-20 tokens**, which name the account ID as their owner. A token
  moves only in a transaction that also spends its owner.

![Coins and token outputs require the account](docs/images/ownership.svg)

Anyone pays the address with any wallet. A payment creates a coin and
touches nothing of the account, so payments never wait for each other
and nothing has to be collected later. Details:
[the address](crates/account/README.md#the-address) and
[tokens](crates/account/docs/tokens.md).

### The account requires its controller

The account holds no key and checks no signature. It holds a single
value: the covenant ID of its **controller**, another output. The
account is spent only with its controller at the input right after it,
so that a policy finds the account it serves at the input right before
its own. The account comes back as it was, except that it may come to
name another controller.

![An asset requires the account, and the account requires its controller](docs/images/controller.svg)

So every spend of an asset brings in the account, and the account brings
in its controller. Details:
[the account](crates/account/README.md#the-account).

### The controller decides

The controller's script decides whether a transaction is fine. It must
authenticate everything the transaction does with what the account
holds: which assets leave and where they go, and what the account and
every controller on its way hold next. A signature over the whole
transaction does all of that. The account trusts its controller
completely: **an account whose opening was checked is exactly as sound
as the controller it names.** No script can check an opening, because a
script runs when its output is spent, not when it is created, so whoever
relies on an account ID checks the transaction that opened it
([opening an account](crates/account/README.md#opening-an-account)).

![A payment, and which script checks what](docs/images/transaction.svg)

Outputs can stand in any order: each script finds its successor by its
binding, not by its place. Details:
[what a controller owes the framework](crates/account/docs/controllers.md#what-a-controller-owes).

### Two kinds of controller

- A **sigscheme** checks a signature. It names no other controller and
  decides by itself.
- A **policy** names other controllers and checks no signature. It is
  spent only in a transaction that also spends a controller it names,
  and adds a rule of its own.

![A controller is a sigscheme or a policy](docs/images/kinds.svg)

This repository has three example sigschemes and two example policies:

| Controller | Kind | What it does |
| --- | --- | --- |
| [One-time signatures](crates/sigscheme-ots/README.md) | sigscheme | Hash-based one-time signatures: every spend uses a key once and installs the next. |
| [Schnorr](crates/sigscheme-schnorr/README.md) | sigscheme | A Schnorr key, as an ordinary Kaspa address has. |
| [Masked Schnorr](crates/sigscheme-schnorr-masked/README.md) | sigscheme | A Schnorr key kept behind a hash until the spend that uses it. |
| [Recovery](crates/policy-recovery/README.md) | policy | A spend controller for payments and a recovery controller that can replace it. |
| [Closed](crates/policy-closed/README.md) | policy | Names nothing and refuses everything: ends a chain of recovery, or closes an account for good. |

Anyone can write and deploy another one. The account and the address do
not change for it.

### Policies compose

A policy names controllers, and a policy is a controller, so policies
nest. An account names the controller at the top of a tree, and each
policy names the controllers below it. Every branch ends in a sigscheme,
or in a policy that names nothing. A transaction spends the outputs
along one path through the tree.

The tree below is built from recovery policies, the example of the next
section. Each names a spend controller for payments and a recovery
controller, which can replace the spend controller in a transaction
called a **repair**.

![A tree of controllers: an account, two recovery policies, two sigschemes and the closed policy](docs/images/composition.svg)

Only the controllers on that path are in the transaction. Each
controller is an output of its own, and like every P2SH output its
script is revealed only when it is spent. A controller on another path
adds nothing to the transaction, however large its script.

![Only the path a transaction takes is in it: a payment and a repair](docs/images/paths.svg)

### Example: the recovery policy

The recovery policy names a spend controller and a recovery controller,
and has one path for each:

- On its **spend path** it is spent beside the spend controller. It
  comes back as it was, and so does the account right before it. Whoever
  holds the spend key pays, but cannot change either.
- On its **recovery path**, in a repair, it is spent beside the recovery
  controller and comes back naming a new spend controller and a new
  recovery controller. The recovery path checks nothing else: whoever
  holds the recovery controller holds the account. The account need not
  be in the transaction.

![The spend path and the recovery path of the recovery policy](docs/images/recovery.svg)

A lost spend key is replaced through the recovery path, and the account
and its assets stay where they are. The recovery controller can itself
be a recovery policy, which gives chains of recovery: the spend
controller of every lower level then holds the account as well. The
closed policy ends a chain.

Payments never carry the recovery side. A recovery mechanism can
therefore be as large as it needs to be without making everyday spends
more expensive. With the one-time-signature sigscheme, whose signature
makes up most of a payment, a payment behind the recovery policy is
9,929 bytes, against 9,544 when the account names
the sigscheme directly. The difference of 385 bytes is the recovery
policy itself, whatever its recovery controller is. Details:
[kaa-policy-recovery](crates/policy-recovery/README.md).

### Keys change, the account stays

A sigscheme keeps its key in its own state, and a spend can install the
next key. The one-time-signature sigscheme does this with every spend.
The sigscheme keeps its covenant ID, so the account sees no change.

![Rotating a key](docs/images/rotation.svg)

An account can also come to name another controller, for example a new
sigscheme or a policy. The new controller is opened first, and the
wallet verifies its opening, because the account trusts whatever it
names. The current controller approves the change like any other part
of a transaction. The account ID, the address and every asset stay.

![Changing the controller](docs/images/move.svg)

### What changes

Only how a spend is authorized. Instead of a signature check in the
coin's script, a chain of requirements leads from the coin to the
account to its controller, and the controller authenticates the
transaction. Coins stay ordinary UTXOs at an ordinary P2SH address,
every transaction is an ordinary Kaspa transaction, and the covenant
rules are used as they are.

## Goals

- **Ordinary transactions.** A payment is one transaction, signed over
  exactly what it does. Nobody completes or changes it afterwards.
- **Parallel receives.** Paying an account never touches the account,
  so payments never contend and nothing has to be swept in later.
- **Composable transactions.** Several accounts in one transaction,
  outputs in any order, and no limit on inputs or outputs from script
  loops.
- **Modularity.** Anyone can deploy a sigscheme or a policy without
  changing the framework.
- **Wallet neutrality.** Senders need nothing new. Owners drive every
  sigscheme and policy through one library interface.

The price: an account spends one transaction at a time, the account and
its controller are inputs of every spend, and an account's opening is
verified off chain, because no script runs when an output is created.
[Motivation](docs/motivation.md) explains each.

## This repository

| Folder | Crate | What it is |
| --- | --- | --- |
| [`crates/account`](crates/account/README.md) | `kaa-account` | The framework: the account and address scripts, and the library wallets build transactions with. |
| [`crates/sigscheme-ots`](crates/sigscheme-ots/README.md) | `kaa-sigscheme-ots` | Example sigscheme: hash-based one-time signatures. |
| [`crates/sigscheme-schnorr`](crates/sigscheme-schnorr/README.md) | `kaa-sigscheme-schnorr` | Example sigscheme: a Schnorr key. |
| [`crates/sigscheme-schnorr-masked`](crates/sigscheme-schnorr-masked/README.md) | `kaa-sigscheme-schnorr-masked` | Example sigscheme: a Schnorr key behind a hash. |
| [`crates/policy-recovery`](crates/policy-recovery/README.md) | `kaa-policy-recovery` | Example policy: recovery. |
| [`crates/policy-closed`](crates/policy-closed/README.md) | `kaa-policy-closed` | Example policy: closed for good. |
| `upstream/` | | Argent and the KCC-20 reference token, as submodules. |
| [`docs/`](docs/README.md) | | Motivation, building, the README figures, and the tools that write figures and check the documents. |

Every library depends on `kaa-account` alone. The scripts are written in
[Argent](https://github.com/argent-lang/argent), the libraries in Rust.

## Build

```sh
git clone --recurse-submodules https://github.com/hmoog/kaa
cd kaa
cargo test --workspace
```

The first build compiles Rusty Kaspa's script engine and takes several
minutes. [Building, walkthroughs and pinned versions](docs/building.md).
