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
| A skip branch: the next key signs again for a position whose transaction never confirmed | A stopped position costs one key, not the chain | A second way to move the sigscheme on, and the first transaction stays valid until one of the two confirms. kaspa-ots-chain has none either. |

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
guarantee. Open: a plan for such a transaction (what stands where and
who pays the fee), the checks a signer needs before it uses a key for
one, and what the journal stores to rebuild it.

## 4. Backups and several devices

The journal is one file. It cannot tell a restored older copy, or a
second copy, from itself ([the journal](journal.md#what-it-does-not)).
Anything better needs state outside the file. The chain shows which public key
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

## 7. The opcodes of the branch `pq`

The script takes the engine's signing hash of its input with `OpSigHash`
([`m` is the transaction](protocol.md#m-is-the-transaction)) and has the
engine verify the one-time signature with `OpWotsC`
([the one-time signature](protocol.md#the-one-time-signature)). Both
opcodes are in Rusty Kaspa's branch `pq`, which this workspace
[builds from](../../../../docs/building.md#pinned-versions), and in no
release of Kaspa. `OpWotsC` is in a pull request into that branch. The
branch activates its opcodes on testnet 14 and on no other network, and
the sigscheme's script fails wherever they are off. Open: when a release
holds them, and whether they stay as the branch has them: the byte of
hash type that `OpSigHash` takes, the format of the signature that
`OpWotsC` verifies, and the script units each costs.

## 8. A hash-based sigscheme whose keys sign more than once

The [SLH-DSA sigscheme](../../slh-dsa/README.md) is one: its key signs
any number of spends, it needs no signing journal, and it stands beside
this one, named directly or by a recovery policy. The script engine
verifies its signature with `OpSphincs`, another opcode of the branch
`pq`. A signature of its smallest parameter set is 7,856 bytes, against
1,728 here, and [what a payment costs](../../slh-dsa/README.md#what-it-costs)
follows from that. Open: which of the two an account should name for
spending and which for recovery. A key that signs rarely pays the larger
signature rarely, and a key chain that is used rarely has a journal that
must be kept for as long ([question 4](#4-backups-and-several-devices)).
