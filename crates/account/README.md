# kaa-account

An account abstraction framework for Kaspa covenants.

> **Status: experimental research code.** It is not audited and it is not
> production-ready financial infrastructure. Do not use it with real funds
> and do not deploy it to mainnet. Everything here is checked by running
> Rusty Kaspa's script engine locally with covenant rules on. Nothing has
> been submitted to a node.

An account is one small output that holds no key. It names one other
output, its **controller**, and can be spent only together with it. Funds
sit at an ordinary address that names nothing but the account. Who may
spend, and how that is proven, is the controller's business: a signature
scheme, a spending policy, a recovery rule. The controller runs an
**account type**, a script that somebody else writes and deploys.

![An account, its controller and what it holds](docs/images/account.svg)

This package holds the framework and no type. Two sibling
packages hold types, and neither depends on the other:
[`kaa-sigscheme-ots`](../sigscheme-ots), a controller that
verifies hash-based one-time signatures, and
[`kaa-policy-recovery`](../policy-recovery), a
controller that holds no key and names a spend controller and a recovery
controller. An account can name the first directly, or name the second
with the first in its slots.

## What this gives you

- **One identity.** The account ID is a covenant ID, fixed when the
  account is opened. Tokens name it as their owner. The receive address
  for KAS is derived from it and from nothing else.
- **An address that never changes.** New keys, another signature scheme or
  a whole other type leave the address, and everything held at it, where
  it is.
- **Any type.** The account's script is the same 147 bytes under every
  type. A new type needs no change here and nobody's permission.
- **Ordinary deposits.** A sender pays an address. The sender's wallet
  needs to know nothing about covenants, accounts or types.
- **Tokens under the same ID.** A KCC-20 token names the account ID as
  its owner, which the standard provides for. The two scripts are the
  same with or without tokens: [docs/tokens.md](docs/tokens.md).

## How it works

There are two scripts. Both are fixed for the life of an account.

| Script | Size | Holds | Rule |
| --- | ---: | --- | --- |
| [`account.ag`](contracts/account.ag) | 147 bytes | the controller's covenant ID | Spent only beside the output it names, at the input right after it. Comes back as the one output bound to its input, at any output, with the same value, naming the ID its witness gives. |
| [`address.ag`](contracts/address.ag) | 59 bytes | the account ID | Spent only in a transaction that also spends the account. |

![One transaction of an account and which script checks what](docs/images/transaction.svg)

The account verifies no signature. Beside its controller it follows: every
coin may leave, and the account takes whatever controller ID its witness
names. So the whole trust statement is one sentence:

> **An account is exactly as sound as the controller it names.**

What a type must do to deserve that is the main document of this
package: [docs/types.md](docs/types.md).

## Moving to another type

An account moves by having another controller ID written into it. Its
current controller decides whether that may happen. Nothing else changes.

![One account under two types, one after the other](docs/images/types.svg)

## Tokens

An account holds KCC-20 tokens under its account ID. A token output
names the ID as its owner, and to move it asks for the account among
the inputs. The account asks for its controller. KAS is held the same
way: the address script has that one rule, and the receive address is
the hash of that script. A KAS output cannot carry an ID, so it carries
the address. A token output can carry the ID itself.

A sender who has only the address can name it as the owner instead.
Such tokens ask for a coin at the account's address, which asks for the
account.

![One transaction of an account that moves KAS and KCC-20 tokens](docs/images/tokens.svg)

Neither script of the framework knows about tokens, and the token knows
nothing about accounts. [docs/tokens.md](docs/tokens.md) has the details
and what a type must add.

## What the framework guarantees, and what it leaves to the type

| The framework guarantees | The type decides |
| --- | --- |
| A coin leaves only in a transaction that spends its account. A token the account holds does too. | Who may spend, and how that is proven. |
| The account is spent only beside the one output it names. | What a signature covers. It must cover everything the transaction does with what the account holds. |
| The account's controller stands at the input right after it, and its successor is the one output bound to the account's input, wherever it stands. | Whether, and by whom, the account may be moved to another controller. |
| The account comes back as one output with its script and its value. Only the controller ID can change. | Fees, sponsors, limits, recovery. |
| The account never comes to name zero, the covenant ID of every ordinary coin. | What happens when its own keys or state are lost. |

Each guarantee has a test that removes the rule behind it and shows what
then gets through: [tests/necessity.rs](tests/necessity.rs).

## Build and test

This package is one of five in the kaa workspace. The
[root README](../../README.md) says how to get the upstream submodules and
lists the pinned versions. The contracts are written in
[Argent](https://github.com/argent-lang/argent) and compiled by this
crate when the tests run.

From this folder:

```sh
cargo test    # 59 tests
```

The first build takes several minutes: it compiles Rusty Kaspa's script
engine. The token tests read the KCC-20 reference implementation from
`upstream/kcc20-reference` and fail without that submodule.

The generated Silverscript of both scripts is checked in under
[`contracts/generated/`](contracts/generated), and a test fails if it is
not what the pinned compiler produces.

## Package layout

| Folder | What is in it |
| --- | --- |
| [`contracts/`](contracts/README.md) | The two scripts and their generated Silverscript. |
| [`src/`](src/README.md) | The Rust crate: derivations, transaction parts, genesis verification, the controller trait and the spend builder the signing libraries share, KCC-20 token transfers, script-engine runner. |
| [`tests/`](tests/README.md) | What the two scripts enforce, for KAS and for tokens, shown with a controller that checks nothing. |
| [`docs/`](docs/README.md) | The account in detail, the type interface, tokens, security properties and open questions. |

## Limits

- **Local execution only.** The tests run Rusty Kaspa's script engine with
  covenant rules. Mempool policy, relay and reorganizations are not
  exercised.
- **One token program, somebody else's.** Token holding was run against
  the KCC-20 reference implementation only. That program is its authors'
  reference for a draft standard and was not reviewed here. Nothing in
  this package is a claim about a deployed token.
- **One account per transaction.** The account and its controller have
  fixed places, so two accounts cannot pay in the same transaction.
- **No way out past the controller.** If a controller's keys or state are
  lost and its type has no recovery rule, the account is stuck. The
  framework has no rule of its own for that, on purpose.

See [docs/security.md](docs/security.md) for the full list and
[docs/open-questions.md](docs/open-questions.md) for what is undecided.
