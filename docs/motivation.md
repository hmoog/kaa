# Motivation

The [root README](../README.md#why) states the problem: with stateful
signature schemes a new key is the normal case, so an account needs an
identity on chain that does not depend on its key, and the signature
scheme should be a replaceable module of it. This document sets out
what such an account has to keep of Kaspa as it is, what kaa gives up
for it, and what is out of scope.

## Requirements

**Transactions work as they do today.** A payment is one transaction,
and the owner signs exactly that transaction, so nobody can change it
afterwards. If a signed transaction can never confirm, for example
because one of its inputs was reorganized away, its signature is
wasted; for a one-time key that means the key is used up. Signing an
intent that others complete later spares a new signature only for the
inputs the intent leaves open. If an input it names, such as the
account's own output, is reorganized away, a new signature is needed
either way, and the intent makes every transaction malleable. kaa signs
exact transactions, and a [recovery policy](../crates/policy-recovery/README.md)
replaces the rare sigscheme that can sign no more.

**Receiving works as it does today.** A payer sends an ordinary payment
to an ordinary address. A payment does not spend or update any output
of the account, so payers never contend with each other or with the
owner, and nothing has to be swept in later.

**Accounts compose.** Several accounts can act in one transaction, and
outputs can stand in any order, so a controller can create outputs of
its own beside the account's. No script loops over inputs or outputs,
so nothing limits their number but the transaction's mass.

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
  signature. An account whose opening was checked is exactly as sound
  as the controller it names.
- **An account's opening is checked off chain.** The account's script
  does not run when the account is created, so nothing on chain shows
  that an account ID belongs to a well-formed account. The owner's wallet verifies the
  opening before it hands out the address, and so does anyone who takes
  an account ID from somebody else
  ([opening an account](../crates/account/README.md#opening-an-account)).
- **A reserve per output.** The account and each controller keep the
  value they were opened with, and every spend returns it. Below a few
  KAS, storage mass raises the fee of every payment
  ([costs](../crates/sigscheme-ots/docs/costs.md)).

## Out of scope

- **Designing signature schemes.** The sigschemes here are examples.
  The one-time-signature sigscheme follows the structure of
  [kaspa-ots-chain](https://github.com/michaelsutton/kaspa-ots-chain)'s
  scheme.
- **Consensus changes.** kaa uses the covenant rules of the pinned
  Rusty Kaspa version as they are.
