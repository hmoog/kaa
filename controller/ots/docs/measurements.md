# Measurements

What a transaction signed by the one-time-signature controller costs,
and how a payment compares with one of kaspa-ots-chain's receive vault.

Reproduce with:

```sh
cargo run --bin bench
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
names the one-time-signature controller directly: the account is input
0, the controller is input 1, and the assets and the token inputs
follow. The benchmark measures payments only, and no step. What a
recoverable controller between the account and this one costs, and
what a repair costs, is measured in another package: see
[Behind a recoverable controller](#behind-a-recoverable-controller).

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
| Account (kaa-account) | 155 |
| Asset (kaa-account) | 59 |
| OtsController, bounds 16 inputs and 8 outputs | 7,604 |
| Vault (kaspa-ots-chain, measured there) | 7,073 |

## Opening and receiving

| Transaction | Estimated tx bytes | Compute mass | Transient mass | Storage mass | Txs/block |
| --- | ---: | ---: | ---: | ---: | ---: |
| Open the one-time-signature controller | 301 | 1,671 | 1,204 | 1,502 | 299 |
| Open the account | 301 | 1,671 | 1,204 | 1,502 | 299 |
| Ordinary wallet pays the account's address | 267 | 1,637 | 1,068 | 1 | 305 |

The controller and the account hold 20 KAS each. Storage mass penalizes small outputs, and every payment recreates both.

## One signature, n assets, one payee and change

| Assets | Inputs | Estimated tx bytes | One-time-signature controller witness bytes | One-time-signature controller script units | Compute mass | Transient mass | Storage mass | Relay fee floor (sompi) | Txs/block |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 3 | 10,524 | 9,729 | 192,234 | 13,894 | 42,096 | 2,631 | 2,104,800 | 23 |
| 2 | 4 | 10,643 | 9,729 | 193,650 | 14,013 | 42,572 | 2,708 | 2,128,600 | 23 |
| 4 | 6 | 10,881 | 9,729 | 196,755 | 14,251 | 43,524 | 2,655 | 2,176,200 | 22 |
| 8 | 10 | 11,357 | 9,729 | 206,713 | 14,827 | 45,428 | 2,347 | 2,271,400 | 22 |
| 14 | 16 | 12,071 | 9,729 | 230,175 | 15,841 | 48,284 | 1,778 | 2,414,200 | 20 |

Each further asset adds about 119 transaction bytes and 149 compute mass.

## Compared with kaspa-ots-chain's vault payment

| Transaction | Estimated tx bytes | Compute mass | Transient mass | Storage mass | Txs/block |
| --- | ---: | ---: | ---: | ---: | ---: |
| kaa-controller-ots: one asset, one payee, change | 10,524 | 13,894 | 42,096 | 2,631 | 23 |
| kaspa-ots-chain: vault pays ordinary script, self-paid (measured there) | 9,530 | 12,060 | 38,120 | 1,011 | 26 |

The payment is 994 bytes larger than upstream's (+10.4%).

This compares one kind of payment, not what the two projects can do. kaspa-ots-chain also has a sponsored payment, where somebody else pays the fee. This controller has none: a signature here covers every input and every output.

Where the bytes of that payment go:

| Part | Bytes |
| --- | ---: |
| Account witness (input 0) | 195 |
| One-time-signature controller witness (input 1): script, 2,048-byte proof, salt, arguments | 9,729 |
| Asset witness (input 2) | 65 |
| Everything else: outpoints, 4 outputs, framing | 535 |

## Tokens

KCC-20 tokens of the reference implementation's public-mint program (kcc20-reference at 27f8403). Each token output carries 20 KAS, as the account and the one-time-signature controller do.

The token's script is 4,031 bytes. It travels in the witness of every token input.

| Transaction | Estimated tx bytes | Compute mass | Transient mass | Storage mass | Txs/block |
| --- | ---: | ---: | ---: | ---: | ---: |
| A key holder pays tokens to the account ID (ordinary KCC-20 transfer) | 4,624 | 7,554 | 18,496 | 7,725 | 54 |

| Token transfer in one signed spend | Inputs | Estimated tx bytes | One-time-signature controller witness bytes | One-time-signature controller script units | Compute mass | Transient mass | Storage mass | Relay fee floor (sompi) | Txs/block |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| By account ID: 1 token input, all to one payee | 4 | 14,766 | 9,729 | 193,377 | 18,346 | 59,064 | 3,041 | 2,953,200 | 16 |
| By account ID: 1 token input, a payee and the rest kept | 4 | 14,959 | 9,729 | 195,676 | 19,109 | 59,836 | 5,066 | 2,991,800 | 16 |
| By account ID: 3 token inputs merged to one payee | 6 | 22,954 | 9,729 | 196,815 | 27,734 | 91,816 | 21 | 4,590,800 | 10 |
| By account ID: 1 token input, all to one payee, no asset in the spend | 3 | 14,594 | 9,729 | 190,467 | 17,804 | 58,376 | 5 | 2,918,800 | 17 |
| At the address: 1 token input, all to one payee | 4 | 14,767 | 9,729 | 193,362 | 18,347 | 59,068 | 3,041 | 2,953,400 | 16 |
| At the address: 1 token input, a payee and the rest kept | 4 | 14,960 | 9,729 | 195,766 | 19,110 | 59,840 | 5,066 | 2,992,000 | 16 |
| At the address: 3 token inputs merged to one payee | 6 | 22,955 | 9,729 | 196,769 | 27,735 | 91,820 | 21 | 4,591,000 | 10 |

For tokens held by account ID, the token input that leads a transfer has a witness of 4,153 bytes. It runs 26,192 script units for one input and one output, and 84,650 when it leads the merge of three. An input that follows it has a witness of 4,040 bytes and runs 36,855 units.

What small token outputs cost. The second row of the table above, a payee and the rest kept, with other amounts of KAS in each token output:

| KAS in each token output | Storage mass | Relay fee floor (sompi) | Txs/block |
| ---: | ---: | ---: | ---: |
| 1 | 80,629 | 8,062,900 | 6 |
| 2 | 40,658 | 4,065,800 | 12 |
| 5 | 16,731 | 2,991,800 | 16 |
| 10 | 8,849 | 2,991,800 | 16 |
| 20 | 5,066 | 2,991,800 | 16 |

## Loop bounds: what a larger transaction limit costs every payment

| Inputs | Outputs | One-time-signature controller script bytes | One-asset payment, tx bytes | Compute mass |
| ---: | ---: | ---: | ---: | ---: |
| 3 | 4 | 6,918 | 9,838 | 13,108 |
| 8 | 4 | 7,108 | 10,028 | 13,298 |
| 8 | 8 | 7,300 | 10,220 | 13,590 |
| 16 (shipped) | 8 | 7,604 | 10,524 | 13,894 |
| 33 | 8 | 8,252 | 11,172 | 14,542 |
| 64 | 8 | 9,430 | 12,350 | 15,820 |
| 64 | 16 | 9,814 | 12,734 | 16,204 |

## The reserve: what small outputs cost

| Reserve of the account and of the one-time-signature controller (KAS) | Storage mass | Relay fee floor (sompi) | Txs/block |
| ---: | ---: | ---: | ---: |
| 1 | 77,966 | 7,796,600 | 6 |
| 2 | 38,016 | 3,801,600 | 13 |
| 5 | 14,146 | 2,104,800 | 23 |
| 10 | 6,336 | 2,104,800 | 23 |
| 20 | 2,631 | 2,104,800 | 23 |
| 50 | 766 | 2,104,800 | 23 |

## Behind a recoverable controller

The benchmark puts nothing between the account and the controller. What
a recoverable controller there costs, and what a repair by a level
costs, is measured in
[kaa-controller-recoverable](../../recoverable/README.md):
`what_a_repair_costs` in its
[`tests/signed_chain.rs`](../../recoverable/tests/signed_chain.rs),
`what_the_controller_costs` in its
[`tests/chain.rs`](../../recoverable/tests/chain.rs),
and its
[`examples/chain.rs`](../../recoverable/examples/chain.rs).

Two numbers from there. The payment of one asset to one payee with
change is 10,930 bytes behind one recoverable controller, with 4 inputs
and 5 outputs. That is 406 bytes more than the 10,524 bytes of the same
payment here.

## The largest payment

`cargo test --test bounds -- --nocapture` prints the largest payment
the shipped bounds allow, 14 assets to 6 payees: 12,278 bytes, 241,579
script units in the one-time-signature controller, compute mass 17,578.
It also prints two more payments and a script compiled with wider
bounds.

## Reading the numbers

- **A payment is 994 bytes larger than the vault's**: 10.4% more for a
  self-paid payment. The script is larger, 7,604 bytes against 7,073:
  the commitment to every input and output is more code than the
  vault's intent. The account's witness is 195 bytes and the asset's
  65. The rest is the inputs and outputs the split adds.
- **A recoverable controller in front adds 406 bytes to that payment.**
  It is then 10,930 bytes, 1,400 more than the vault's (+14.7%). That
  is measured in the other package, and so is what a repair costs.
- **The script units of the signing input depend on the signature.**
  A payment of one asset to one payee with change ran 192,234, 192,447,
  192,291 and 192,218 units with four different keys and fundings: in
  the benchmark, in the demo's last payment, and in the other
  package's test and example.
- **Receiving is where the split pays.** A deposit here is an ordinary
  267-byte payment, and it adds 119 bytes to the transaction that later
  spends it. kaspa-ots-chain reports 7,436 bytes for a donor topping up a
  vault directly, because the vault's script travels with every
  transaction that touches the vault.
- **The loop bounds are paid by every payment.** The row with 64 inputs
  and 8 outputs is 12,350 bytes against 10,524 for the shipped bounds,
  whether a payment uses the room or not.
- **The reserve matters.** The account and the one-time-signature
  controller come back in every payment, and storage mass penalizes
  small outputs. With 1 or 2 KAS in each, storage mass sets the fee
  floor at 7,796,600 and 3,801,600 sompi, and 6 and 13 such payments
  fill a block. From 5 KAS up it no longer does, with these amounts.
- **Opening takes two transactions** of 301 bytes each: one for the
  one-time-signature controller and one for the account that names it.
- **A token transfer costs what the token's script costs.** The KCC-20
  reference program is 4,031 bytes and travels in the witness of every
  token input. A spend that moves one token output to one payee is
  14,766 bytes, and one that merges three is 22,954. The controller's
  witness is the same 9,729 bytes. Whether the account holds the tokens
  by its account ID or at its address makes one byte of difference.
- **A token output is a UTXO, and small ones are expensive.** With 1 KAS
  in each token output, a transfer that keeps change has a fee floor of
  8,062,900 sompi and six fit in a block, against 2,991,800 and 16 with
  5 KAS or more.
- **Verification work is kaspa-ots-chain's**: 480 chain hashes on chain.
  The one-time-signature controller's 192,234 script units in the
  one-asset payment are of the same order as the 178,511 to 183,197
  that project reports for its own vaults.
