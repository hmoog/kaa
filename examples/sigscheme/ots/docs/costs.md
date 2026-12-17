# Costs

What a transaction signed by the one-time-signature sigscheme costs.
Every number here is printed by

```sh
cargo run -p kaa-examples-sigscheme-ots --example bench
```

unless it names another source. The bench builds synthetic funding, runs
every input in Rusty Kaspa's script engine under its committed budget,
and computes the masses with the pinned mainnet parameters. Nothing is
submitted to a node. The account names the sigscheme directly: the
account is input 0, the sigscheme input 1, and the coins and token inputs
follow. The account and the sigscheme hold 20 KAS each.

"Txs/block" is the smallest quotient of a block's compute, transient and
storage mass limits by the transaction's own, for a block that holds
nothing else.

## Openings and receiving

| Transaction | Estimated tx bytes | Compute mass | Transient mass | Storage mass | Txs/block |
| --- | ---: | ---: | ---: | ---: | ---: |
| Open the one-time-signature sigscheme | 301 | 1,671 | 1,204 | 1,502 | 299 |
| Open the account | 301 | 1,671 | 1,204 | 1,502 | 299 |
| An ordinary wallet pays the account's address | 267 | 1,637 | 1,068 | 1 | 305 |

## Payments

One signature, n coins of 100 KAS, 60 KAS of each coin to one payee and
the rest back at the address as change. The first row is the
[reference payment](../README.md#what-it-costs).

| Coins | Inputs | Estimated tx bytes | Sigscheme witness bytes | Sigscheme script units | Compute mass | Transient mass | Storage mass | Relay fee floor (sompi) | Txs/block |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 3 | 2,743 | 2,049 | 119,215 | 5,313 | 10,972 | 2,631 | 548,600 | 91 |
| 2 | 4 | 2,832 | 2,049 | 119,215 | 5,402 | 11,328 | 2,708 | 566,400 | 88 |
| 4 | 6 | 3,010 | 2,049 | 119,215 | 5,580 | 12,040 | 2,655 | 602,000 | 83 |
| 8 | 10 | 3,366 | 2,049 | 119,215 | 5,936 | 13,464 | 2,347 | 673,200 | 74 |
| 14 | 16 | 3,900 | 2,049 | 119,215 | 6,470 | 15,600 | 1,778 | 780,000 | 64 |
| 30 | 32 | 5,324 | 2,049 | 119,215 | 7,894 | 21,296 | 239 | 1,064,800 | 46 |

Each further coin adds about 89 transaction bytes and 89 compute mass.
The bytes of the one-coin payment:

| Part | Bytes |
| --- | ---: |
| Account witness (input 0) | 124 |
| Sigscheme witness (input 1): script, 1,728-byte signature, public key, arguments | 2,049 |
| Address witness (input 2) | 35 |
| Everything else: outpoints, 4 outputs, framing | 535 |

One coin of 100 KAS, 60 KAS paid out in equal parts to more payees. The
relay fee floor is not checked for these: small payees raise the storage
mass.

| Outputs | Estimated tx bytes | Sigscheme script units | Compute mass |
| ---: | ---: | ---: | ---: |
| 4 | 2,743 | 119,215 | 5,313 |
| 8 | 2,951 | 119,215 | 6,961 |
| 16 | 3,367 | 119,215 | 10,257 |
| 32 | 4,199 | 119,215 | 16,849 |

The outputs are the two successors, the payees and the change. The
sigscheme runs 119,215 script units in every payment of the two tables
above, from 3 to 32 inputs and from 4 to 32 outputs. Of these, 112,000
are what `kaspa-txscript` charges for `OpWotsC`, and the signing hash
costs the script the same whatever transaction it hashes.

## The reserve

Every payment recreates the account and the sigscheme, and storage mass
penalizes small outputs. The one-coin payment with other reserves in
each of the two:

| Reserve (KAS) | Storage mass | Relay fee floor (sompi) | Txs/block |
| ---: | ---: | ---: | ---: |
| 1 | 77,966 | 7,796,600 | 6 |
| 2 | 38,016 | 3,801,600 | 13 |
| 5 | 14,146 | 1,414,600 | 35 |
| 10 | 6,336 | 633,600 | 78 |
| 20 | 2,631 | 548,600 | 91 |
| 50 | 766 | 548,600 | 91 |

## Tokens

The token is the KCC-20 reference implementation's public-mint program.
Its script is 4,031 bytes and travels in the witness of every token
input. Each token output carries 20 KAS.

A key holder pays tokens to the account ID with an ordinary KCC-20
transfer:

| Transaction | Estimated tx bytes | Compute mass | Transient mass | Storage mass | Txs/block |
| --- | ---: | ---: | ---: | ---: | ---: |
| A key holder pays tokens to the account ID | 4,624 | 7,554 | 18,496 | 7,725 | 54 |

The account spends them with one signature of the sigscheme, beside one
coin that pays the fee unless the row says otherwise:

| Token transfer in one signed spend | Inputs | Estimated tx bytes | Compute mass | Transient mass | Storage mass | Relay fee floor (sompi) | Txs/block |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| One token input, all to one payee | 4 | 6,985 | 9,765 | 27,940 | 3,041 | 1,397,000 | 35 |
| One token input, a payee and the rest kept | 4 | 7,178 | 10,528 | 28,712 | 5,066 | 1,435,600 | 34 |
| Three token inputs merged to one payee | 6 | 15,173 | 19,153 | 60,692 | 21 | 3,034,600 | 16 |
| One token input, all to one payee, no coin in the spend | 3 | 6,843 | 9,253 | 27,372 | 5 | 1,368,600 | 36 |

These tokens are held by the account ID. Held at the address instead,
each of the first three spends is one byte larger.

## Compared with kaspa-ots-chain

kaspa-ots-chain's numbers are that project's own, published in its
`docs/receive-vault.md` at commit `1ceab42`, under "What fits in a
block". They were measured with other fixtures and amounts.

| | kaspa-ots-chain's vault | This sigscheme, named by the account |
| --- | ---: | ---: |
| Script | 7,073 bytes | 241 bytes |
| An ordinary wallet pays the owner | 7,436 bytes | 267 bytes |
| The owner pays one ordinary output and the fee | 9,530 bytes | 2,743 bytes |
| Its compute mass | 12,060 | 5,313 |
| Its transient mass | 38,120 | 10,972 |
| Its storage mass | 1,011 | 2,631 |
| Its txs/block | 26 | 91 |

The payment is 6,787 bytes smaller than kaspa-ots-chain's (-71.2%).
The two do not verify the same way: kaspa-ots-chain verifies its
one-time signature in script, with the opcodes of released Kaspa, and
its script holds the verifier. Here the engine verifies the signature
with `OpWotsC`, which no release of Kaspa holds, so the script is 241
bytes and the signature 1,728. Receiving differs too: a payer of the
vault spends the vault, and its script travels in that transaction,
while a payment to the account's address is an ordinary payment that
touches nothing of the account. This compares one kind of payment, not
what the two can do. The vault also has a
payment whose fee another party pays. Here a signature covers every
input and every output, so nobody else pays or raises the fee.
