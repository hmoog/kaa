# Costs

What a transaction signed by the one-time-signature sigscheme costs.
Every number here is printed by

```sh
cargo run -p kaa-sigscheme-ots --bin bench
```

unless it names another source. The bench builds synthetic funding, runs
every input in Rusty Kaspa's script engine under its committed budget,
and computes the masses with the pinned mainnet parameters. Nothing is
submitted to a node. The account names the sigscheme directly: the
account is input 0, the sigscheme input 1, and the coins and token inputs
follow. The account and the sigscheme hold 20 KAS each.

"Txs/block" is the smallest quotient of a block's compute, transient and
storage mass limits by the transaction's own, for a block that holds
nothing else. Throughput is not inferred from size alone.

## Scripts and openings

| Script | Bytes |
| --- | ---: |
| Account (kaa-account) | 147 |
| Address (kaa-account) | 59 |
| One-time-signature sigscheme | 6,533 |

| Transaction | Estimated tx bytes | Compute mass | Transient mass | Storage mass | Txs/block |
| --- | ---: | ---: | ---: | ---: | ---: |
| Open the one-time-signature sigscheme | 301 | 1,671 | 1,204 | 1,502 | 299 |
| Open the account | 301 | 1,671 | 1,204 | 1,502 | 299 |
| An ordinary wallet pays the account's address | 267 | 1,637 | 1,068 | 1 | 305 |

## Payments

One signature, n coins of 100 KAS, 60 KAS to one payee and the rest back
at the address as change:

| Coins | Inputs | Estimated tx bytes | Sigscheme witness bytes | Sigscheme script units | Compute mass | Transient mass | Storage mass | Relay fee floor (sompi) | Txs/block |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 3 | 9,544 | 8,757 | 376,605 | 14,714 | 38,176 | 2,631 | 1,908,800 | 26 |
| 2 | 4 | 9,663 | 8,757 | 376,330 | 14,833 | 38,652 | 2,708 | 1,932,600 | 25 |
| 4 | 6 | 9,901 | 8,757 | 376,494 | 15,071 | 39,604 | 2,655 | 1,980,200 | 25 |
| 8 | 10 | 10,377 | 8,757 | 376,439 | 15,547 | 41,508 | 2,347 | 2,075,400 | 24 |
| 14 | 16 | 11,091 | 8,757 | 376,444 | 16,261 | 44,364 | 1,778 | 2,218,200 | 22 |
| 30 | 32 | 12,995 | 8,757 | 376,607 | 18,165 | 51,980 | 239 | 2,599,000 | 19 |

Each further coin adds about 119 transaction bytes and 119 compute mass.
The bytes of the one-coin payment:

| Part | Bytes |
| --- | ---: |
| Account witness (input 0) | 187 |
| Sigscheme witness (input 1): script, 2,048-byte proof, salt, arguments | 8,757 |
| Address witness (input 2) | 65 |
| Everything else: outpoints, 4 outputs, framing | 535 |

One coin of 100 KAS, 60 KAS paid out in equal parts to more payees. The
relay fee floor is not checked for these: small payees raise the storage
mass.

| Outputs | Estimated tx bytes | Sigscheme script units | Compute mass |
| ---: | ---: | ---: | ---: |
| 4 | 9,544 | 376,556 | 14,714 |
| 8 | 9,752 | 376,346 | 16,362 |
| 16 | 10,168 | 376,403 | 19,658 |
| 32 | 11,000 | 376,475 | 26,250 |

The outputs are the two successors, the payees and the change. The
sigscheme runs between 376,330 and 376,626 script units in every payment
the bench measures, from 3 to 32 inputs and from 4 to 32 outputs: each
signature check costs the same whatever transaction it hashes, and the
count varies with the signature.

## The reserve

Every payment recreates the account and the sigscheme, and storage mass
penalizes small outputs. The one-coin payment with other reserves in
each of the two:

| Reserve (KAS) | Storage mass | Relay fee floor (sompi) | Txs/block |
| ---: | ---: | ---: | ---: |
| 1 | 77,966 | 7,796,600 | 6 |
| 2 | 38,016 | 3,801,600 | 13 |
| 5 | 14,146 | 1,908,800 | 26 |
| 10 | 6,336 | 1,908,800 | 26 |
| 20 | 2,631 | 1,908,800 | 26 |
| 50 | 766 | 1,908,800 | 26 |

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
| One token input, all to one payee | 4 | 13,786 | 19,166 | 55,144 | 3,041 | 2,757,200 | 18 |
| One token input, a payee and the rest kept | 4 | 13,979 | 19,929 | 55,916 | 5,066 | 2,795,800 | 17 |
| Three token inputs merged to one payee | 6 | 21,974 | 28,554 | 87,896 | 21 | 4,394,800 | 11 |
| One token input, all to one payee, no coin in the spend | 3 | 13,614 | 18,624 | 54,456 | 5 | 2,722,800 | 18 |

These tokens are held by the account ID. Held at the address instead,
each of the first three spends is one byte larger.

## Compared with kaspa-ots-chain

kaspa-ots-chain's numbers are that project's own, published in its
`docs/receive-vault.md` at commit `1ceab42`, under "What fits in a
block". They were measured with other fixtures and amounts.

| | kaspa-ots-chain's vault | This sigscheme, named by the account |
| --- | ---: | ---: |
| Script | 7,073 bytes | 6,533 bytes |
| An ordinary wallet pays the owner | 7,436 bytes | 267 bytes |
| The owner pays one ordinary output and the fee | 9,530 bytes | 9,544 bytes |
| Its compute mass | 12,060 | 14,714 |
| Its transient mass | 38,120 | 38,176 |
| Its storage mass | 1,011 | 2,631 |
| Its txs/block | 26 | 26 |

The payment is 14 bytes larger than kaspa-ots-chain's (+0.1%). Receiving
differs most: a payer of the vault spends the vault, and its script
travels in that transaction, while a payment to the account's address is
an ordinary payment that touches nothing of the account. This compares
one kind of payment, not what the two can do. The vault also has a
payment whose fee another party pays. Here a signature covers every
input and every output, so nobody else pays or raises the fee.

## Behind a recovery policy

The same one-coin payment through a recovery policy is 9,929 bytes, with
4 inputs and 5 outputs: 385 bytes more. That is printed by
`cargo run -p kaa-policy-recovery --example chain`. What the
recovery policy and a repair cost is
[kaa-policy-recovery](../../policy-recovery/README.md)'s subject.
