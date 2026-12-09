# Measurements

What a payment signed by the masked Schnorr controller costs. Every
number here is printed by a test of this package. Reproduce with, from
the root of the workspace:

```sh
cargo test --offline -p kaa-controller-masked-schnorr --test measure -- --nocapture
cargo test --offline -p kaa-controller-masked-schnorr --test composition -- --nocapture
```

or, from this package's folder, `cargo test --test measure -- --nocapture`
and `cargo test --test composition -- --nocapture`.

The tests build synthetic funding, run every input in Rusty Kaspa's
script engine under the budget the library commits, and compute masses
with the pinned mainnet parameters through kaa-account's
`Measurement::take`. **These are offline measurements.** No transaction
was submitted to a node. Transaction bytes are the estimated serialized
size. "Txs/block" is the smallest quotient of a block's compute,
transient and storage mass limits by the transaction's own, for a block
that holds nothing else. Every signature is deterministic and every key
is a public test value, so a run prints the same numbers each time.

## The reference payment

`what_the_reference_payment_costs` in
[`tests/measure.rs`](../tests/measure.rs) measures the payment that
kaa-controller-ots's benchmark measures: the account and the controller
hold 20 KAS each, the account names the controller directly, one asset
of 100 KAS pays 60 KAS to a payee, 39.95 KAS go back to the account's
address as change, and the fee is 0.05 KAS. The transaction has 3
inputs and 4 outputs. The library assembles it with `Spend::prove`,
which commits the storage mass and checks the relay fee floor. The test
fails if one of the numbers changes.

| What | Measured |
| --- | ---: |
| Script of the masked Schnorr controller | 191 bytes |
| Witness of the controller's input | 329 bytes |
| Estimated transaction bytes | 1,122 |
| The controller's script units | 102,035 |
| Compute mass | 3,592 |
| Transient mass | 4,488 |
| Storage mass | 2,631 |
| Relay fee floor | 359,200 sompi |
| Fee paid | 5,000,000 sompi |
| Txs/block | 139 |

The witness of the controller's input is the key, the signature, the
next commitment, the dispatch tag and the script, each with its push
opcode: 33 + 65 + 33 + 5 + 193 = 329 bytes
(`the_witness_is_the_layout_the_protocol_document_gives` in
[`tests/spend.rs`](../tests/spend.rs) checks that sum).

Each input, in order:

| Input | Witness bytes | Script units |
| --- | ---: | ---: |
| 0, the account | 193 | 1,582 |
| 1, the masked Schnorr controller | 329 | 102,035 |
| 2, the asset | 65 | 192 |

The storage mass is set by the outputs and their amounts, not by the
controller. It is the same, 2,631, in kaa-controller-ots's measurement
of this payment, which has the same amounts.

## Openings

The same test prints the two openings it makes, each with a reserve of
20 KAS.

| Transaction | Estimated tx bytes | Compute mass | Storage mass |
| --- | ---: | ---: | ---: |
| Open the masked Schnorr controller | 301 | 1,671 | 1,502 |
| Open the account that names it | 301 | 1,671 | 1,502 |

The opening of the controller holds the hash of the script, so its size
does not depend on the script's.

## Behind a recoverable controller

Two of the tests of [`tests/composition.rs`](../tests/composition.rs)
print what they run. The repair through a lower level,
`a_repair_through_a_lower_level_passes`, prints nothing and is not
measured. The account is input 0, the recoverable controller
of kaa-controller-recoverable is input 1, the masked Schnorr controller
input 2 and the asset input 3. The amounts are those of the tests, not
of the reference payment: reserves of 2 KAS, an asset of 10 KAS and a
fee of 0.05 KAS. So only bytes and script units are given here.

| Transaction | Inputs | Outputs | Estimated tx bytes | Script units of each input, in order |
| --- | ---: | ---: | ---: | --- |
| A payment through the recoverable controller's spend path, `as_the_spend_controller_of_a_recoverable_controller_a_payment_passes` | 4 | 5 | 1,517 | 1,582, 742, 102,035, 192 |
| A repair through its recovery path, `as_the_recovery_controller_of_a_recoverable_controller_a_repair_passes` | 4 | 4 | 1,531 | 1,582, 2,070, 102,035, 192 |

The recoverable controller's spend path holds the input right before
it, where the account stands. These numbers are what the script at
this commit gives.

## Compared with the one-time-signature controller

The rows for kaa-controller-ots are that package's benchmark,
`cargo run --offline -p kaa-controller-ots --bin bench`, run in the
same workspace for this comparison. Its numbers are in
[its measurements](../../ots/docs/measurements.md).

| The reference payment, named by the account | Estimated tx bytes | Controller witness bytes | Controller script units | Compute mass | Transient mass | Storage mass | Txs/block |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| kaa-controller-ots | 9,603 | 8,810 | 379,168 | 14,773 | 38,412 | 2,631 | 26 |
| kaa-controller-masked-schnorr | 1,122 | 329 | 102,035 | 3,592 | 4,488 | 2,631 | 139 |

The two controllers do different things. The one-time-signature
controller verifies a hash-based one-time signature in script. This
one checks one BIP-340 signature with the engine's opcode. The table
compares cost, not what either protects.
