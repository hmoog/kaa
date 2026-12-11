# kaa-devkit-tests

What the tests, examples and benchmarks of every crate share. No
library depends on it: each crate lists it under its dev-dependencies
only.

| Path | What it holds |
| --- | --- |
| [`src/engine.rs`](src/engine.rs) | Runs an input in Rusty Kaspa's script engine with its committed budget or none (`execute_input`, `run`), and asserts that inputs pass (`assert_passes`, `assert_accepted`). |
| [`src/budget.rs`](src/budget.rs), [`src/measurement.rs`](src/measurement.rs) | `Budget`, and `Measurement`: a transaction's size, mass and relay fee floor. |
| [`src/coins.rs`](src/coins.rs) | The public test keys, ordinary coins and their witnesses, the standard framework, and deposits to an account's address. |
| [`src/tokens.rs`](src/tokens.rs) | The KCC-20 reference token, compiled from its source and accepted only if it is the program it publishes, and what a test does with it: key holders and token outputs. Needs the submodule `upstream/kcc20-reference`. |
| [`src/minter.rs`](src/minter.rs) | `Minter`, which mints the reference token. |
| [`src/witness.rs`](src/witness.rs) | The witness of any compiled app, written without a kit, so that a test can build what the runtime would refuse to. |

Every key and coin here is a public test value. Never use one with real
funds.

**Test hooks.** The tests show what each rule of a script stops by
taking it out of a copy. The functions that make such copies exist only
with the feature `test-hooks` of the crate whose script it is:
kaa-account's for the account and the address, each controller's crate
for its own scripts. This crate turns the account's on, and each
controller's crate turns its own on for its own tests. A library or
wallet never enables it, so a build that signs has no way to make a
weakened script.
