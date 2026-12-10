# kaa: account abstraction for Kaspa

kaa is a framework for accounts on Kaspa whose identity outlives their
keys. How a spend is authorized becomes a module: a **sigscheme** that
checks a signature, or a **policy** that combines other modules under a
rule such as recovery. Keys can be rotated, a scheme swapped for another
and a lost key replaced, while the account keeps its address and
everything it holds.

kaa needs no protocol change of its own. It uses Kaspa's covenant rules
([KIP-20](https://github.com/kaspanet/kips/blob/master/kip-0020.md)) as
they are: addresses are ordinary P2SH addresses, funds are ordinary
UTXOs, and a payment is one ordinary transaction. What changes is how a
spend is authorized. Instead of a signature check in the coin's script,
a chain of requirements leads from the coin to its account and from the
account to its controller, and the controller authenticates the
transaction.

> **Status: experimental research code.** Not audited, not for real
> funds, not deployed. Every transaction here runs locally in Rusty
> Kaspa's script engine at the [pinned versions](docs/building.md#pinned-versions),
> with covenant rules on; none has been submitted to a node. Nothing
> here is a claim that any signature scheme is post-quantum secure.

## Why

On Kaspa today an address names a lock: a key, or the hash of a script.
Another key is another address. That works for a key that can sign
forever. Some post-quantum signature schemes cannot: hash-based one-time
and few-time keys are stateful, and a one-time key signs exactly once.
If the address is the key, every spend ends at a new address: every
sender has to learn it, and what is left at the old one has to be moved.

So an account needs an identity on chain that does not depend on its
key, and the signature scheme should be a replaceable part of it rather
than the account itself. [Motivation](docs/motivation.md) sets out the
requirements and the trade-offs.

## How it works

An output can carry a **covenant ID**, which consensus derives when the
covenant starts. When such an output is spent, the output that continues
it is bound to that input and carries the same ID: it is the input's
**successor**. A script can read the covenant ID of every input of its
transaction. The account, its controller and every policy described
below are covenants of this kind, and each comes back as exactly one
successor.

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

The account holds no key and checks no signature. Its state is a single
covenant ID: that of its **controller**, another output. The account is
spent only with its controller at the input right after it, and comes
back as it was, except that it may come to name another controller.

![An asset requires the account, and the account requires its controller](docs/images/controller.svg)

So every spend of an asset brings in the account, and the account brings
in its controller. Details:
[the account](crates/account/README.md#the-account).

### The controller decides

The controller's script decides whether a transaction is fine. It must
authenticate everything the transaction does with what the account
holds: which assets leave and where they go, and what the account and
every controller in the transaction hold next. A signature over the
whole transaction does all of that. The account trusts its controller
completely: **an account whose opening was checked is exactly as sound
as the controller it names.** The account's script cannot check its
own opening: a script runs when its output is spent, not when it is
created, and an account can be funded from any output. So whoever relies
on an account ID checks the transaction that opened it
([opening an account](crates/account/README.md#opening-an-account)).

![A payment, and which script checks what](docs/images/transaction.svg)

Outputs can stand in any order: each script finds its successor by its
binding, not by its place. Details:
[what a controller owes the framework](crates/account/docs/controllers.md#what-a-controller-owes).

### Two kinds of controller

- A **sigscheme** checks a signature. It names no other controller and
  decides by itself.
- A **policy** checks no signature and names other controllers, or
  none. It is spent only **beside** a controller it names, that is, in
  the same transaction at any input, and adds a rule of its own.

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

### Example: the recovery policy

The recovery policy names a spend controller and a recovery controller,
and has one path for each:

- On its **spend path** it is spent beside the spend controller. It
  comes back as it was, and so does the input right before it. In a
  payment that input is the account, which stands right before the
  controller it names, so the account keeps naming the policy. Whoever holds the spend
  controller pays, but cannot change the policy or the controller the
  account names.
- On its **recovery path** it is spent beside the recovery controller
  and comes back holding the two names its witness gives. Such a
  transaction is a **repair**. The recovery path checks nothing else:
  whoever holds the recovery controller holds the account. The account
  need not be in the transaction.

![The spend path and the recovery path of the recovery policy](docs/images/recovery.svg)

A spend controller that can sign no more is replaced through the
recovery path, and the account and its assets stay where they are.
Details: [kaa-policy-recovery](crates/policy-recovery/README.md).

### Policies compose

A policy names controllers, and a policy is a controller, so policies
nest. An account names the controller at the top of a tree, and each
policy names the controllers below it. Every branch ends in a sigscheme
or in a policy that names nothing. A recovery controller that is itself
a recovery policy gives a chain of recovery, each policy in it a
**level**. The spend controller of every lower level can repair the
levels above it, so it holds the account as well. The closed policy
ends a chain.

![A tree of controllers: an account, two recovery policies, two sigschemes and the closed policy](docs/images/composition.svg)

A transaction spends the outputs along one path through the tree, and
only those. Each controller is an output of its own, and like every
P2SH output its script is revealed only when it is spent. A controller
on another path adds nothing to the transaction, however large its
script.

![Only the path a transaction takes is in it: a payment and a repair](docs/images/paths.svg)

So a payment never carries the recovery side, and a recovery mechanism
can be as large as it needs to be without making everyday spends more
expensive. With the one-time-signature sigscheme, a payment behind the
recovery policy is 9,929 bytes, against 9,544 when the account names the
sigscheme directly. The 385 bytes are the recovery policy itself,
whatever its recovery controller is.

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

## Costs and trade-offs

A payment of one coin to one payee, with change, by an account that
names:

| Controller | Inputs | Transaction bytes | Relay fee floor (sompi) |
| --- | ---: | ---: | ---: |
| the Schnorr sigscheme | 3 | 1,029 | 349,900 |
| the masked Schnorr sigscheme | 3 | 1,088 | 355,800 |
| the one-time-signature sigscheme | 3 | 9,544 | 1,908,800 |
| a recovery policy, the one-time-signature sigscheme spending | 4 | 9,929 | 1,985,800 |

Under every controller the account adds 187 witness bytes and each coin
65; the rest is the controller's. Beyond bytes:

- **One spend at a time.** Every spend consumes the account's output, so
  the spends of one account follow each other.
- **The controller is trusted completely.** The account checks no
  signature.
- **The opening is checked off chain**, because the account's script
  does not run when the account is created.
- **A reserve** stays in the account and in each controller, and every
  spend returns it. Below a few KAS, storage mass raises the fee of
  every payment.

[Motivation](docs/motivation.md) explains each.

## Security and open questions

Each crate's `docs/security.md` states what it guarantees, the tests
that show it, what it assumes and what is not verified, starting with
[kaa-account's](crates/account/docs/security.md). Open questions are
kept per crate. Those of the framework are
[kaa-account's](crates/account/docs/open-questions.md), among them how
a wallet that holds only an account ID finds the live account after a
restore, and how a light client learns that an address belongs to a
well-formed account.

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
[Argent](https://github.com/argent-lang/argent), which compiles them to
Silverscript, checked in beside each script. The libraries are in Rust.

## Build

```sh
git clone --recurse-submodules https://github.com/hmoog/kaa
cd kaa
cargo test --workspace
```

The first build compiles Rusty Kaspa's script engine and takes several
minutes. [Building, walkthroughs and pinned versions](docs/building.md).
