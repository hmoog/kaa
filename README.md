# KAA: Kaspa Account Abstraction

KAA is a framework for accounts on Kaspa whose identity outlives their
keys. How a spend is authorized becomes a module, the account's
**controller**: a **sigscheme** that checks a signature, or a
**policy** that names other controllers under a rule such as
recovery. Keys can be rotated, a scheme swapped for another and, behind
a recovery policy, a lost key replaced, while the account keeps its
address and everything it holds.

KAA needs no protocol change of its own. It uses Kaspa's covenant rules
([KIP-20](https://github.com/kaspanet/kips/blob/master/kip-0020.md)) as
they are: addresses are ordinary P2SH addresses, funds are ordinary
UTXOs, and a payment is one ordinary transaction. What changes is how a
spend is authorized. Instead of a signature check in the coin's script,
a chain of requirements leads from the coin to its account and from the
account to its controller, and the controller authenticates the
transaction.

The proposal is the framework: the account, its address, and what a
controller owes them. It fixes no signature scheme. The sigschemes and
the policy in this repository are [examples](#examples) built on it.

> **Status: experimental research code.** Not audited, not for real
> funds, not deployed. Every transaction here runs locally in Rusty
> Kaspa's script engine at the [pinned versions](docs/building.md#pinned-versions),
> with covenant rules on; none has been submitted to a node. The
> sigschemes are examples: designing signature schemes is not the aim,
> and nothing here is a claim that any of them is post-quantum secure.

## Why

On Kaspa today an address names a lock: a key, or the hash of a script.
Another key is another address, and so is another signature scheme.
That works while a key can sign forever and the scheme never changes.
Post-quantum signatures can change both. A hash-based one-time key signs
exactly once, so every spend needs a new key. And the move from Schnorr
to a post-quantum scheme, or later from one such scheme to a better
one, is a change of scheme. If the address is the lock, each such change
ends at a new address: every sender has to learn it, and what is left
at the old one has to be moved.

So an account needs an identity on chain that depends neither on its
key nor on its scheme, and the signature scheme should be a replaceable
part of the account rather than the account itself.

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
[the address](core/account/README.md#the-address) and
[tokens](devkit/argent/docs/tokens.md).

### The account requires its controller

The account holds no key and checks no signature. Its state is a single
covenant ID: that of its controller, another output. The account is
spent only **beside** its controller, that is, in the same transaction
at any input, and comes back as it was, except that it may come to name
another controller. Or it closes: its witness names no controller, and
it does not come back.

The account also tells its controller what it does. The controller's
witness (the data its input carries) starts with a **caller reference**
to the account: the input the account stands at, and whether the account
is changed or only spent. The account is changed when it comes to name
another controller or closes. So a controller reads which input relies
on it and for what, and answers one caller in a transaction.

![An asset requires the account, and the account requires its controller](docs/images/controller.svg)

So every spend of an asset brings in the account, and the account brings
in its controller. Details:
[the account](core/account/README.md#the-account).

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
on an account ID checks the transaction that opened it, and the openings
of the controller it names and of every controller below that
([opening an account](core/account/README.md#opening-an-account)).

![A payment, and which script checks what](docs/images/transaction.svg)

Inputs and outputs can stand in any order: each script finds a
controller by its covenant ID and its successor by its binding, not by
their places. Details:
[what a controller owes the framework](core/account/docs/controllers.md#what-a-controller-owes).

### Two kinds of controller

- A **sigscheme** checks a signature. It names no other controller and
  decides by itself.
- A **policy** checks no signature and names other controllers, or none.
  It asks one of them as an account asks its controller: that controller
  is in the transaction and receives the reference to the policy. The
  policy adds a rule of its own, such as which callers it answers.
  Authenticating the transaction falls to the sigscheme it leads to.

![A controller is a sigscheme or a policy](docs/images/kinds.svg)

Anyone can write and deploy a controller of either kind
([writing a controller](core/account/docs/controllers.md)). The
account and the address do not change for it. This repository has three
sigschemes and a policy as [examples](#examples).

### Keys change, the account stays

A sigscheme keeps its key in its own state, and a spend can install the
next key. A one-time-signature sigscheme does this with every spend.
The sigscheme keeps its covenant ID, so the account sees no change.

![Rotating a key](docs/images/rotation.svg)

An account can also come to name another controller, for example a new
sigscheme or a policy. The new controller is opened first, and the
wallet verifies its opening, because the account trusts whatever it
names. The current controller approves the change like any other part
of a transaction. The account ID, the address and every asset stay.

![Changing the controller](docs/images/move.svg)

### Policies compose

A policy names controllers, and a policy is a controller, so policies
nest. An account names the controller at the top of a tree, and each
policy names the controllers below it. Every branch ends in a sigscheme,
or in a slot that names nothing.

A transaction spends the outputs along one path through the tree, and
only those. Each controller is an output of its own, and like every
P2SH output its script is revealed only when it is spent. A controller
on another path adds nothing to the transaction, however large its
script. So a branch that is rarely taken, such as recovery, can be as
large as it needs to be, and a payment never carries it: the
[recovery policy](#the-recovery-policy) shows both.

## Goals

- **Ordinary transactions.** A payment is one transaction, signed over
  exactly what it does. Nobody completes or changes it afterwards.
- **Parallel receives.** Paying an account never touches the account,
  so payments never contend and nothing has to be swept in later.
- **Composable transactions.** Several accounts in one transaction,
  inputs and outputs in any order, and no limit on inputs or outputs
  from script loops.
- **Modularity.** Anyone can deploy a sigscheme or a policy without
  changing the framework.
- **Wallet neutrality.** Senders need nothing new. Owners drive every
  sigscheme and policy through one library interface.

## Trade-offs

The framework's share of a payment is the account's witness, 124 bytes,
and each coin's, 35. The controller's witness comes on top
([what the examples cost](#what-a-payment-costs)). Beyond bytes:

- **One spend at a time.** Every spend consumes the account's output, so
  the spends of one account follow each other. Several payments fit
  into one transaction.
- **The controller is trusted completely.** The account checks no
  signature and has no way out past its controller: an account whose
  controller can sign no more, with no recovery policy above it, is
  frozen with everything it holds.
- **A signed transaction that never confirms** wastes its signature,
  for example when one of its inputs is reorganized away. For a
  one-time key that uses the key up. Signing less than the whole
  transaction would spare the signature when the lost input is one it
  leaves open, but every transaction would become malleable, and the script would have to prove that whatever
  was added takes nothing of the account
  ([the options](examples/sigscheme/ots/docs/open-questions.md#1-a-transaction-that-never-confirms)).
- **The opening is checked off chain**, because the account's script
  does not run when the account is created.
- **A reserve** stays in the account and in each controller: each comes
  back as an output in every spend. No script here has a rule on its
  own value, so whoever approves the spend decides it like every other
  amount. The account's reserve is released when the account closes. A
  controller's script here has no entry that closes it, so a controller
  that is replaced keeps what it holds. The smaller the reserve, the
  larger the storage mass, Kaspa's charge on small outputs
  ([KIP-9](https://github.com/kaspanet/kips/blob/master/kip-0009.md)).
  Once it outweighs a payment's other masses it sets the fee: for the
  one-time-signature sigscheme somewhere between a reserve of 20 KAS and
  one of 10 KAS
  ([measured](examples/sigscheme/ots/docs/costs.md#the-reserve)), for
  lighter controllers already at a larger reserve.

## Security and open questions

The account and the address check no signature: every assumption about
signatures lives in a controller. Each crate states what it guarantees,
the tests that show it, what it assumes and what is not verified, in
its `docs/security.md`, starting with
[kaa-core-account's](core/account/docs/security.md). The points to weigh
first:

| Point | Where |
| --- | --- |
| Nothing on chain checks an opening. A wallet checks it, for the account and every controller it leads to. | [kaa-core-account](core/account/README.md#opening-an-account) |
| Every property is shown by concrete transactions in a local script engine: tested, not proven, and never run on a node. | Each crate's security document |

The open questions of the framework are
[kaa-core-account's](core/account/docs/open-questions.md), among them how
a wallet that holds only an account ID finds the live account after a
restore, and how a light client learns that an address belongs to a
well-formed account.

## Examples

Four sigschemes and a policy show the framework at work. They are no
part of the proposal.

| Controller | Kind | What it does |
| --- | --- | --- |
| [One-time signatures](examples/sigscheme/ots/README.md) | sigscheme | Hash-based one-time signatures, WOTS+C, which the script engine verifies: every spend uses a key once and installs the next. |
| [SLH-DSA](examples/sigscheme/slh-dsa/README.md) | sigscheme | Stateless hash-based signatures, SLH-DSA-SHA2-128s of FIPS 205, which the script engine verifies: a key signs any number of spends. |
| [Schnorr](examples/sigscheme/schnorr/README.md) | sigscheme | A Schnorr key, as an ordinary Kaspa address has. |
| [Masked Schnorr](examples/sigscheme/schnorr-masked/README.md) | sigscheme | A Schnorr key kept behind a hash until the spend that uses it. |
| [Recovery](examples/policy/recovery/README.md) | policy | A spend controller for payments and a recovery controller that can replace it. |

### The recovery policy

The recovery policy names a spend controller and a recovery controller,
and has one path for each:

- On its **spend path** it asks the spend controller, and only for a
  caller that is only spent. It comes back as it was. So whoever holds
  the spend controller pays, but cannot change the policy, make the
  account name another controller or close it.
- On its **recovery path** it asks the recovery controller, for any
  caller, and comes back holding the two names its
  witness gives. It asks about a change if it comes back holding other
  names or its caller is changed, and about a spend otherwise. A
  transaction that changes the names is a **repair**. The recovery path
  asks nothing more: whoever holds the recovery controller holds the
  account. The account need not be in a repair.

![The spend path and the recovery path of the recovery policy](docs/images/recovery.svg)

A spend controller that can sign no more is replaced through the
recovery path, and the account and its assets stay where they are. The
recovery slot may also name no recovery controller: not yet, and then
the spend controller takes the recovery path as well until it names one,
or never, and then the recovery path never opens.

A recovery controller that is itself a recovery policy gives a chain of
recovery, each policy in it a **level**. Asked about a spend, a lower
level takes its spend path: its spend controller pays from the account
when the one above it can sign no more, and changes nothing. Asked about
a change, it takes its recovery path and asks the controller below it in
turn. So each level adds one more controller that spends, and a chain
has one controller that changes things: the recovery controller of its
last level. A chain whose last level names no recovery controller, ever,
is never changed.

![A tree of controllers: an account, two recovery policies and three sigschemes. The lower recovery policy names a sigscheme for recovery.](docs/images/composition.svg)

A payment takes the spend path and a repair the recovery path, and each
carries only the controllers on its own path.

![Only the path a transaction takes is in it: a payment and a repair](docs/images/paths.svg)

So a payment never carries the recovery side: it pays only for the
recovery policy itself, one input and 426 bytes, whatever its recovery
controller is ([costs](#what-a-payment-costs)). Details:
[kaa-examples-policy-recovery-contract](examples/policy/recovery/README.md).

### What a payment costs

A payment of one coin to one payee, with change, by an account that
names the controller below, the account and each controller holding a
reserve of 20 KAS:

| Controller | Inputs | Transaction bytes | Relay fee floor (sompi) |
| --- | ---: | ---: | ---: |
| the Schnorr sigscheme | 3 | 940 | 341,000 |
| the masked Schnorr sigscheme | 3 | 999 | 346,900 |
| the one-time-signature sigscheme | 3 | 2,607 | 521,400 |
| the SLH-DSA sigscheme | 3 | 8,736 | 1,747,200 |
| a recovery policy, with the one-time-signature sigscheme in its spend slot | 4 | 3,033 | 606,600 |

Every row carries the framework's share and 535 bytes of outpoints,
outputs and framing. The rest is the controller's: a witness of 246
bytes for the Schnorr sigscheme, 305 for the masked one, 1,913 for the
one-time-signature sigscheme and 8,042 for the SLH-DSA sigscheme, and
426 bytes more for a recovery policy in front of the
one-time-signature sigscheme. Each controller's witness starts with
the three bytes of the reference to its caller.

### What to weigh

| Point | Where |
| --- | --- |
| The one-time-signature sigscheme takes the transaction's signing hash with `OpSigHash` and has the engine verify its signature with `OpWotsC`, and the SLH-DSA sigscheme does the same with `OpSphincs`: three opcodes of Rusty Kaspa's branch `pq`. No release of Kaspa holds them and only testnet 14 activates them: on any other network the scripts fail, and a sigscheme opened there cannot be spent. | [The opcodes of the branch `pq`](examples/sigscheme/ots/docs/open-questions.md#7-the-opcodes-of-the-branch-pq) |
| The signing journal of a one-time-signature sigscheme must never be restored from an older copy or run twice. | [The signing journal](examples/sigscheme/ots/docs/journal.md#what-it-does-not) |
| The recovery controller of the last level holds the account, with no delay and no veto, and the spend controller of every level spends what the account holds. | [kaa-examples-policy-recovery-contract](examples/policy/recovery/README.md#limits) |

The open questions of a signature scheme start with
[the one-time-signature sigscheme's](examples/sigscheme/ots/docs/open-questions.md):
what becomes of a one-time key whose transaction never confirms, and
when the opcodes of the hash-based sigschemes reach a release of Kaspa.

## This repository

The framework is `core/` and `devkit/`: the core is what runs on chain,
and the devkit is what wallets and controllers build with. Each crate is
`kaa-` and its folder path.

| Folder | Crate | What it is |
| --- | --- | --- |
| [`core/account`](core/account/README.md) | `kaa-core-account` | The account script and the address script, `Account` and `Address`, without `std`, for a zkVM too. |
| [`core/txscript`](core/txscript/README.md) | `kaa-core-txscript` | Kaspa's transaction scripts, written without `std`: the opcodes, an assembler that writes script code out at compile time, in which the account is written, and pay to script hash. |
| [`devkit/wallet`](devkit/wallet/README.md) | `kaa-devkit-wallet` | What a wallet holds of an account and checks before it signs, without Argent. |
| [`devkit/argent`](devkit/argent/README.md) | `kaa-devkit-argent` | The kit wallets and controllers build transactions with, on the Argent runtime. |
| `examples/` | `kaa-examples-…` | The [examples](#examples), built on the framework. |
| [`testing`](testing/README.md) | `kaa-testing` | What the tests, walkthroughs and benchmarks share. |
| `upstream/` | | Argent and the KCC-20 reference token, as submodules. |
| [`docs/`](docs/README.md) | | Building, the README figures, and the tools that write figures and check the documents. |

In every crate each type has a file of its own, named after it:
`Live` is in `devkit/wallet/src/live.rs`.

An example is a folder of crates: `contract/` holds the script and its
library, `testing/` holds what its tests share, and `wallet/` holds the
keys of a sigscheme whose wallet has to keep a record of them, which
only the one-time-signature sigscheme asks for. The library of every
example depends on `kaa-core-account`, `kaa-devkit-wallet` and
`kaa-devkit-argent`, and on no other example, and no crate of the
framework depends on an example. What the tests of every crate share is
in `kaa-testing`, which knows no example. The `testing/` crate of an
example holds what is that example's own, and a test that puts two
examples together takes the testing crate of each. The account and the
address are
written by hand, opcode by opcode, because every payment reveals both and pays for their
size ([kaa-core-account](core/account/README.md#written-by-hand)), and
`kaa-core-txscript` assembles the account's code and writes the P2SH of both. The
controllers are written in [Argent](https://github.com/argent-lang/argent),
which compiles them to Silverscript. The Silverscript and the compiled
artifact are checked in beside each script, and a controller's crate
ships that artifact: nothing is compiled when a library runs. The
libraries are in Rust.

## License

KAA's own code and documents are under the [0BSD license](LICENSE):
anyone may use, copy, modify and distribute them for any purpose, with
no conditions. `upstream/` holds other projects as submodules, under
their own licenses.

## Build

```sh
git clone --recurse-submodules https://github.com/hmoog/kaa
cd kaa
cargo test --workspace
```

The first build compiles Rusty Kaspa's script engine and takes several
minutes. [Building, walkthroughs and pinned versions](docs/building.md).
