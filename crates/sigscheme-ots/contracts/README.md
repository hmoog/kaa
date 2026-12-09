# Contracts

The one script of this package, written in
[Argent](https://github.com/argent-lang/argent): one app with one actor
and one entry.

| File | What it is |
| --- | --- |
| [`sigscheme.ag`](sigscheme.ag) | The actor `SigScheme`, its state `SigSchemeState` and its one entry `authorize`: the guard, the successor at the output with the index the controller is spent at, the two checks of the helper signature that tie `m` to the engine's signing hash, the signed message, the signature check and the successor's value. It writes the tagged hashes and the verifier out itself and imports `ots.ag` for two helpers. |
| [`ots.ag`](ots.ag) | Functions only: the verifier of the one-time signature, `recover_key`, and every tagged hash the script computes, `spend_digest` and `link`, for other packages to import, and the two helpers `chain_end` and `nibble_sum`. A copy of kaspa-ots-chain's `contracts/ots.ag` at commit `1ceab42`, with this package's tags. |
| [`generated/`](generated/) | `SigScheme.sil`: the Silverscript the pinned Argent compiler produces for the actor. |

Compiled, the script is 6,567 bytes.
`the_script_size_is_the_recorded_one` in
[`tests/generated.rs`](../tests/generated.rs) records the size.
kaspa-ots-chain's vault, which holds the verifier this one is copied
from, is 7,073 bytes (published there).

The script is a sigscheme. It names no other controller, and it has no
rule about who names it or at which input it stands. Its one rule about
position is relative: the successor stands at the output with the index
the controller is spent at
(`the_controllers_successor_stands_at_its_own_index` in
[`tests/necessity.rs`](../tests/necessity.rs)). So an account can name
it directly, and a policy can stand in front of it.

No policy is here. The recovery policy and the placeholder,
`policy.ag` and `closed.ag`, are in
[kaa-policy-recovery](../../policy-recovery/README.md).
The other Argent sources of this package are test fixtures:
[`tests/contracts/pass.ag`](../tests/contracts/pass.ag), the policy of
[`tests/path.rs`](../tests/path.rs), and
[`tests/contracts/hashes.ag`](../tests/contracts/hashes.ag), which runs
the tagged hashes of `ots.ag` against the library's in
[`tests/tags.rs`](../tests/tags.rs). Neither is a shipped script.

The script has no bound. Its two loops are the verifier's, over the 64
chain values of the proof, with fixed bounds. It reads no input or
output by index but its own successor, and the engine's signing hash
covers the rest, however many inputs and outputs there are
(`the_script_has_no_bound_and_holds_the_public_helper_key` in
[`tests/generated.rs`](../tests/generated.rs)). It holds the helper
key, the public key of the private key 1, which is public by design and
authorizes nothing.

The signature verifier is in `ots.ag`, which `sigscheme.ag` imports:

```
import "ots.ag";
```

`ots.ag` is kaspa-ots-chain's `contracts/ots.ag` at commit `1ceab42`
with three changes, which its header lists: the tags are this package's
own bytes, the two tagged hashes `sigscheme.ag` computes besides the
public key are functions of that file (`spend_digest` and `link`), and
the function that hashes a chain value to its chain end is called
`chain_end`. `sigscheme.ag` defines no function, and `ots.ag` holds
functions only (`the_verifier_is_imported_from_its_own_file`).

`sigscheme.ag` calls only `chain_end` and `nibble_sum` of `ots.ag`. It
writes the three tagged hashes out itself, each with its one-byte tag,
which saves the cost of a function call: the digest a key signs, the
body of `recover_key` and the link rule's two guards. Each is the body
of the function of `ots.ag` for the same hash, with the script's
arguments in place of its parameters, and each tag is spelled once in
`ots.ag`, in the function of its hash, with the byte the library's
function for the same hash uses
(`every_tag_is_one_private_byte_spelled_in_its_two_functions_and_in_the_packages_script`
in [`tests/tags.rs`](../tests/tags.rs)). The Rust function, the Argent
function and the script's own expression of each give the same bytes
(`each_tagged_hash_gives_the_same_bytes_in_rust_in_its_argent_function_and_in_the_script`).
The functions stay in `ots.ag` for other packages, which import them
and never spell a tag of this package
([types.md](../../account/docs/types.md#4-its-tags-its-signatures-and-its-keys-are-its-own)).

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
copy of the one-time-signature sigscheme is another script, and an
output of the one is none of the other. `Scripts::compile_edited`
compiles such a copy without touching these files. The tests use it to
remove one rule at a time ([`tests/necessity.rs`](../tests/necessity.rs)).

[docs/protocol.md](../docs/protocol.md) gives the witness of the script
and the exact bytes it signs.
