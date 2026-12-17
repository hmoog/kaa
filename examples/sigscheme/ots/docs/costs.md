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
| 1 | 3 | 9,466 | 8,767 | 376,650 | 14,636 | 37,864 | 2,631 | 1,893,200 | 26 |
| 2 | 4 | 9,555 | 8,767 | 376,324 | 14,725 | 38,220 | 2,708 | 1,911,000 | 26 |
| 4 | 6 | 9,733 | 8,767 | 376,400 | 14,903 | 38,932 | 2,655 | 1,946,600 | 25 |
| 8 | 10 | 10,089 | 8,767 | 376,679 | 15,259 | 40,356 | 2,347 | 2,017,800 | 24 |
| 14 | 16 | 10,623 | 8,767 | 376,699 | 15,793 | 42,492 | 1,778 | 2,124,600 | 23 |
| 30 | 32 | 12,047 | 8,767 | 376,602 | 17,217 | 48,188 | 239 | 2,409,400 | 20 |

Each further coin adds about 89 transaction bytes and 89 compute mass.
The bytes of the one-coin payment:

| Part | Bytes |
| --- | ---: |
| Account witness (input 0) | 129 |
| Sigscheme witness (input 1): script, 2,048-byte proof, salt, arguments | 8,767 |
| Address witness (input 2) | 35 |
| Everything else: outpoints, 4 outputs, framing | 535 |

One coin of 100 KAS, 60 KAS paid out in equal parts to more payees. The
relay fee floor is not checked for these: small payees raise the storage
mass.

| Outputs | Estimated tx bytes | Sigscheme script units | Compute mass |
| ---: | ---: | ---: | ---: |
| 4 | 9,466 | 376,590 | 14,636 |
| 8 | 9,674 | 376,791 | 16,284 |
| 16 | 10,090 | 376,675 | 19,580 |
| 32 | 10,922 | 376,432 | 26,172 |

The outputs are the two successors, the payees and the change. The
sigscheme runs between 376,324 and 376,791 script units in every payment
of the two tables above, from 3 to 32 inputs and from 4 to 32 outputs:
each signature check costs the same whatever transaction it hashes, and
the count varies with the signature.

## The reserve

Every payment recreates the account and the sigscheme, and storage mass
penalizes small outputs. The one-coin payment with other reserves in
each of the two:

| Reserve (KAS) | Storage mass | Relay fee floor (sompi) | Txs/block |
| ---: | ---: | ---: | ---: |
| 1 | 77,966 | 7,796,600 | 6 |
| 2 | 38,016 | 3,801,600 | 13 |
| 5 | 14,146 | 1,893,200 | 26 |
| 10 | 6,336 | 1,893,200 | 26 |
| 20 | 2,631 | 1,893,200 | 26 |
| 50 | 766 | 1,893,200 | 26 |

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
| One token input, all to one payee | 4 | 13,708 | 19,088 | 54,832 | 3,041 | 2,741,600 | 18 |
| One token input, a payee and the rest kept | 4 | 13,901 | 19,851 | 55,604 | 5,066 | 2,780,200 | 17 |
| Three token inputs merged to one payee | 6 | 21,896 | 28,476 | 87,584 | 21 | 4,379,200 | 11 |
| One token input, all to one payee, no coin in the spend | 3 | 13,566 | 18,576 | 54,264 | 5 | 2,713,200 | 18 |

These tokens are held by the account ID. Held at the address instead,
each of the first three spends is one byte larger.

## Compared with kaspa-ots-chain

kaspa-ots-chain's numbers are that project's own, published in its
`docs/receive-vault.md` at commit `1ceab42`, under "What fits in a
block". They were measured with other fixtures and amounts.

| | kaspa-ots-chain's vault | This sigscheme, named by the account |
| --- | ---: | ---: |
| Script | 7,073 bytes | 6,540 bytes |
| An ordinary wallet pays the owner | 7,436 bytes | 267 bytes |
| The owner pays one ordinary output and the fee | 9,530 bytes | 9,466 bytes |
| Its compute mass | 12,060 | 14,636 |
| Its transient mass | 38,120 | 37,864 |
| Its storage mass | 1,011 | 2,631 |
| Its txs/block | 26 | 26 |

The payment is 64 bytes smaller than kaspa-ots-chain's (-0.7%). Receiving
differs most: a payer of the vault spends the vault, and its script
travels in that transaction, while a payment to the account's address is
an ordinary payment that touches nothing of the account. This compares
one kind of payment, not what the two can do. The vault also has a
payment whose fee another party pays. Here a signature covers every
input and every output, so nobody else pays or raises the fee.
