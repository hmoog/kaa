# kaa-core-txscript

Kaspa's transaction scripts, written without `std`. It holds Kaspa's
opcodes (`opcodes`), an assembler for script code (`Asm`), and pay to
script hash (`RedeemScript`), and the script engine is
kaspa-txscript's. It runs without `std` and allocates nothing, so it
builds for a zkVM too. kaspa-txscript, which needs `std`, has the same
opcodes and P2SH, and the tests compare these with kaspa-txscript's.

A script written by hand is a run of bytes, and its reader has to tell
opcodes from pushed data and find where each check begins. `Asm` writes
the code as opcodes, pushes, numbers, labeled blocks, branches and four
Kaspa idioms built in, and assembles it into bytes at compile time.
[kaa-core-account](../account/README.md) writes the account's script in it,
and pays to it with `RedeemScript`.

## How it works

`Asm` has nine forms:

| Form | What it writes |
| --- | --- |
| `Ops(&[..])` | The opcodes, written out unchanged. |
| `Push(&[..])` | The shortest push of the bytes, the one Kaspa's `ScriptBuilder::add_data` writes: `Op0` for nothing, `Op1` to `Op16` and `Op1Negate` for the single bytes they push, and otherwise the length as the opcode, then the bytes. At most 75 bytes. |
| `Num(n)` | The push of a number as the script engine reads numbers, the one `ScriptBuilder::add_i64` writes. |
| `Block { label, body }` | The code of `body`, noted under `label`. |
| `If { condition, then, otherwise }` | The code of `condition`, `OpIf`, `then`, `OpElse`, `otherwise`, `OpEndIf`. |
| `AsPush` | `[data] -> [push]`: the push of the data as script bytes, its length then the data, for 1 to 75 bytes, which the script checks itself. A script builds a script with a value in it with it. |
| `PayToScriptHash` | `[script] -> [script public key]`: the script public key of an output that pays to the script's hash, as `OpTxOutputSpk` pushes it, the one Kaspa's `pay_to_script_hash_script` gives. A script checks with it that an output holds a script it built. |
| `OwnCode` | `[] -> [code]`: the assembled code itself: the last bytes of this input's signature script, as many as the whole code has. In P2SH the signature script ends with the running script, so a script that ends with the code reads its own code with it. The code holds its own length, which the assembler counts. |
| `AuthorizedOutput(n)` | `[] -> [i]`: the index of the `n`-th output this input authorizes, counting from 0. A script finds its successor with it, as SilverScript does with `OpAuthOutputIdx(this.activeInputIndex, 0)`. |

`Asm::assemble::<N, L>(code)` is a `const fn`. It gives `Assembled`:
`bytes`, the code written out into exactly `N` bytes, and `blocks`,
where the block of each of the `L` labels stands. Every label below `L`
stands exactly once. `Asm::len(code)` is how many bytes the code
assembles to, for `N`.
In a `const`, the code is assembled when the crate is built, and a
mistake stops the build: code shorter or longer than `N` bytes, a label
missing, or a label used twice.

The labels are what makes a script's checks findable. kaa-core-account labels
each rule's block with the rule's place among its rules: the bytes of a
rule are where its block stands, and a test puts other code in that
block to show what the rule stops.

`RedeemScript` writes, outside a script, the bytes that
`PayToScriptHash` builds and `OwnCode` reads inside one. It is a script
that outputs pay to by its hash: it asks for
the script's bytes (`redeem_script`) and gives the rest, under the names
Kaspa uses. It is implemented for a slice of bytes, and
kaa-core-account implements it for its two scripts.

| Item | What it is |
| --- | --- |
| `RedeemScript::script_hash()` | The script's hash, 32 bytes: what a P2SH script public key holds of it. |
| `RedeemScript::pay_to_script_hash_script()` | The script public key, of version 0, that pays to the script's hash: `OpBlake2b`, the push of the hash, `OpEqual`, 35 bytes. The one Kaspa's `pay_to_script_hash_script` gives. |
| `RedeemScript::pay_to_script_hash_signature_script::<N>(witness)` | The signature script that spends that output: the witness, then the push of the script. The one Kaspa's `pay_to_script_hash_signature_script` gives. `N` is its length, checked. |
| `pay_to_script_hash_signature_script_len(witness, redeem_script)` | That length, from the lengths of the two, as a `const fn` for `N`. |
| `SignatureScript<N>` | A signature script of at most `N` bytes, held in place, for a script whose length is known only when it is written: `new(script)` takes its bytes, and it derefs to them. kaa-core-account gives an account's signature script as one, because the one that closes the account is shorter than the others. |

## Using it

```rust
use kaa_core_txscript::{
    Asm::{self, Block, If, Num, Ops, Push},
    Assembled, RedeemScript,
    opcodes::*,
    pay_to_script_hash_signature_script_len,
};

const CODE: &[Asm] = &[
    Block { label: 0, body: &[Ops(&[OpDup])] },
    If {
        condition: &[Block { label: 1, body: &[Ops(&[OpNot])] }],
        then: &[Num(32)],
        otherwise: &[Push(&[])],
    },
];
const ASSEMBLED: Assembled<{ Asm::len(CODE) }, 2> = Asm::assemble(CODE);
// ASSEMBLED.bytes is OpDup OpNot OpIf OpData1 32 OpElse Op0 OpEndIf, and
// ASSEMBLED.blocks is [0..1, 1..2].

let script_public_key = ASSEMBLED.bytes.pay_to_script_hash_script();
// The signature script that spends it: an empty witness, then the push of the code.
const SIGNATURE_SCRIPT_LEN: usize =
    pay_to_script_hash_signature_script_len(0, Asm::len(CODE));
let signature_script: [u8; SIGNATURE_SCRIPT_LEN] =
    ASSEMBLED.bytes.pay_to_script_hash_signature_script(&[]);
```

## Limits

- **An assembler, with four built-ins.** It does not track the stack:
  what each part leaves on it is for the code's comments and tests to
  say. The built-ins are Kaspa idioms, each with its effect on the stack
  in its documentation, and are written out like any other code.
- **Pushes of at most 75 bytes.** Longer data needs `OpPushData1` and
  its length, written as `Ops`.
- **Labels are numbers.** A script names them, as kaa-core-account does with
  `rule as usize`, and gives their count as `L`.
- **P2SH of redeem scripts of 2 to 255 bytes.** Shorter ones are pushed
  as numbers, and longer ones need `OpPushData2`; `RedeemScript` refuses
  both.
- **Stable Rust only.** A `const fn` cannot call a trait method, so the
  code is a tree of `Asm` values, and a script turns its own items into
  blocks with a `const fn` of its own.

## Layout

| Path | What it holds |
| --- | --- |
| [`src/asm.rs`](src/asm.rs) | `Asm`, `Asm::assemble` and `Asm::len`. |
| [`src/opcodes.rs`](src/opcodes.rs) | Kaspa's opcodes by kaspa-txscript's names and values, which `kaspa-txscript` itself holds only with `std`. |
| [`src/assembled.rs`](src/assembled.rs) | `Assembled`: the bytes and where each block stands. |
| [`src/redeem_script.rs`](src/redeem_script.rs) | `RedeemScript`: the P2SH script public key and signature script, and the signature script's length. |
| [`src/signature_script.rs`](src/signature_script.rs) | `SignatureScript`: a signature script held in place. |
| [`tests/opcodes.rs`](tests/opcodes.rs) | Every opcode against kaspa-txscript's. |
| [`tests/redeem_script.rs`](tests/redeem_script.rs) | The script public key and the signature script against kaspa-txscript's, across the lengths a redeem script takes, and the lengths `RedeemScript` refuses. |
| [`tests/signature_script.rs`](tests/signature_script.rs) | A signature script held in place, of every length up to its own, and the one that does not fit. |
| [`tests/asm.rs`](tests/asm.rs) | Every push and number against Kaspa's `ScriptBuilder`, a branch with its blocks, the built-ins, run in Kaspa's script engine where they run without a transaction, and the code `assemble` refuses. |
| [`docs/security.md`](docs/security.md) | What the crate guarantees, and the evidence. |
