//! The parts the account's code is written in: opcodes, pushes, numbers,
//! the account's rules and its branch. A `const fn` writes them out into
//! bytes at compile time.

use kaspa_txscript::opcodes::codes::{Op0, Op1, Op1Negate, OpElse, OpEndIf, OpIf};

use crate::AccountRule;

/// The number of rules of the account: the variants of [`AccountRule`].
pub(crate) const RULES: usize = 7;

/// Where the code of each rule stands, `(start, end)`, by the rule's place
/// in [`AccountRule`]. `(0, 0)` for a rule the parts do not hold.
pub(crate) type Blocks = [(usize, usize); RULES];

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
    /// The code of a rule of the account.
    Rule(AccountRule),
    /// The code of `condition`, `OpIf`, the parts of `then`, `OpElse`, the
    /// parts of `otherwise`, and `OpEndIf`. `OpIf` takes `then` when the
    /// item the condition leaves on top reads as true.
    If { condition: AccountRule, then: &'static [Part], otherwise: &'static [Part] },
}

impl Part {
    /// `parts` written out, exactly `N` bytes, and where each rule's code
    /// stands in them.
    pub(crate) const fn write_out<const N: usize>(parts: &[Part]) -> ([u8; N], Blocks) {
        let mut code = [0; N];
        let mut blocks = [(0, 0); RULES];
        let end = Part::write(parts, &mut code, &mut blocks, 0);
        assert!(end == N, "the parts are shorter than their bytes");
        (code, blocks)
    }

    /// Writes `parts` into `code` from `end` on, notes in `blocks` where
    /// each rule's code stands, and gives where the parts end.
    const fn write(parts: &[Part], code: &mut [u8], blocks: &mut Blocks, mut end: usize) -> usize {
        let mut part = 0;
        while part < parts.len() {
            end = match parts[part] {
                Part::Ops(ops) => Part::write_bytes(ops, code, end),
                Part::Push(data) => Part::write_push(data, code, end),
                Part::Num(number) => Part::write_num(number, code, end),
                Part::Rule(rule) => Part::write_rule(rule, code, blocks, end),
                Part::If { condition, then, otherwise } => {
                    let end = Part::write_rule(condition, code, blocks, end);
                    let end = Part::write_bytes(&[OpIf], code, end);
                    let end = Part::write(then, code, blocks, end);
                    let end = Part::write_bytes(&[OpElse], code, end);
                    let end = Part::write(otherwise, code, blocks, end);
                    Part::write_bytes(&[OpEndIf], code, end)
                }
            };
            part += 1;
        }
        end
    }

    /// Writes the parts of `rule` at `end`, and notes where they stand.
    const fn write_rule(rule: AccountRule, code: &mut [u8], blocks: &mut Blocks, end: usize) -> usize {
        assert!(blocks[rule as usize].1 == 0, "a rule stands once in the account's code");
        let after = Part::write(rule.parts(), code, blocks, end);
        blocks[rule as usize] = (end, after);
        after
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
    use kaspa_txscript::script_builder::ScriptBuilder;

    use super::{Part, RULES};

    /// What `write` makes of `parts`.
    fn written(parts: &[Part]) -> Vec<u8> {
        let mut code = [0; 96];
        let end = Part::write(parts, &mut code, &mut [(0, 0); RULES], 0);
        code[..end].to_vec()
    }

    #[test]
    fn a_push_is_the_one_kaspa_writes() {
        let mut lengths: Vec<Vec<u8>> = (0..=75).map(|len| vec![0x5a; len]).collect();
        lengths.extend((0..=u8::MAX).map(|byte| vec![byte]));
        for data in lengths {
            let data: &'static [u8] = Vec::leak(data);
            assert_eq!(written(&[Part::Push(data)]), ScriptBuilder::new().add_data(data).unwrap().drain(), "{data:02x?}");
        }
    }

    #[test]
    fn a_number_is_the_one_kaspa_writes() {
        let wide = [i64::MAX, i64::MIN + 1, 1 << 40, -(1 << 40), 0x7fff_ffff, -0x8000_0000];
        for number in (-70_000..=70_000).chain(wide) {
            assert_eq!(written(&[Part::Num(number)]), ScriptBuilder::new().add_i64(number).unwrap().drain(), "{number}");
        }
    }
}
