# Open questions

What is still open for the one-time-signature sigscheme. Questions about
the framework are kaa-core-account's.

## 1. A transaction that never confirms

A signature covers the exact transaction, so its key is used up whether
or not the transaction confirms. A fee that turns out too low, or an
input that disappears, stops the chain. Behind a
[recovery policy](../../../policy/recovery/README.md) a second key chain can
replace a stopped one. Other answers exist, and none is built:

| Option | What it would give | What it would cost |
| --- | --- | --- |
| A fee another party pays or raises, as kaspa-ots-chain's vault allows | A signed payment that a third party can get confirmed | The script would have to prove that whatever is added takes nothing of the account, which needs a closed rule for what may be added. |
| A signed debit, as the vault signs: a destination, an amount and an allowance, and no outpoint | A signature that survives the loss of an input it leaves open | The account's balance sits in coins the sigscheme does not hold. A script that signs less than the transaction has to prove the rest harmless, and every transaction becomes malleable. |
| A skip branch: the next key signs again for a position whose transaction never confirmed | A stopped position costs one key, not the chain | A second way to open a guard, and the first transaction stays valid until one of the two confirms. kaspa-ots-chain has none either. |

## 2. Several payers in one transaction

The framework leaves open who lays out a transaction in which several
sigschemes sign ([kaa-core-account](../../../../core/account/README.md)). For one-time
keys it is harder: each payer binds a key to a transaction that confirms
only once every other payer has signed, so a payer that signs first and
is then left alone has used up a key.

## 3. Transactions without an account

The journal signs only a `Spend`, and a `Spend` starts at an account. A
transaction without one, such as the repair of a lower recovery level on
its own, is signed with a key held in memory, outside the journal and its
guarantee. Open: a plan for such a transaction (what stands where, which
input the message names, who pays the fee), the checks a signer needs
before it uses a key for one, and what the journal stores to rebuild it.

## 4. Backups and several devices

The journal is one file. It cannot tell a restored older copy, or a
second copy, from itself ([the journal](wallet.md#what-it-does-not)).
Anything better needs state outside the file. The chain shows which guard
is live, but not which messages a key has signed off chain. A key chain
named for recovery makes this harder: its journal is used rarely and must
be kept, in one copy, for as long as the account lives.

## 5. Token outputs open to borrowed receive

Whoever creates a token output chooses its borrow fields. A sender can
pay the account in an output that anybody may top up, and a top-up
spends that output and voids a signature over it. So the library signs
for no such output, and tokens received that way stay where they are.
Nobody can take them, and the owner cannot move them with the library.
Ways out, none built: sign anyway and hope no top-up comes first; move
them with a sigscheme whose keys sign more than once; or sign a transfer
without naming the token's outpoint, which is the signed debit of
question 1.

## 6. The sigscheme's own value

The sigscheme holds a reserve, chosen at its opening. The script has no
rule on it: the key that signs a spend decides what the successor holds,
so the reserve is topped up or drawn on like any amount. Small reserves
raise the relay fee floor of every payment ([the reserve](costs.md#the-reserve)).
The sigscheme never closes: every spend returns one output of its
script, so when an account stops naming it, the last of its reserve
stays locked. Open: whether a sigscheme should have an entry that closes
it and releases its value, who may use it, and what becomes of whatever
still names it.

## 7. An opcode for the transaction's hash

No release of Kaspa Script has an opcode that pushes a hash of the
spending transaction. The script reaches the transaction through the engine's
signing hash, with `m` and a helper signature in every witness, 98 bytes
with their pushes, and an [argument](protocol.md#the-argument) for why
that binds. An opcode that pushed the transaction ID, or the signing
hash, would let the script put it into the message itself: no `m`, no
helper signature and no argument. In `kaspa-consensus-core` 2.3.0 the
transaction ID leaves out the signature scripts, the compute budgets and
the storage mass commitment, and covers no input amount.

Rusty Kaspa's branch `pq`, which this workspace
[builds from](../../../../docs/building.md#pinned-versions), has such an
opcode: `OpSigHash` pushes the signing hash of the input it runs in, for
the hash type the script gives it. The branch activates it on testnet 14
and on no other network. This sigscheme does not use it.

## 8. A hash-based sigscheme whose keys sign more than once

A sigscheme for SLH-DSA (FIPS 205) would sign more than once per key and
could stand beside this one, named directly or by a recovery policy.
Kaspa Script has no loop, so every hash chain of its verifier is spelled
out. Open: whether such a verifier fits a transaction at an acceptable
mass.
