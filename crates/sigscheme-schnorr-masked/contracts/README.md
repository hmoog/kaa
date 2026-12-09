# Contracts

The one script of this package, written in
[Argent](https://github.com/argent-lang/argent). It is an app of its
own with one actor.

| File | Actor | Entry | Compiled | What it is |
| --- | --- | --- | ---: | --- |
| [`sigscheme.ag`](sigscheme.ag) | `SigScheme` | `authorize(key, signature, next_commitment)` | 174 bytes | The masked Schnorr sigscheme. It holds a BLAKE3 commitment to a BIP-340 x-only public key and is spent by that key and a signature by it over the engine's signing hash of its input, with hash type "all". Its successor holds a new commitment. |
| [`commitment.ag`](commitment.ag) | none | none | none | One function, `key_commitment`: the commitment to a key under this package's one-byte tag, for other packages to import. `sigscheme.ag` writes its body out instead of importing it. |

The app is `KaaSigschemeSchnorrMasked`. The file imports nothing. Its
state is one field, `commitment`, 32 bytes. Its entry checks, in this
order:

1. The key given is the one the commitment was made of: BLAKE3 over the
   byte 0x01 and the 32 bytes of the key equals the commitment. The
   script writes this hash out itself, which saves the cost of a
   function call, and what it writes is the body of `key_commitment`.
   The tag is spelled there, in `key_commitment` and in the library's
   `commitment` only
   (`the_tag_is_one_private_byte_spelled_in_its_two_functions_and_in_the_packages_script`
   in [`tests/generated.rs`](../tests/generated.rs)).
2. The signature is by that key over the engine's signing hash of this
   input. The script appends the hash type byte 0x01, "all", to the 64
   bytes of the witness and hands the result to `OpCheckSig`.
3. The next commitment is not the current one.
4. The successor stands at the output with the index this controller is
   spent at.
5. The successor keeps this controller's value.

Then the successor holds `next_commitment`. For `emits next` the
compiler adds that this input admits exactly one output and that the
output holds this script with the new state. It also checks the length
of each argument on entry: 32, 64 and 32 bytes.

[docs/protocol.md](../docs/protocol.md) gives every byte, and
[docs/security.md](../docs/security.md#each-rule-and-what-it-stops)
says what gets through without each rule.
`the_app_holds_one_actor_with_one_entry` and
`the_script_size_is_the_recorded_one` in
[`tests/generated.rs`](../tests/generated.rs) hold the table above
against the compiled script.

## `generated/`

| File | From |
| --- | --- |
| [`generated/SigScheme.sil`](generated/SigScheme.sil) | `sigscheme.ag` |

This is the Silverscript the pinned Argent compiler produces from the
contract. It is checked in so that what is compiled into the script can
be read and compared without a build. It also shows the rules the
compiler writes for `emits next`, which stand in no source file.

`checked_in_silverscript_is_current` in
[`tests/generated.rs`](../tests/generated.rs) compiles the contract and
compares the result with the file byte for byte. It fails if the file
is missing or stale, and if the directory holds any other file.

```sh
cargo test --test generated                          # compare
KAA_UPDATE_GENERATED=1 cargo test --test generated   # rewrite
```

[`tests/necessity.rs`](../tests/necessity.rs) uses the generated
Silverscript a second way. A copy of the contract with one rule removed
must compile to the shipped Silverscript without the one line that rule
compiles to.

## Compiling

The crate compiles the contract itself through `Scripts::compile`,
with the pinned Argent compiler as a library dependency. The tests do
that on every run, so no `argentc` binary is needed.
