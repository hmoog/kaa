# Costs

What a transaction signed by the one-time-signature sigscheme costs.
Every number here is printed by

```sh
cargo run -p kaa-examples-sigscheme-ots-contract --example bench
```

The bench builds synthetic funding, runs every input in Rusty Kaspa's
script engine under its committed budget,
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
| 1 | 3 | 2,607 | 1,913 | 116,702 | 5,177 | 10,428 | 2,631 | 521,400 | 95 |
| 2 | 4 | 2,696 | 1,913 | 116,702 | 5,266 | 10,784 | 2,708 | 539,200 | 92 |
| 4 | 6 | 2,874 | 1,913 | 116,702 | 5,444 | 11,496 | 2,655 | 574,800 | 86 |
| 8 | 10 | 3,230 | 1,913 | 116,702 | 5,800 | 12,920 | 2,347 | 646,000 | 77 |
| 14 | 16 | 3,764 | 1,913 | 116,702 | 6,334 | 15,056 | 1,778 | 752,800 | 66 |
| 30 | 32 | 5,188 | 1,913 | 116,702 | 7,758 | 20,752 | 239 | 1,037,600 | 48 |

Each further coin adds about 89 transaction bytes and 89 compute mass.
The bytes of the one-coin payment:

| Part | Bytes |
| --- | ---: |
| Account witness (input 0) | 124 |
| Sigscheme witness (input 1): script, 1,728-byte signature, arguments | 1,913 |
| Address witness (input 2) | 35 |
| Everything else: outpoints, 4 outputs, framing | 535 |

One coin of 100 KAS, 60 KAS paid out in equal parts to more payees. The
relay fee floor is not checked for these: small payees raise the storage
mass.

| Outputs | Estimated tx bytes | Sigscheme script units | Compute mass |
| ---: | ---: | ---: | ---: |
| 4 | 2,607 | 116,702 | 5,177 |
| 8 | 2,815 | 116,702 | 6,825 |
| 16 | 3,231 | 116,702 | 10,121 |
| 32 | 4,063 | 116,702 | 16,713 |

The outputs are the two successors, the payees and the change. The
sigscheme runs 116,702 script units in every payment of the two tables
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
| 20 | 2,631 | 521,400 | 95 |
| 50 | 766 | 521,400 | 95 |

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
| One token input, all to one payee | 4 | 6,849 | 9,629 | 27,396 | 3,041 | 1,369,800 | 36 |
| One token input, a payee and the rest kept | 4 | 7,042 | 10,392 | 28,168 | 5,066 | 1,408,400 | 35 |
| Three token inputs merged to one payee | 6 | 15,037 | 19,017 | 60,148 | 21 | 3,007,400 | 16 |
| One token input, all to one payee, no coin in the spend | 3 | 6,707 | 9,117 | 26,828 | 5 | 1,341,400 | 37 |

These tokens are held by the account ID. Held at the address instead,
each of the first three spends is one byte larger.
