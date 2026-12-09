# Measurements

What a transaction signed by the one-time-signature sigscheme costs,
and how a payment compares with one of kaspa-ots-chain's receive vault.

Reproduce with:

```sh
cargo run --offline -p kaa-sigscheme-ots --bin bench
```

The harness builds synthetic funding, runs every input in Rusty Kaspa's
script engine under its committed budget, and computes masses with the
pinned mainnet parameters. **These are offline measurements.** No
transaction was submitted to a node. Amounts in the fixtures change
storage mass, as the last table of the benchmark shows. Throughput
cannot be inferred from size alone: "Txs/block" is the smallest quotient
of a block's compute, transient and storage mass limits by the
transaction's own, for a block that holds nothing else.

The sections from "Scripts" to "The reserve" are the benchmark's output
as the program prints it. In every payment it measures, the account
names the one-time-signature sigscheme directly: the account is input
0, the controller is input 1, and the coins and the token inputs
follow. The benchmark measures payments only, and no policy. What a
recoverable policy between the account and this one costs, and
what a repair costs, is measured in another package: see
[Behind a recoverable policy](#behind-a-recoverable-policy).

The rows for kaspa-ots-chain are that project's own published numbers
(`docs/receive-vault.md` at commit `1ceab42`), not measured here. Its
fixtures use other amounts.

The token rows use the KCC-20 reference implementation's public-mint
program, compiled from the submodule `upstream/kcc20-reference`
(commit `27f8403`) and taken only if the result is the program that
checkout publishes.

## Scripts

| Script | Bytes |
| --- | ---: |
| Account (kaa-account) | 153 |
| Address (kaa-account) | 59 |
| Ots (kaa-sigscheme-ots) | 6,567 |
| Vault (kaspa-ots-chain, measured there) | 7,073 |

## Opening and receiving

| Transaction | Estimated tx bytes | Compute mass | Transient mass | Storage mass | Txs/block |
| --- | ---: | ---: | ---: | ---: | ---: |
| Open the one-time-signature sigscheme | 301 | 1,671 | 1,204 | 1,502 | 299 |
| Open the account | 301 | 1,671 | 1,204 | 1,502 | 299 |
| Ordinary wallet pays the account's address | 267 | 1,637 | 1,068 | 1 | 305 |

The controller and the account hold 20 KAS each. Storage mass penalizes small outputs, and every payment recreates both.

## One signature, n coins, one payee and change

| Coins | Inputs | Estimated tx bytes | One-time-signature sigscheme witness bytes | One-time-signature sigscheme script units | Compute mass | Transient mass | Storage mass | Relay fee floor (sompi) | Txs/block |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 3 | 9,584 | 8,791 | 379,168 | 14,754 | 38,336 | 2,631 | 1,916,800 | 26 |
| 2 | 4 | 9,703 | 8,791 | 379,227 | 14,873 | 38,812 | 2,708 | 1,940,600 | 25 |
| 4 | 6 | 9,941 | 8,791 | 379,063 | 15,111 | 39,764 | 2,655 | 1,988,200 | 25 |
| 8 | 10 | 10,417 | 8,791 | 379,253 | 15,587 | 41,668 | 2,347 | 2,083,400 | 23 |
| 14 | 16 | 11,131 | 8,791 | 379,173 | 16,301 | 44,524 | 1,778 | 2,226,200 | 22 |
| 30 | 32 | 13,035 | 8,791 | 379,227 | 18,205 | 52,140 | 239 | 2,607,000 | 19 |

Each further coin adds about 119 transaction bytes and 119 compute mass.

## Compared with kaspa-ots-chain's vault payment

| Transaction | Estimated tx bytes | Compute mass | Transient mass | Storage mass | Txs/block |
| --- | ---: | ---: | ---: | ---: | ---: |
| kaa-sigscheme-ots: one coin, one payee, change | 9,584 | 14,754 | 38,336 | 2,631 | 26 |
| kaspa-ots-chain: vault pays ordinary script, self-paid (measured there) | 9,530 | 12,060 | 38,120 | 1,011 | 26 |

The payment is 54 bytes larger than kaspa-ots-chain's (+0.6%).

This compares one kind of payment, not what the two projects can do. kaspa-ots-chain also has a sponsored payment, where somebody else pays the fee. This controller has none: a signature here covers every input and every output.

Where the bytes of that payment go:

| Part | Bytes |
| --- | ---: |
| Account witness (input 0) | 193 |
| One-time-signature sigscheme witness (input 1): script, 2,048-byte proof, salt, arguments | 8,791 |
| Address witness (input 2) | 65 |
| Everything else: outpoints, 4 outputs, framing | 535 |

## Tokens

KCC-20 tokens of the reference implementation's public-mint program (kcc20-reference at 27f8403). Each token output carries 20 KAS, as the account and the one-time-signature sigscheme do.

The token's script is 4,031 bytes. It travels in the witness of every token input.

| Transaction | Estimated tx bytes | Compute mass | Transient mass | Storage mass | Txs/block |
| --- | ---: | ---: | ---: | ---: | ---: |
| A key holder pays tokens to the account ID (ordinary KCC-20 transfer) | 4,624 | 7,554 | 18,496 | 7,725 | 54 |

| Token transfer in one signed spend | Inputs | Estimated tx bytes | One-time-signature sigscheme witness bytes | One-time-signature sigscheme script units | Compute mass | Transient mass | Storage mass | Relay fee floor (sompi) | Txs/block |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| By account ID: 1 token input, all to one payee | 4 | 13,826 | 8,791 | 379,272 | 19,206 | 55,304 | 3,041 | 2,765,200 | 18 |
| By account ID: 1 token input, a payee and the rest kept | 4 | 14,019 | 8,791 | 379,277 | 19,969 | 56,076 | 5,066 | 2,803,800 | 17 |
| By account ID: 3 token inputs merged to one payee | 6 | 22,014 | 8,791 | 379,403 | 28,594 | 88,056 | 21 | 4,402,800 | 11 |
| By account ID: 1 token input, all to one payee, no coin in the spend | 3 | 13,654 | 8,791 | 379,048 | 18,664 | 54,616 | 5 | 2,730,800 | 18 |
| At the address: 1 token input, all to one payee | 4 | 13,827 | 8,791 | 379,153 | 19,207 | 55,308 | 3,041 | 2,765,400 | 18 |
| At the address: 1 token input, a payee and the rest kept | 4 | 14,020 | 8,791 | 379,495 | 19,970 | 56,080 | 5,066 | 2,804,000 | 17 |
| At the address: 3 token inputs merged to one payee | 6 | 22,015 | 8,791 | 379,080 | 28,595 | 88,060 | 21 | 4,403,000 | 11 |

For tokens held by account ID, the token input that leads a transfer has a witness of 4,153 bytes. It runs 26,192 script units for one input and one output, and 84,650 when it leads the merge of three. An input that follows it has a witness of 4,040 bytes and runs 36,855 units.

What small token outputs cost. The second row of the table above, a payee and the rest kept, with other amounts of KAS in each token output:

| KAS in each token output | Storage mass | Relay fee floor (sompi) | Txs/block |
| ---: | ---: | ---: | ---: |
| 1 | 80,629 | 8,062,900 | 6 |
| 2 | 40,658 | 4,065,800 | 12 |
| 5 | 16,731 | 2,803,800 | 17 |
| 10 | 8,849 | 2,803,800 | 17 |
| 20 | 5,066 | 2,803,800 | 17 |

## The two signature checks: inputs and outputs

Payments from one or more coins of 100 KAS each, 60 KAS of each paid out in equal parts. The rows vary the inputs with one payee, then the outputs with one coin. Outputs are the two successors, the payees and the change. The relay fee is not checked here: small payees raise the storage mass.

| Inputs | Outputs | Estimated tx bytes | One-time-signature sigscheme script units | Compute mass |
| ---: | ---: | ---: | ---: | ---: |
| 3 | 4 | 9,584 | 379,057 | 14,754 |
| 8 | 4 | 10,179 | 379,159 | 15,349 |
| 16 | 4 | 11,131 | 378,963 | 16,301 |
| 32 | 4 | 13,035 | 379,163 | 18,205 |
| 3 | 8 | 9,792 | 379,124 | 16,402 |
| 3 | 16 | 10,208 | 379,230 | 19,698 |
| 3 | 32 | 11,040 | 379,210 | 26,290 |

## The reserve: what small outputs cost

| Reserve of the account and of the one-time-signature sigscheme (KAS) | Storage mass | Relay fee floor (sompi) | Txs/block |
| ---: | ---: | ---: | ---: |
| 1 | 77,966 | 7,796,600 | 6 |
| 2 | 38,016 | 3,801,600 | 13 |
| 5 | 14,146 | 1,916,800 | 26 |
| 10 | 6,336 | 1,916,800 | 26 |
| 20 | 2,631 | 1,916,800 | 26 |
| 50 | 766 | 1,916,800 | 26 |

## Compared with the loop-built commitment

Until this version the script signed a commitment it rebuilt in loops
from every input and every output, with bounds of 16 inputs and 8
outputs, in a script of 7,604 bytes. The table compares the two on the
benchmark's payments. It was measured at commit `d061e75`, where the
script that signs the engine's signing hash was still a test fixture,
with

```sh
cargo test --offline -p kaa-sigscheme-ots --test engine_hash -- --nocapture measured
```

That test does not exist at the head of the branch, and the loop-built
script is not shipped any more. "Engine hash" is the script shipped
when that commit was measured: 6,577 bytes, before the input of the
account moved into the witness and before the tags of this package
became one byte each. The script shipped now is 6,567 bytes and its
witness 9 bytes shorter, as the benchmark above shows; the rows below
were not measured again. The last row is
a copy with the two checks of the helper signature cut out, measured
only to say what the two checks cost. It is not a script anybody could
use: without the checks, `m` is whatever the witness says.

| Inputs | Controller | Script bytes | Controller witness bytes | Estimated tx bytes | Controller script units | Compute mass | Transient mass | Storage mass | Relay fee floor (sompi) |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 3 | loop-built commitment | 7,604 | 9,729 | 10,524 | 192,309 | 13,894 | 42,096 | 2,631 | 2,104,800 |
| 3 | engine hash | 6,577 | 8,800 | 9,595 | 378,906 | 14,765 | 38,380 | 2,631 | 1,919,000 |
| 8 | loop-built commitment | 7,604 | 9,729 | 11,119 | 201,223 | 14,589 | 44,476 | 2,508 | 2,223,800 |
| 8 | engine hash | 6,577 | 8,800 | 10,190 | 379,067 | 15,360 | 40,760 | 2,508 | 2,038,000 |
| 16 | loop-built commitment | 7,604 | 9,729 | 12,071 | 230,182 | 15,841 | 48,284 | 1,778 | 2,414,200 |
| 16 | engine hash | 6,577 | 8,800 | 11,142 | 379,017 | 16,312 | 44,568 | 1,778 | 2,228,400 |
| 20 | engine hash | 6,577 | 8,800 | 11,618 | 379,177 | 16,788 | 46,472 | 1,404 | 2,323,600 |
| 3 | engine hash without the two helper checks | 6,526 | 8,749 | 9,544 | 178,639 | 12,714 | 38,176 | 2,631 | 1,908,800 |

The two helper checks: 51 script bytes, 200,570 script units and 2,051
compute mass in the payment of one coin. The loop-built commitment
could not sign the row of 20 inputs.

## Behind a recoverable policy

The benchmark puts nothing between the account and the controller. What
a recoverable policy there costs, and what a repair by a level
costs, is measured in
[kaa-policy-recoverable](../../policy-recoverable/README.md):
`what_a_repair_costs` in its
[`tests/signed_chain.rs`](../../policy-recoverable/tests/signed_chain.rs),
`what_the_controller_costs` in its
[`tests/chain.rs`](../../policy-recoverable/tests/chain.rs),
and its
[`examples/chain.rs`](../../policy-recoverable/examples/chain.rs).

Two numbers from there. The payment of one coin to one payee with
change is 9,979 bytes behind one recoverable policy, with 4 inputs
and 5 outputs. That is 395 bytes more than the 9,584 bytes of the same
payment here.

## Larger spends

The script has no bound on inputs or outputs. `cargo test --offline -p
kaa-sigscheme-ots --test bounds -- --nocapture` prints two spends past
the old bounds, for the fixtures' fee and amounts:

| Spend | Inputs | Outputs | Estimated tx bytes | Controller script units | Compute mass |
| --- | ---: | ---: | ---: | ---: | ---: |
| 30 coins, 1 payee | 32 | 3 | 12,982 | 379,226 | 17,782 |
| 1 coin, 12 payees | 3 | 14 | 10,103 | 379,154 | 18,863 |

`cargo test --offline -p kaa-sigscheme-ots --test tokens -- --nocapture`
prints a spend of 12 coins and 3 token inputs to 4 payees and 3 token
outputs: 17 inputs and 9 outputs, 23,868 bytes, 379,065 script units in
the controller.

## Reading the numbers

- **A payment is 54 bytes larger than the vault's**: 0.6% more for a
  self-paid payment. The script is smaller, 6,567 bytes against 7,073,
  and the witness carries 98 bytes for `m` and the helper signature and
  one for the account's input. The account's witness is 193 bytes and
  the address witness 65. The rest is
  the inputs and outputs the split adds.
- **Compute mass is higher than the vault's**: 14,754 against 12,060
  for that payment. The two checks of the helper signature cost 2,051
  of it. A block still holds 26 such payments by mass alone, as many as
  of the vault's.
- **A recoverable policy in front adds 395 bytes to that payment.**
  It is then 9,979 bytes, 449 more than the vault's (+4.7%). That is
  measured in the other package, and so is what a repair costs.
- **The controller's script units stay flat.** Each signature check is
  charged at one fixed price, whatever the transaction it hashes, so
  the controller ran between 378,963 and 379,253 units in every payment
  above, from 3 to 32 inputs and from 4 to 32 outputs. What still grows
  with the transaction is its size and, per output, the compute mass of
  its script: about 119 bytes and 119 compute mass per coin, and about
  52 bytes and 412 compute mass per payee.
- **The script units of the signing input depend on the signature.**
  A payment of one coin to one payee with change ran 379,168, 379,273,
  379,101 and 379,210 units with four different keys and fundings: in
  the benchmark, in the demo's last payment, and in the other package's
  test and example.
- **Against the loop-built commitment** a payment is 929 bytes smaller
  and its relay fee floor lower, and its compute mass 871 higher at 3
  inputs and 471 higher at 16. The loop-built script grew by about
  2,900 script units per input. The script that signs the engine's
  hash does not grow with the inputs.
- **Receiving is where the split pays.** A deposit here is an ordinary
  267-byte payment, and it adds 119 bytes to the transaction that later
  spends it. kaspa-ots-chain reports 7,436 bytes for a donor topping up a
  vault directly, because the vault's script travels with every
  transaction that touches the vault.
- **The reserve matters.** The account and the one-time-signature
  sigscheme come back in every payment, and storage mass penalizes
  small outputs. With 1 or 2 KAS in each, storage mass sets the fee
  floor at 7,796,600 and 3,801,600 sompi, and 6 and 13 such payments
  fill a block. From 5 KAS up it no longer does, with these amounts.
- **Opening takes two transactions** of 301 bytes each: one for the
  one-time-signature sigscheme and one for the account that names it.
- **A token transfer costs what the token's script costs.** The KCC-20
  reference program is 4,031 bytes and travels in the witness of every
  token input. A spend that moves one token output to one payee is
  13,826 bytes, and one that merges three is 22,014. The controller's
  witness is the same 8,791 bytes. Whether the account holds the tokens
  by its account ID or at its address makes one byte of difference.
- **A token output is a UTXO, and small ones are expensive.** With 1 KAS
  in each token output, a transfer that keeps change has a fee floor of
  8,062,900 sompi and six fit in a block, against 2,803,800 and 17 with
  5 KAS or more.
- **Verification work is kaspa-ots-chain's, and two signature checks.**
  The one-time signature is 480 chain hashes on chain. Without the two
  helper checks the controller ran 178,639 units in the payment of one
  coin, of the same order as the 178,511 to 183,197 that project
  reports for its own vaults. The two checks add 200,570.
