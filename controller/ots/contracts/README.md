# Contracts

The one script of this package, written in
[Argent](https://github.com/argent-lang/argent): one app with one actor
and one entry.

| File | What it is |
| --- | --- |
| [`ots_controller.ag`](ots_controller.ag) | The actor `OtsController`, its state `OtsState` and its one entry `authorize`: the guard, the signed message, the signature check and the successor. It imports `effects.ag` and kaspa-ots-chain's verifier. |
| [`effects.ag`](effects.ag) | `checked_effects`, a function that `ots_controller.ag` imports. It is no app of its own. It pins the transaction's version, subnetwork, gas and payload, puts the controller's successor at the output with the index the controller is spent at, and rebuilds the commitment to every input and every output. The two loop bounds are constants at the top. |
| [`generated/`](generated/) | `OtsController.sil`: the Silverscript the pinned Argent compiler produces for the actor. |

Compiled, the script is 7,604 bytes.
`the_script_size_is_the_recorded_one` in
[`tests/generated.rs`](../tests/generated.rs) records the size.
kaspa-ots-chain's vault, which holds the same verifier, is 7,073 bytes
(published there).

The script is an endpoint. It names no other controller, and it has no
rule about who names it or at which input it stands. Its one rule about
position is relative: the successor stands at the output with the index
the controller is spent at
(`the_controllers_successor_stands_at_its_own_index` in
[`tests/necessity.rs`](../tests/necessity.rs)). So an account can name
it directly, and a step can stand in front of it.

No step is here. The recoverable controller and the placeholder,
`recoverable.ag` and `closed.ag`, are in
[kaa-controller-recoverable](../../recoverable/README.md).
The one other Argent source of this package is a test
fixture, [`tests/contracts/pass.ag`](../tests/contracts/pass.ag): the
step of [`tests/path.rs`](../tests/path.rs). It is no shipped script.

The bounds in `effects.ag` are part of the script. The compiler unrolls
the loops over inputs and outputs, so the shipped bounds, 16 inputs and
8 outputs, are in the 7,604 bytes
(`the_bounds_in_the_contract_are_the_shipped_bounds` in
[`tests/generated.rs`](../tests/generated.rs)). The framework's account
and asset do not depend on them.

The signature verifier is **not here**. `ots_controller.ag` imports
`recover_key` from the kaspa-ots-chain checkout:

```
import "../../kaspa-ots-chain/contracts/ots.ag";
```

That file is used as it is at commit `1ceab42`. A test compares its hash
with a recorded value, so a changed upstream file is noticed
(`the_verifier_is_upstreams_file_imported_and_not_copied`).

## `generated/`

The Silverscript the pinned Argent compiler produces for the actor. It
is checked in so that what actually runs can be read and diffed. A test
fails if the file is stale, or if the directory holds anything else
(`checked_in_silverscript_is_current`):

```sh
cargo test --test generated                          # compare
KAA_UPDATE_GENERATED=1 cargo test --test generated   # rewrite
```

## Other bounds

Changing a bound changes the script, and so its script hash: a
one-time-signature controller compiled with other bounds is another
script, and an output of the one is none of the other
(`other_bounds_are_another_type` in
[`tests/bounds.rs`](../tests/bounds.rs)).
`Scripts::compile_with_bounds` compiles a variant without editing these
files. [docs/measurements.md](../docs/measurements.md) shows what the
bounds cost.

[docs/protocol.md](../docs/protocol.md) gives the witness of the script
and the exact bytes it rebuilds.
