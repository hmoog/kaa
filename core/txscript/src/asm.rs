//! An assembler for script code.

use crate::{
    Assembled,
    opcodes::{
        Op0, Op1, Op1Negate, OpAdd, OpAuthOutputIdx, OpBlake2b, OpCat, OpData32, OpDup, OpElse,
        OpEndIf, OpEqual, OpIf, OpSize, OpSwap, OpTxInputIndex, OpTxInputScriptSigLen,
        OpTxInputScriptSigSubstr,
    },
};

/// One piece of unassembled script code: opcodes, a push, a number, a labeled block, a branch, or
/// one of four Kaspa idioms. [`Asm::assemble`] writes a run of them out into bytes at compile time
/// and notes where each labeled block stands.
///
/// ```
/// use kaa_core_txscript::{
///     Asm::{self, Block, If, Num, Ops, Push},
///     Assembled,
///     opcodes::{Op0, OpData1, OpDup, OpElse, OpEndIf, OpIf, OpNot},
/// };
///
/// const CODE: &[Asm] = &[
///     Block { label: 0, body: &[Ops(&[OpDup])] },
///     If {
///         condition: &[Block { label: 1, body: &[Ops(&[OpNot])] }],
///         then: &[Num(32)],
///         otherwise: &[Push(&[])],
///     },
/// ];
/// const ASSEMBLED: Assembled<{ Asm::len(CODE) }, 2> = Asm::assemble(CODE);
///
/// assert_eq!(ASSEMBLED.bytes, [OpDup, OpNot, OpIf, OpData1, 32, OpElse, Op0, OpEndIf]);
/// assert_eq!(ASSEMBLED.blocks, [0..1, 1..2]);
/// ```
#[derive(Clone, Copy, Debug)]
pub enum Asm {
    /// Opcodes, written out unchanged.
    Ops(&'static [u8]),
    /// A push of the bytes, in the shortest form, the one Kaspa's `ScriptBuilder::add_data` writes.
    /// At most 75 bytes.
    Push(&'static [u8]),
    /// A push of a number, as the script engine reads numbers: the magnitude little-endian in the
    /// fewest bytes, its sign in the top bit of the last, as `ScriptBuilder::add_i64` writes it.
    Num(i64),
    /// The code of `body` under a label, whose place [`Asm::assemble`] notes.
    Block {
        /// The label, by which [`Asm::assemble`] notes the block's place.
        label: usize,
        /// The code under the label.
        body: &'static [Asm],
    },
    /// The code of `condition`, `OpIf`, the code of `then`, `OpElse`, the code of `otherwise`, and
    /// `OpEndIf`. `OpIf` takes `then` when the item the condition leaves on top reads as true.
    If {
        /// The code that leaves the item `OpIf` reads.
        condition: &'static [Asm],
        /// The code taken when that item reads as true.
        then: &'static [Asm],
        /// The code taken otherwise.
        otherwise: &'static [Asm],
    },
    /// `[data] -> [push]`: the push of the data, as script bytes: its length, then the data. Only
    /// for data of 1 to 75 bytes, which the script checks itself.
    AsPush,
    /// `[script] -> [script public key]`: the script public key of an output that pays to the
    /// script's hash, as `OpTxOutputSpk` pushes an output's: the version, 0, in two bytes, then
    /// `OpBlake2b`, a 32-byte push of the script's hash, and `OpEqual`. What Kaspa's
    /// `pay_to_script_hash_script` gives for the script.
    PayToScriptHash,
    /// `[] -> [code]`: the assembled code itself, all of it, read as the last bytes of this input's
    /// signature script. It is the code only where the code ends a P2SH redeem script, which ends
    /// the signature script.
    OwnCode,
    /// `[] -> [i]`: the index of the `n`-th output this input authorizes, counting from 0.
    AuthorizedOutput(usize),
}

impl Asm {
    /// `code` written out, exactly `N` bytes, and where the block of each of the `L` labels stands
    /// in them. Every label below `L` stands exactly once. In a `const`, a mistake stops the build.
    pub const fn assemble<const N: usize, const L: usize>(code: &[Asm]) -> Assembled<N, L> {
        let mut bytes = [0; N];
        let mut placed = [None; L];
        let end = Asm::write(code, &mut bytes, &mut placed, 0);
        assert!(end == N, "the code is shorter than its bytes");
        let mut blocks = [const { 0..0 }; L];
        let mut label = 0;
        while label < L {
            let Some((start, end)) = placed[label] else {
                panic!("every label stands in the code")
            };
            blocks[label] = start..end;
            label += 1;
        }
        Assembled { bytes, blocks }
    }

    /// How many bytes `code` assembles to, as the whole code.
    pub const fn len(code: &[Asm]) -> usize {
        // `OwnCode` pushes the length of the whole code, in a push that grows with it. Counted up
        // from nothing, the length is the first one the code has while it pushes that length.
        let mut whole = 0;
        loop {
            let len = Asm::len_in(code, whole);
            if len == whole {
                return len;
            }
            whole = len;
        }
    }

    /// Writes `code` into `bytes` from `end` on, notes in `placed` where each labeled block stands,
    /// and gives where the code ends.
    const fn write(
        code: &[Asm],
        bytes: &mut [u8],
        placed: &mut [Option<(usize, usize)>],
        mut end: usize,
    ) -> usize {
        let mut at = 0;
        while at < code.len() {
            end = match code[at] {
                Asm::Ops(ops) => Asm::write_bytes(ops, bytes, end),
                Asm::Push(data) => Asm::write_push(data, bytes, end),
                Asm::Num(number) => Asm::write_num(number, bytes, end),
                Asm::Block { label, body } => {
                    assert!(label < placed.len(), "a label is below the number of labels");
                    assert!(placed[label].is_none(), "a label stands once");
                    let after = Asm::write(body, bytes, placed, end);
                    placed[label] = Some((end, after));
                    after
                }
                Asm::If { condition, then, otherwise } => {
                    let end = Asm::write(condition, bytes, placed, end);
                    let end = Asm::write_bytes(&[OpIf], bytes, end);
                    let end = Asm::write(then, bytes, placed, end);
                    let end = Asm::write_bytes(&[OpElse], bytes, end);
                    let end = Asm::write(otherwise, bytes, placed, end);
                    Asm::write_bytes(&[OpEndIf], bytes, end)
                }
                Asm::AsPush => Asm::write(Asm::AS_PUSH, bytes, placed, end),
                Asm::PayToScriptHash => Asm::write(Asm::PAY_TO_SCRIPT_HASH, bytes, placed, end),
                Asm::OwnCode => {
                    Asm::write(&Asm::signature_script_tail(bytes.len()), bytes, placed, end)
                }
                Asm::AuthorizedOutput(n) => {
                    Asm::write(&Asm::authorized_output(n), bytes, placed, end)
                }
            };
            at += 1;
        }
        end
    }

    /// How many bytes `code` assembles to as part of code of `whole` bytes.
    const fn len_in(code: &[Asm], whole: usize) -> usize {
        let (mut len, mut at) = (0, 0);
        while at < code.len() {
            len += match code[at] {
                Asm::Ops(ops) => ops.len(),
                Asm::Push(data) => Asm::push_len(data),
                Asm::Num(number) => {
                    let (digits, len) = Asm::digits(number);
                    Asm::push_len(digits.split_at(len).0)
                }
                Asm::Block { body, .. } => Asm::len_in(body, whole),
                // `OpIf`, `OpElse` and `OpEndIf`.
                Asm::If { condition, then, otherwise } => {
                    Asm::len_in(condition, whole)
                        + Asm::len_in(then, whole)
                        + Asm::len_in(otherwise, whole)
                        + 3
                }
                Asm::AsPush => Asm::len_in(Asm::AS_PUSH, whole),
                Asm::PayToScriptHash => Asm::len_in(Asm::PAY_TO_SCRIPT_HASH, whole),
                Asm::OwnCode => Asm::len_in(&Asm::signature_script_tail(whole), whole),
                Asm::AuthorizedOutput(n) => Asm::len_in(&Asm::authorized_output(n), whole),
            };
            at += 1;
        }
        len
    }

    /// What [`Asm::OwnCode`] writes in code of `len` bytes: the last `len` bytes of this input's
    /// signature script. `[] -> [i, i] -> [i, end, end] -> [i, end, end - len] -> [i, end - len,
    /// end] -> [bytes]`, where `i` is this input and `end` its signature script's length, and
    /// `OpTxInputScriptSigSubstr` takes the bytes from `end - len` to `end`.
    const fn signature_script_tail(len: usize) -> [Asm; 3] {
        [
            Asm::Ops(&[OpTxInputIndex, OpDup, OpTxInputScriptSigLen, OpDup]),
            Asm::Num(-(len as i64)),
            Asm::Ops(&[OpAdd, OpSwap, OpTxInputScriptSigSubstr]),
        ]
    }

    /// What [`Asm::AuthorizedOutput`] writes. `[] -> [input] -> [input, n] -> [i]`, where
    /// `OpAuthOutputIdx` takes the input's index and `n`.
    const fn authorized_output(n: usize) -> [Asm; 3] {
        [Asm::Ops(&[OpTxInputIndex]), Asm::Num(n as i64), Asm::Ops(&[OpAuthOutputIdx])]
    }

    /// The length of the shortest push of `data`, as [`Asm::write_push`] writes it.
    const fn push_len(data: &[u8]) -> usize {
        match data {
            [] | [1..=16] | [0x81] => 1,
            _ => 1 + data.len(),
        }
    }

    /// Writes the shortest push of `data` at `end`, and gives where it ends: `Op0` for nothing,
    /// `Op1` to `Op16` and `Op1Negate` for the single bytes they push, and otherwise the length as
    /// the opcode, then the bytes.
    const fn write_push(data: &[u8], bytes: &mut [u8], end: usize) -> usize {
        match data {
            [] => Asm::write_bytes(&[Op0], bytes, end),
            &[small @ 1..=16] => Asm::write_bytes(&[Op1 + small - 1], bytes, end),
            [0x81] => Asm::write_bytes(&[Op1Negate], bytes, end),
            _ => {
                assert!(
                    data.len() <= 75,
                    "a push here is at most 75 bytes, which its length opcode pushes"
                );
                let end = Asm::write_bytes(&[data.len() as u8], bytes, end);
                Asm::write_bytes(data, bytes, end)
            }
        }
    }

    /// Writes the push of `number` at `end`, and gives where it ends.
    const fn write_num(number: i64, bytes: &mut [u8], end: usize) -> usize {
        let (digits, len) = Asm::digits(number);
        Asm::write_push(digits.split_at(len).0, bytes, end)
    }

    /// The bytes of `number` as the script engine reads numbers, and how many there are.
    const fn digits(number: i64) -> ([u8; 9], usize) {
        let mut digits = [0; 9];
        let (mut len, mut magnitude) = (0, number.unsigned_abs());
        while magnitude > 0 {
            digits[len] = magnitude as u8;
            magnitude >>= 8;
            len += 1;
        }
        // A last byte with its top bit set takes one more for the sign.
        if len > 0 && digits[len - 1] & 0x80 != 0 {
            len += 1;
        }
        if number < 0 {
            digits[len - 1] |= 0x80;
        }
        (digits, len)
    }

    /// Writes `data` at `end`, and gives where it ends.
    const fn write_bytes(data: &[u8], bytes: &mut [u8], mut end: usize) -> usize {
        let mut at = 0;
        while at < data.len() {
            assert!(end < bytes.len(), "the code is longer than its bytes");
            bytes[end] = data[at];
            end += 1;
            at += 1;
        }
        end
    }

    /// What [`Asm::AsPush`] writes. `[data] -> [data, length] -> [length, data] -> [length ||
    /// data]`: `OpSize` pushes the length as a number, whose one byte, for 1 to 75 bytes, is the
    /// opcode that pushes that many.
    const AS_PUSH: &[Asm] = &[Asm::Ops(&[OpSize, OpSwap, OpCat])];

    /// What [`Asm::PayToScriptHash`] writes. `[script] -> [hash] -> [hash, head] -> [head || hash]
    /// -> [head || hash, OpEqual] -> [script public key]`, where the head is the version and the
    /// first two opcodes.
    const PAY_TO_SCRIPT_HASH: &[Asm] = &[
        Asm::Ops(&[OpBlake2b]),
        Asm::Push(&[0, 0, OpBlake2b, OpData32]),
        Asm::Ops(&[OpSwap, OpCat]),
        Asm::Push(&[OpEqual]),
        Asm::Ops(&[OpCat]),
    ];
}
