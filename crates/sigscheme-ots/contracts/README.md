# Contracts

The one script of this package, written in
[Argent](https://github.com/argent-lang/argent): one app with one actor
and one entry.

| File | What it is |
| --- | --- |
| [`ots_controller.ag`](ots_controller.ag) | The actor `OtsController`, its state `OtsState` and its one entry `authorize`: the guard, the successor at the output with the index the controller is spent at, the two checks of the helper signature that tie `m` to the engine's signing hash, the signed message, the signature check and the successor's value. It imports kaspa-ots-chain's verifier. |
| [`generated/`](generated/) | `OtsController.sil`: the Silverscript the pinned Argent compiler produces for the actor. |

Compiled, the script is 6,586 bytes.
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
[kaa-policy-recoverable](../../policy-recoverable/README.md).
The one other Argent source of this package is a test
fixture, [`tests/contracts/pass.ag`](../tests/contracts/pass.ag): the
step of [`tests/path.rs`](../tests/path.rs). It is no shipped script.

The script has no loop and no bound. It reads no input or output by
index but its own successor, and the engine's signing hash covers the
rest, however many inputs and outputs there are
(`the_script_has_no_bound_and_holds_the_public_helper_key` in
[`tests/generated.rs`](../tests/generated.rs)). It holds the helper
key, the public key of the private key 1, which is public by design and
authorizes nothing.

The signature verifier is **not here**. `ots_controller.ag` imports
`recover_key` from the kaspa-ots-chain checkout:

```
import "../../../upstream/kaspa-ots-chain/contracts/ots.ag";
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

## Edited copies

Changing a line changes the script, and so its script hash: an edited
copy of the one-time-signature controller is another script, and an
output of the one is none of the other. `Scripts::compile_edited`
compiles such a copy without touching these files. The tests use it to
remove one rule at a time ([`tests/necessity.rs`](../tests/necessity.rs)).

[docs/protocol.md](../docs/protocol.md) gives the witness of the script
and the exact bytes it signs.
