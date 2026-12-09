# Tests

123 tests in ten files. Every transaction in them runs in Rusty Kaspa's
script engine with covenant rules on. That is local execution, not
acceptance by a node. Every key, seed and coin is a public test value.

```sh
cargo test                       # everything
cargo test --test necessity      # one file
cargo test --test bounds -- --nocapture           # prints the sizes it measures
```

In every file but `path.rs` the account names the one-time-signature
controller directly: the account is input 0, the controller is input 1,
and the assets follow from input 2.

| File | Tests | What it shows |
| --- | ---: | --- |
| [`spend.rs`](spend.rs) | 6 | The life of an account that names the controller directly: open, receive at the address, pay by one signature, pay again, start a fresh chain with the last key. The opening of the controller is one output of this script. The key points the account at another controller, and the old chain signs for it no more. The smallest spend is the account and its controller, 2 inputs and 2 outputs. The message bytes equal the ones [docs/protocol.md](../docs/protocol.md) gives. A lock time is signed and carried. |
| [`adversarial.rs`](adversarial.rs) | 20 | A signed transaction with one thing changed is refused: payee, amounts, outputs, assets, the two successors, metadata, bindings, proof, positions. Nothing can be appended to it. Where the owner's key signs the changed layout itself, the test says what still refuses: the account when the controller is not at input 1, the assets when their account is not in the transaction. |
| [`replay.rs`](replay.rs) | 11 | A signature serves one transaction: not a later guard, not another one-time-signature controller, not another account that names the same one. Chain order and the last key's replacement head. And the script accepting two transactions under one key, which only the journal prevents. |
| [`tokens.rs`](tokens.rs) | 14 | KCC-20 tokens of the reference implementation: received by account ID or at the address without the account's keys, moved with KAS by one signature, signed for output by output, never carried along unsigned. Tokens follow the account wherever its key moves it. What the signer refuses and why. |
| [`bounds.rs`](bounds.rs) | 4 | The largest payment the shipped script allows passes under committed budgets: 14 assets and 6 payees beside the account and the controller. One more input or output is refused. Other bounds are another script. |
| [`necessity.rs`](necessity.rs) | 21 | Each rule of the one-time-signature controller's script (`ots_controller.ag` with `effects.ag`), removed in a compiled copy: the transaction the shipped script refuses and the copy accepts. Rules with no such transaction are recorded as such, with what covers for them. One case cuts nothing: two one-time-signature controllers sign one transaction, and every input passes the shipped script. |
| [`path.rs`](path.rs) | 6 | The controller behind controllers it does not know. A fixture stands between the account and the controller, once and twice. The controller signs one input further back for each, its signature covers every step, and a token moves from behind a step. The library refuses what it can see is wrong with a path, a step that comes back changed among it unless the spend says it is a repair, and the journal runs the rest in the script engine before it binds a key. |
| [`generated.rs`](generated.rs) | 5 | The checked-in Silverscript is current, the app holds one actor with one entry, the bounds in the contract are the shipped ones, the script has the recorded size, and the verifier is kaspa-ots-chain's file, imported and unchanged. |
| [`wallet_journal.rs`](wallet_journal.rs) | 23 | The signing journal: one message per key, crash points, damaged files, two processes, no secrets in output. A key of the chain can move the account, and nobody raises a signed fee. And what it cannot prevent or repair: a restored copy that signs twice, and a stuck chain, which is the end of an account that names the controller directly. |
| [`engine_hash.rs`](engine_hash.rs) | 13 | An experiment, not the shipped script. The fixture [`contracts/engine_hash.ag`](contracts/engine_hash.ag) is a copy of the controller that signs the engine's own signing hash of the transaction in the place of the commitment `effects.ag` builds in loops. A signature by a public helper key, checked with `OpCheckSig` against the engine's hash and with `OpCheckSigFromStack` against a value in the witness, ties the two together. The reference payment passes. A transaction changed after signing is refused with the old witness, with a fresh helper signature, and with the new hash in the witness. A copy without either helper check accepts one of these. The hash leaves out the amounts of the other inputs. Spends past the shipped bounds pass. `measured_beside_the_shipped_controller` prints sizes and mass beside the shipped controller with `-- --nocapture`. Its outputs hold the benchmark's 20 KAS, so that the shipped rows are the benchmark's. |

`generated.rs` runs no transaction. It compares files, sizes and
sources.

Test names say "controller" for the one-time-signature controller. One
name stands in two files:
`the_controllers_successor_stands_at_its_own_index` is a test of
`adversarial.rs` and a test of `necessity.rs`.

The tests of this controller together with a recoverable controller
live in the other package,
[kaa-controller-recoverable](../../recoverable/tests/README.md):
[`tests/signed_paths.rs`](../../recoverable/tests/signed_paths.rs)
for one recoverable controller with key chains in its two slots, and
[`tests/signed_chain.rs`](../../recoverable/tests/signed_chain.rs)
for a chain of levels and its repairs. That package takes this crate
as a dev-dependency. This crate does not depend on it, and no test here
runs a recoverable controller or a placeholder.

## Fixtures

[`common/mod.rs`](common/mod.rs) holds the fixtures: the compiled
scripts, key chains (`Chain`), funding, and the openings.
`open_ots_controller` and `open_account_naming` open one output each.
`open_account` makes the two openings of an account that names a
controller directly. `spend` is a plan in that layout, with no path.
`Raw` is the same transaction described piece by piece, so that a test
can build it wrong on purpose. The token fixtures are there too: the
reference token rebuilt from the submodule `upstream/kcc20-reference`,
its public minter, and token witnesses written by hand.

[`contracts/pass.ag`](contracts/pass.ag) is the fixture of `path.rs`: a
controller that holds no key, names one output, asks for it among the
inputs and comes back as it is at the output with its own index. It has
no rule about the account. `path.rs` compiles it and hands it to the
library as a step. It stands for any controller between an account and
this one. It is not a shipped type.

Every opened output holds 2 KAS (`RESERVE`), and payments pay the
common fee of 5,000,000 sompi (`FEE`). A payment returns two outputs of
2 KAS. Storage mass penalizes small outputs, and beside one large input
it sets the relay fee floor: the payment of `bounds.rs` that fans one
asset out to six payees has a floor of 4,176,700 sompi. The common fee
covers that one too. Payments that move tokens pay three times the
common fee, because a token input carries the token program in its
witness and a token output is small.

## How a refusal is checked

A test that expects a refusal first checks that the untampered
transaction passes, then names the input whose script must fail. A
transaction that fails for an unrelated reason would otherwise prove
nothing.

`assert_rejected` also requires the transaction to be well bound: every
output bound to a covenant continues that of the input that admits it,
or starts one. The engine refuses any other transaction before a script
runs, and such a failure says nothing about a script. Where that is the
point of a case, the test says so with `assert_not_well_bound`
(`the_signature_covers_every_step` in [`path.rs`](path.rs)).

Two scripts stand in front of every asset in a payment: the account's
and the one-time-signature controller's. A change is often refused by
both. A test asserts on the input that enforces the rule it is about.
Where both refuse, it says so and asserts each. Where one input must be
the only one that refuses, it runs every other input and requires it to
pass.

`necessity.rs` goes one step further. Each case runs the same
transaction against the shipped script, which must refuse it, and
against a copy with one rule cut out, which must accept every input of
it. A copy is another script, so each case opens its own
one-time-signature controller and account.

## One-time keys in tests

Most tests sign with a raw `SigningKey` and no journal, so that they can
sign things the journal would refuse. Only `wallet_journal.rs`, two
tests in `tokens.rs`, one in `path.rs` and the demo use `Wallet`.
Signing raw gives up the one-time guarantee. Do not copy that pattern
into a wallet.

## Build time

The first build compiles Rusty Kaspa's script engine and takes several
minutes. `necessity.rs` compiles a copy of the script for each rule it
removes and takes the longest to run.
