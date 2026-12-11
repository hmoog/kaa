//! Script code written as parts: opcodes, pushes, numbers, labeled blocks
//! and branches. A `const fn` writes them out into bytes at compile time
//! and notes where each labeled block stands, so that whoever writes the
//! code can find each of its runs again. Nothing here knows what the code
//! is for.

use kaspa_txscript::opcodes::codes::{Op0, Op1, Op1Negate, OpElse, OpEndIf, OpIf};

/// A part of a script, written as what it does.
#[derive(Clone, Copy)]
pub(crate) enum Part {
    /// Opcodes, as they are.
    Ops(&'static [u8]),
    /// A push of the bytes, in the shortest form, the one Kaspa's
    /// `ScriptBuilder::add_data` writes.
    Push(&'static [u8]),
    /// A push of a number, as the script engine reads numbers: the
    /// magnitude little-endian in the fewest bytes, its sign in the top bit
    /// of the last, as `ScriptBuilder::add_i64` writes it.
    Num(i64),
    /// The parts under a label, whose place [`Part::write_out`] notes.
    Block { label: usize, parts: &'static [Part] },
    /// The parts of `condition`, `OpIf`, the parts of `then`, `OpElse`,
    /// the parts of `otherwise`, and `OpEndIf`. `OpIf` takes `then` when
    /// the item the condition leaves on top reads as true.
    If { condition: &'static [Part], then: &'static [Part], otherwise: &'static [Part] },
}

impl Part {
    /// `parts` written out, exactly `N` bytes, and where the block of each
    /// of the `L` labels stands in them, `(start, end)`. Every label below
    /// `L` stands exactly once.
    pub(crate) const fn write_out<const N: usize, const L: usize>(parts: &[Part]) -> ([u8; N], [(usize, usize); L]) {
        let mut code = [0; N];
        let mut placed = [None; L];
        let end = Part::write(parts, &mut code, &mut placed, 0);
        assert!(end == N, "the parts are shorter than their bytes");
        let mut blocks = [(0, 0); L];
        let mut label = 0;
        while label < L {
            let Some(block) = placed[label] else { panic!("every label stands in the parts") };
            blocks[label] = block;
            label += 1;
        }
        (code, blocks)
    }

    /// Writes `parts` into `code` from `end` on, notes in `placed` where
    /// each labeled block stands, and gives where the parts end.
    const fn write(parts: &[Part], code: &mut [u8], placed: &mut [Option<(usize, usize)>], mut end: usize) -> usize {
        let mut part = 0;
        while part < parts.len() {
            end = match parts[part] {
                Part::Ops(ops) => Part::write_bytes(ops, code, end),
                Part::Push(data) => Part::write_push(data, code, end),
                Part::Num(number) => Part::write_num(number, code, end),
                Part::Block { label, parts } => {
                    assert!(label < placed.len(), "a label is below the number of labels");
                    assert!(placed[label].is_none(), "a label stands once");
                    let after = Part::write(parts, code, placed, end);
                    placed[label] = Some((end, after));
                    after
                }
                Part::If { condition, then, otherwise } => {
                    let end = Part::write(condition, code, placed, end);
                    let end = Part::write_bytes(&[OpIf], code, end);
                    let end = Part::write(then, code, placed, end);
                    let end = Part::write_bytes(&[OpElse], code, end);
                    let end = Part::write(otherwise, code, placed, end);
                    Part::write_bytes(&[OpEndIf], code, end)
                }
            };
            part += 1;
        }
        end
    }

    /// Writes the shortest push of `data` at `end`: `Op0` for nothing,
    /// `Op1` to `Op16` and `Op1Negate` for the single bytes they push, and
    /// otherwise the length as the opcode, then the bytes.
    const fn write_push(data: &[u8], code: &mut [u8], end: usize) -> usize {
        match data {
            [] => Part::write_bytes(&[Op0], code, end),
            &[small @ 1..=16] => Part::write_bytes(&[Op1 + small - 1], code, end),
            [0x81] => Part::write_bytes(&[Op1Negate], code, end),
            _ => {
                assert!(data.len() <= 75, "a push here is at most 75 bytes, which its length opcode pushes");
                let end = Part::write_bytes(&[data.len() as u8], code, end);
                Part::write_bytes(data, code, end)
            }
        }
    }

    /// Writes the push of `number` at `end`.
    const fn write_num(number: i64, code: &mut [u8], end: usize) -> usize {
        let mut bytes = [0; 9];
        let (mut len, mut magnitude) = (0, number.unsigned_abs());
        while magnitude > 0 {
            bytes[len] = magnitude as u8;
            magnitude >>= 8;
            len += 1;
        }
        // A last byte with its top bit set takes one more for the sign.
        if len > 0 && bytes[len - 1] & 0x80 != 0 {
            len += 1;
        }
        if number < 0 {
            bytes[len - 1] |= 0x80;
        }
        Part::write_push(bytes.split_at(len).0, code, end)
    }

    /// Writes `bytes` at `end`, and gives where they end.
    const fn write_bytes(bytes: &[u8], code: &mut [u8], mut end: usize) -> usize {
        let mut at = 0;
        while at < bytes.len() {
            assert!(end < code.len(), "the parts are longer than their bytes");
            code[end] = bytes[at];
            end += 1;
            at += 1;
        }
        end
    }
}

#[cfg(test)]
mod tests {
    use kaspa_txscript::{
        opcodes::codes::{Op0, OpData1, OpDup, OpElse, OpEndIf, OpIf, OpNot},
        script_builder::ScriptBuilder,
    };

    use super::Part::{self, Block, If, Num, Ops, Push};

    /// What `write` makes of `parts`, which hold no labeled block.
    fn written(parts: &[Part]) -> Vec<u8> {
        let mut code = [0; 96];
        let end = Part::write(parts, &mut code, &mut [], 0);
        code[..end].to_vec()
    }

    #[test]
    fn a_push_is_the_one_kaspa_writes() {
        let mut lengths: Vec<Vec<u8>> = (0..=75).map(|len| vec![0x5a; len]).collect();
        lengths.extend((0..=u8::MAX).map(|byte| vec![byte]));
        for data in lengths {
            let data: &'static [u8] = Vec::leak(data);
            assert_eq!(written(&[Push(data)]), ScriptBuilder::new().add_data(data).unwrap().drain(), "{data:02x?}");
        }
    }

    #[test]
    fn a_number_is_the_one_kaspa_writes() {
        let wide = [i64::MAX, i64::MIN + 1, 1 << 40, -(1 << 40), 0x7fff_ffff, -0x8000_0000];
        for number in (-70_000..=70_000).chain(wide) {
            assert_eq!(written(&[Num(number)]), ScriptBuilder::new().add_i64(number).unwrap().drain(), "{number}");
        }
    }

    /// Two labeled blocks, one of them the condition of a branch, and an
    /// empty one at the start.
    const BRANCH: &[Part] = &[
        Block { label: 2, parts: &[] },
        Block { label: 0, parts: &[Ops(&[OpDup])] },
        If { condition: &[Block { label: 1, parts: &[Ops(&[OpNot])] }], then: &[Num(32)], otherwise: &[Push(&[])] },
    ];

    #[test]
    fn a_branch_and_its_blocks_stand_where_they_are_written() {
        const WRITTEN: ([u8; 8], [(usize, usize); 3]) = Part::write_out(BRANCH);
        assert_eq!(WRITTEN.0, [OpDup, OpNot, OpIf, OpData1, 32, OpElse, Op0, OpEndIf]);
        assert_eq!(WRITTEN.1, [(0, 1), (1, 2), (0, 0)]);
    }

    #[test]
    #[should_panic(expected = "every label stands in the parts")]
    fn a_label_without_its_block_is_refused() {
        Part::write_out::<8, 4>(BRANCH);
    }

    #[test]
    #[should_panic(expected = "a label stands once")]
    fn a_label_stands_once() {
        let twice = [Block { label: 0, parts: &[] }, Block { label: 0, parts: &[] }];
        Part::write_out::<0, 1>(&twice);
    }
}
