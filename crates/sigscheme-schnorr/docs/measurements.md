# Measurements

What the reference payment costs when the account names the Schnorr
controller, and how that compares with the one-time-signature
controller.

Reproduce with, from the repository root:

```sh
cargo test --offline -p kaa-sigscheme-schnorr --test measurements -- --nocapture
```

The test is `what_the_reference_payment_costs` in
[`tests/measurements.rs`](../tests/measurements.rs). It prints the table
below and fails if a number differs from the one it records. The library
assembles the payment, runs every input in Rusty Kaspa's script engine
under its committed budget and commits the storage mass. The masses are
kaa-account's `Measurement::take` with the pinned mainnet parameters, and
the relay fee floor is its `check_relay_fee`. **These are offline
measurements.** No transaction was submitted to a node.

The payment is the one the one-time-signature controller's benchmark
measures, with this controller in its place: the account and the
controller hold 20 KAS each, the account holds one asset of 100 KAS,
60 KAS go to an ordinary script and the rest, less a fee of 5,000,000
sompi, goes back to the account's address. The account is input 0, the
controller input 1 and the asset input 2. The key stays the same.

## The run

| What | Measured |
| --- | ---: |
| Script of the Schnorr controller | 143 bytes |
| Opening of the controller: transaction bytes | 301 |
| Opening of the controller: compute, transient, storage mass | 1,671 / 1,204 / 1,502 |
| Payment: inputs, outputs | 3, 4 |
| Payment: transaction bytes (estimated serialized size) | 1,041 |
| Payment: input 0, the account: witness bytes, script units | 193, 1,582 |
| Payment: input 1, the Schnorr controller: witness bytes, script units | 248, 101,439 |
| Payment: input 2, the asset: witness bytes, script units | 65, 192 |
| Payment: compute mass | 3,511 |
| Payment: transient mass | 4,164 |
| Payment: storage mass | 2,631 |
| Payment: fee | 5,000,000 sompi |
| Payment: relay fee floor | 351,100 sompi |
| Payment: transactions per block, by mass alone | 142 |

"Transaction bytes" is the engine's estimated serialized size. "Script
units" is what the input's script used of its compute budget. The relay
fee floor is 100 sompi per gram of the largest of the payment's
normalized masses. "Transactions per block" is the smallest quotient of
a block's compute, transient and storage mass limits by the payment's
own, for a block that holds nothing else. Throughput depends on more
than mass, and none of it was measured.

The controller's script runs one signature check, and the engine
charges a signature operation a fixed number of script units, whatever
the transaction. The account's and the asset's scripts check no
signature and use 1,582 and 192 units. How the controller's 101,439
units split between the signature check and the rest of its script was
not measured.

The controller's witness is the 64-byte signature, the 32-byte next key,
the 4-byte dispatch tag and the 143-byte script, each with its push
([protocol.md](protocol.md#the-witness)). Replacing the key costs the
same bytes as keeping it.

## Compared with the one-time-signature controller

The other column is the one-time-signature controller's benchmark,
measured in that package, not here: see
[its measurements](../../sigscheme-ots/docs/measurements.md#one-signature-n-assets-one-payee-and-change).
The payment is the same in kind and amount.

| | Schnorr controller | One-time-signature controller |
| --- | ---: | ---: |
| Script bytes | 143 | 6,586 |
| Controller witness bytes | 248 | 8,810 |
| Controller script units | 101,439 | 379,168 |
| Transaction bytes | 1,041 | 9,603 |
| Compute mass | 3,511 | 14,773 |
| Transient mass | 4,164 | 38,412 |
| Storage mass | 2,631 | 2,631 |
| Relay fee floor (sompi) | 351,100 | 1,920,600 |
| Transactions per block, by mass alone | 142 | 26 |

The payment is 8,562 bytes smaller. The storage mass is the same,
because it depends on the amounts of the inputs and outputs, and they
are the same.

The two controllers do not offer the same thing. Each key of the
one-time-signature controller signs once, and its signature is
hash-based. This controller's key signs as often as its holder wants,
and its signature is an elliptic-curve signature. See [security.md](security.md#the-claim).

## Not measured here

- A payment with more than one asset. The witness of the controller does
  not change with the number of inputs and outputs. That each further
  input and output adds bytes and mass as in the one-time-signature
  controller's table is expected and not measured.
- A payment behind a recoverable controller, a repair, and a repair
  through a lower level. The composition tests run all three and
  measure none.
- Token transfers. `one_signature_moves_kas_and_tokens` runs one and
  measures nothing.
- The opening of the account and a deposit to its address. They do not
  depend on the controller and are measured in the one-time-signature
  controller's benchmark.
