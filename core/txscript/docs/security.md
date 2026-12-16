# kaa-core-txscript: security

What the crate guarantees, and the tests that show it. What the
assembled code does on chain is the guarantee of the crate that writes
it, as [kaa-core-account](../../account/docs/security.md) shows for the
account and the address.

## What it guarantees

> `Asm::assemble` writes each opcode as it is, each push and number in
> the form Kaspa's `ScriptBuilder` writes it, and each built-in as its
> listing. It notes where each labeled block stands, and refuses code
> whose length is not the one asked for, a label left out, and a label
> used twice. In a `const`, a refusal stops the build.
>
> `opcodes` holds Kaspa's opcodes, and `RedeemScript` writes the script public
> key and the signature script Kaspa writes for a redeem script of 2 to
> 255 bytes, and refuses other lengths.

## Evidence

| Property | Test |
| --- | --- |
| Every push of 0 to 75 bytes, and of every single byte, is the one `ScriptBuilder::add_data` writes. | `a_push_is_the_one_kaspa_writes` |
| Every number from -1,000 to 1,000, those around each power of two where a number takes another byte, and the widest, is the push `ScriptBuilder::add_i64` writes. | `a_number_is_the_one_kaspa_writes` |
| A branch is its condition, `OpIf`, `then`, `OpElse`, `otherwise` and `OpEndIf`, and each labeled block, an empty one too, stands where it is written. `Asm::len` is the length the code assembles to. | `a_branch_and_its_blocks_stand_where_they_are_written` |
| `AsPush` is its listing. Run in Kaspa's script engine, it turns data of every length from 1 to 75 bytes into the push `ScriptBuilder::add_data` writes, which pushes the data. Empty data, outside that range, comes out wrong. | `as_push_makes_the_push_of_1_to_75_bytes` |
| `PayToScriptHash` is its listing. Run in Kaspa's script engine, it turns a script into Kaspa's own script public key for it, as `OpTxOutputSpk` pushes it, and another script into another one. | `pay_to_script_hash_makes_the_script_public_key_kaspa_does` |
| `OwnCode` is its listing around the number `-len`, as `ScriptBuilder::add_i64` writes it, where `len` is the length of the whole code, `Asm::len`. That holds on both sides of each width of that number, where the code grows by the byte its own length takes, and in a block and both arms of a branch. | `own_code_reads_back_as_many_bytes_as_the_whole_code_has` |
| `AuthorizedOutput(n)` is its listing around the number `n`, as `ScriptBuilder::add_i64` writes it, for places across every width of that number. | `an_authorized_output_is_found_by_its_place` |
| Every opcode in `opcodes` has kaspa-txscript's value under kaspa-txscript's name, all 256 of them and the aliases `Op0` and `Op1`. | `every_opcode_has_kaspas_value` |
| The script public key of every redeem script of 0 to 300 bytes is the one `pay_to_script_hash_script` gives, of version 0. | `a_script_public_key_is_the_one_kaspa_writes` |
| The signature script is the one `pay_to_script_hash_signature_script` gives, at both ends of each push form and with witnesses of 0, 1 and 33 bytes, and `pay_to_script_hash_signature_script_len` is its length for every redeem script of 2 to 255 bytes. | `a_signature_script_is_the_one_kaspa_writes` |
| A redeem script of 1 or 256 bytes, and an `N` that is not the signature script's length, are refused. | `a_redeem_script_of_one_byte_is_refused`, `a_redeem_script_of_256_bytes_is_refused`, `a_signature_script_of_another_length_is_refused` |
| A `SignatureScript` is the bytes it was given, of every length up to its own, two are equal when their bytes are, and bytes that do not fit are refused. | `a_signature_script_held_in_place_is_its_bytes`, `a_signature_script_longer_than_its_place_is_refused` |
| Code that is not the length asked for, a label left out, and a label used twice are refused. | `code_shorter_than_its_bytes_is_refused`, `a_label_without_its_block_is_refused`, `a_label_stands_once` |

## Not verified

- That a script does what its comments say. The assembler checks the
  form of the code, not what it does on the stack.
- What `OwnCode` and `AuthorizedOutput` do on the stack,
  here: they read a transaction. The script engine runs them in the
  account's script, in the tests of
  [kaa-core-account](../../account/docs/security.md).
