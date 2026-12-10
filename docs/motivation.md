# Motivation

## An address is a key

A Kaspa address names a lock: a public key, or the hash of a script. To
use another key is to use another address. Senders have to learn it,
and funds at the old address have to be moved.

That is rare while a key can sign forever. It becomes the normal case
with stateful signature schemes, and many candidates for a post-quantum
transition are stateful: a hash-based one-time key signs once, a
few-time key a bounded number of times, and some state has to advance
with every spend. If the address is the key, every payment ends at a new
address.

So an account needs an identity on chain that does not depend on its
key. kaa provides one, and keeps the signature scheme out of it: the
account is the identity, and what authorizes a spend is a separate,
replaceable module.

## Requirements

**Transactions work as they do today.** A payment is one transaction,
and the owner signs exactly that transaction. Signing an intent instead,
which others complete later, makes transactions malleable, and it does
not remove the need to sign again: if an input a transaction names is
reorganized away, a new signature is needed either way. kaa signs exact
transactions and leaves the rare case where a signature can no longer
be used to a recovery rule.

**Receiving works as it does today.** A payer sends an ordinary payment
to an ordinary address. A payment does not spend or update any output
of the account, so payers never contend with each other or with the
owner, and nothing has to be swept in later.

**Accounts compose.** Several accounts can act in one transaction.
Outputs can stand in any order, so a future controller can create
outputs of its own, such as an output others co-sign. No script loops
over inputs or outputs, so nothing limits their number but the
transaction's mass.

**Signature schemes and spending rules are modules.** Anyone can deploy
a new one without changing the account, and an account can move from
one to another without changing its address.

**Wallets are not tied to one pipeline.** A sender's wallet needs
nothing new. An owner's wallet drives every module through one library
interface.

## Trade-offs

- **One spend at a time.** Every spend consumes the account's output and
  creates its successor, so the spends of one account follow each other.
  Several payments fit into one transaction.
- **A fixed overhead per spend.** The account and its controller are
  inputs of every spend. The account adds 187 witness bytes, each coin
  65. What the controller adds depends on its scheme.
- **The controller is trusted completely.** The account checks no
  signature. It is exactly as sound as the controller it names.
- **An account's opening is checked off chain.** Whoever relies on an
  account ID verifies the transaction that opened it.

## Out of scope

- **Designing signature schemes.** The sigschemes here are examples.
  The one-time-signature sigscheme follows the structure of
  [kaspa-ots-chain](https://github.com/michaelsutton/kaspa-ots-chain)'s
  scheme.
- **Consensus changes.** kaa uses the covenant rules of the pinned
  Rusty Kaspa version as they are.
