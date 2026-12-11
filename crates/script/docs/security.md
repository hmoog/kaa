# kaa-script: security

What the assembler guarantees, and the tests that show it. What the
assembled code does on chain is the guarantee of the crate that writes
it, as [kaa-account](../../account/docs/security.md) shows for the
account and the address.

## What it guarantees

> `Asm::assemble` writes each opcode as it is, and each push and number
> in the form Kaspa's `ScriptBuilder` writes it. It notes where each
> labeled block stands, and refuses code whose length is not the one
> asked for, a label left out, and a label used twice. In a `const`,
> a refusal stops the build.

## Evidence

| Property | Test |
| --- | --- |
| Every push of 0 to 75 bytes, and of every single byte, is the one `ScriptBuilder::add_data` writes. | `a_push_is_the_one_kaspa_writes` |
| Every number from -1,000 to 1,000, those around each power of two where a number takes another byte, and the widest, is the push `ScriptBuilder::add_i64` writes. | `a_number_is_the_one_kaspa_writes` |
| A branch is its condition, `OpIf`, `then`, `OpElse`, `otherwise` and `OpEndIf`, and each labeled block, an empty one too, stands where it is written. `Asm::len` is the length the code assembles to. | `a_branch_and_its_blocks_stand_where_they_are_written` |
| Code that is not the length asked for, a label left out, and a label used twice are refused. | `code_shorter_than_its_bytes_is_refused`, `a_label_without_its_block_is_refused`, `a_label_stands_once` |

## Not verified

- That a script does what its comments say. The assembler checks the
  form of the code, not what it does on the stack.
