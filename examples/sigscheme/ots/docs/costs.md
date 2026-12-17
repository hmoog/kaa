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
| 1 | 3 | 2,704 | 2,010 | 117,767 | 5,274 | 10,816 | 2,631 | 540,800 | 92 |
| 2 | 4 | 2,793 | 2,010 | 117,767 | 5,363 | 11,172 | 2,708 | 558,600 | 89 |
| 4 | 6 | 2,971 | 2,010 | 117,767 | 5,541 | 11,884 | 2,655 | 594,200 | 84 |
| 8 | 10 | 3,327 | 2,010 | 117,767 | 5,897 | 13,308 | 2,347 | 665,400 | 75 |
| 14 | 16 | 3,861 | 2,010 | 117,767 | 6,431 | 15,444 | 1,778 | 772,200 | 64 |
| 30 | 32 | 5,285 | 2,010 | 117,767 | 7,855 | 21,140 | 239 | 1,057,000 | 47 |

Each further coin adds about 89 transaction bytes and 89 compute mass.
The bytes of the one-coin payment:

| Part | Bytes |
| --- | ---: |
| Account witness (input 0) | 124 |
| Sigscheme witness (input 1): script, 1,728-byte signature, public key, arguments | 2,010 |
| Address witness (input 2) | 35 |
| Everything else: outpoints, 4 outputs, framing | 535 |

One coin of 100 KAS, 60 KAS paid out in equal parts to more payees. The
relay fee floor is not checked for these: small payees raise the storage
mass.

| Outputs | Estimated tx bytes | Sigscheme script units | Compute mass |
| ---: | ---: | ---: | ---: |
| 4 | 2,704 | 117,767 | 5,274 |
| 8 | 2,912 | 117,767 | 6,922 |
| 16 | 3,328 | 117,767 | 10,218 |
| 32 | 4,160 | 117,767 | 16,810 |

The outputs are the two successors, the payees and the change. The
sigscheme runs 117,767 script units in every payment of the two tables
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
| 20 | 2,631 | 540,800 | 92 |
| 50 | 766 | 540,800 | 92 |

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
| One token input, all to one payee | 4 | 6,946 | 9,726 | 27,784 | 3,041 | 1,389,200 | 35 |
| One token input, a payee and the rest kept | 4 | 7,139 | 10,489 | 28,556 | 5,066 | 1,427,800 | 35 |
| Three token inputs merged to one payee | 6 | 15,134 | 19,114 | 60,536 | 21 | 3,026,800 | 16 |
| One token input, all to one payee, no coin in the spend | 3 | 6,804 | 9,214 | 27,216 | 5 | 1,360,800 | 36 |

These tokens are held by the account ID. Held at the address instead,
each of the first three spends is one byte larger.

## Compared with kaspa-ots-chain

kaspa-ots-chain's numbers are that project's own, published in its
`docs/receive-vault.md` at commit `1ceab42`, under "What fits in a
block". They were measured with other fixtures and amounts.

| | kaspa-ots-chain's vault | This sigscheme, named by the account |
| --- | ---: | ---: |
| Script | 7,073 bytes | 203 bytes |
| An ordinary wallet pays the owner | 7,436 bytes | 267 bytes |
| The owner pays one ordinary output and the fee | 9,530 bytes | 2,704 bytes |
| Its compute mass | 12,060 | 5,274 |
| Its transient mass | 38,120 | 10,816 |
| Its storage mass | 1,011 | 2,631 |
| Its txs/block | 26 | 92 |

The payment is 6,826 bytes smaller than kaspa-ots-chain's (-71.6%).
The two do not verify the same way: kaspa-ots-chain verifies its
one-time signature in script, with the opcodes of released Kaspa, and
its script holds the verifier. Here the engine verifies the signature
with `OpWotsC`, which no release of Kaspa holds, so the script is 203
bytes and the signature 1,728. Receiving differs too: a payer of the
vault spends the vault, and its script travels in that transaction,
while a payment to the account's address is an ordinary payment that
touches nothing of the account. This compares one kind of payment, not
what the two can do. The vault also has a
payment whose fee another party pays. Here a signature covers every
input and every output, so nobody else pays or raises the fee.
