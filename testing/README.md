# kaa-testing

What the tests, walkthroughs and benchmarks of every crate share. No
library depends on it: each crate lists it under its dev-dependencies
only.

| Path | What it holds |
| --- | --- |
| [`src/engine.rs`](src/engine.rs) | Runs an input in Rusty Kaspa's script engine with its committed budget or none (`execute_input`, `run`), and asserts that inputs pass (`assert_passes`, `assert_accepted`). |
| [`src/budget.rs`](src/budget.rs), [`src/measurement.rs`](src/measurement.rs) | `Budget`, and `Measurement`: a transaction's size, mass and relay fee floor. |
| [`src/coins.rs`](src/coins.rs) | The public test keys, ordinary coins and their witnesses, and deposits to an account's address. |
| [`src/without_rule.rs`](src/without_rule.rs) | `WithoutRule`: `without_rule` on an `Account`, an `Address` or a `Kit` takes one rule out of the script, and `replacing` puts given code in its place, for a test that shows what the rule stops. |
| [`src/is_standard.rs`](src/is_standard.rs) | `IsStandard`: whether an `Account` or an `Address` is the standard one, its standard script with its own covenant ID in the slot. The framework makes no other. |
| [`src/tokens.rs`](src/tokens.rs) | The KCC-20 reference token, compiled from its source and accepted only if it is the program it publishes, and what a test does with it: key holders and token outputs. Needs the submodule `upstream/kcc20-reference`. |
| [`src/minter.rs`](src/minter.rs) | `Minter`, which mints the reference token. |
| [`src/witness.rs`](src/witness.rs) | The witness of any compiled app, written without a kit, so that a test can build what the runtime would refuse to. |

Every key and coin here is a public test value. Never use one with real
funds.

**Taking a rule out.** The tests show what each rule of a script stops by
taking it out of a copy. For the account and the address, `without_rule`
puts code that does nothing of the rule in place of its block, padded
with `OpNop`, in the open bytes of kaa-core-account: the script keeps its
length, so the account's successors carry the same copy. A kit with the
rule taken out opens accounts with that copy, which have their own
account IDs. Any build can write those bytes, and `IsStandard` tells
such a script apart. The controllers are compiled from Argent,
and the functions that compile an edited copy exist only with the
feature `test-hooks` of the crate whose script it is, which only its own
tests turn on.
