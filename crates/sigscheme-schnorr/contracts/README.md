# Contracts

The one script of this package, written in
[Argent](https://github.com/argent-lang/argent): one app with one actor
and one entry.

| File | What it is |
| --- | --- |
| [`schnorr_controller.ag`](schnorr_controller.ag) | The actor `SchnorrController`, its state `SchnorrState` (one 32-byte x-only public key) and its one entry `authorize(signature, next_key)`: the successor at the output with the index the controller is spent at, the signature check with the hash type byte for "all" appended by the script, and the successor's value. |
| [`generated/`](generated/) | `SchnorrController.sil`: the Silverscript the pinned Argent compiler produces for the actor. |

Compiled, the script is 143 bytes
(`the_script_size_is_the_recorded_one` in
[`tests/generated.rs`](../tests/generated.rs)).

## The script, line by line

```
entry authorize(byte[64] signature, byte[32] next_key) emits next: SchnorrController {
    require(OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex);         // 1
    require(checkSig(sig(byte[65](byte[](signature + byte[1](0x01)))), pubkey(key)));    // 2
    require(next.value == self.value);                                                   // 3
    SchnorrState updated = { key: next_key };
    become next <- SchnorrController(updated);                                           // 4
}
```

| Line | What it does |
| --- | --- |
| The entry | The one entry. It takes a 64-byte signature and the next key, and returns exactly one successor of this actor. The compiled script checks on entry that the signature is 64 bytes (`signatures_of_the_wrong_length_are_refused`). |
| 1 | The successor stands at the output with the index the controller is spent at. |
| 2 | The signature, with the byte 0x01 for hash type "all" appended, is a BIP-340 signature by `key` over the engine's signing hash of this input. |
| 3 | The successor keeps the controller's value. |
| 4 | The successor holds `next_key`. |

The compiler writes two more rules for `emits next`, which stand in the
generated Silverscript and not in the source: the controller authorizes
exactly one output, and that output holds this script with the new
state.

The script is an endpoint. It names no other controller and has no rule
about who names it or at which input it stands. It reads no input or
output but its own successor, and it names no covenant ID
(`the_script_reads_no_account_and_no_other_input_or_output` in
[`tests/generated.rs`](../tests/generated.rs)). The engine's signing
hash covers the rest, the account included. Which of the three
`require`s is needed against whom is in
[docs/security.md](../docs/security.md#each-rule-is-necessary).

The script has no loop and no bound. It checks one signature
(`the_compiler_emits_one_signature_check_with_the_type_byte_appended`).

## `generated/`

The Silverscript the pinned Argent compiler produces for the actor. It
is checked in so that what actually runs can be read and diffed. A test
fails if the file is stale, or if the directory holds anything else
(`checked_in_silverscript_is_current`):

```sh
cargo test --test generated                          # compare
KAA_UPDATE_GENERATED=1 cargo test --test generated   # rewrite
```

Edit `schnorr_controller.ag`, never the generated file.
