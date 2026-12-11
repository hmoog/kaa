//! `Asm` assembles what Kaspa's `ScriptBuilder` writes, and notes where
//! each labeled block stands.
//!
//! Each push and number below is a block of its own, labeled with its
//! place, and all of them are assembled once at compile time. The block of
//! each then holds exactly what `ScriptBuilder` writes for it.

use kaa_script::{
    Asm::{self, Block, If, Num, Ops, Push},
    Assembled,
};
use kaspa_txscript::{
    opcodes::codes::{Op0, OpData1, OpDup, OpElse, OpEndIf, OpIf, OpNot},
    script_builder::ScriptBuilder,
};

/// Data of every length a push here takes, 0 to 75 bytes, then every
/// single byte.
const PUSHES: usize = 76 + 256;

static FILLER: [u8; 75] = [0x5a; 75];

static SINGLE: [[u8; 1]; 256] = {
    let mut single = [[0]; 256];
    let mut byte = 0;
    while byte < 256 {
        single[byte] = [byte as u8];
        byte += 1;
    }
    single
};

/// The data of push `at`.
const fn pushed(at: usize) -> &'static [u8] {
    if at < 76 { FILLER.split_at(at).0 } else { &SINGLE[at - 76] }
}

static PUSH: [Asm; PUSHES] = {
    let mut push = [Ops(&[]); PUSHES];
    let mut at = 0;
    while at < PUSHES {
        push[at] = Push(pushed(at));
        at += 1;
    }
    push
};

/// Every number from -1,000 to 1,000, those around each power of two
/// where a number takes another byte, and the widest.
const NUMBERS: usize = 2001 + 14 * 6 + 2;

static NUMBER: [i64; NUMBERS] = {
    let mut number = [0; NUMBERS];
    let mut at = 0;
    while at < 2001 {
        number[at] = at as i64 - 1000;
        at += 1;
    }
    // 2^7, 2^8, 2^15, 2^16 and on to 2^56: where the top bit of the last
    // byte is set, and where another byte begins.
    let mut bits = 7;
    while bits <= 56 {
        let edge = 1i64 << bits;
        let near = [edge - 1, edge, edge + 1];
        let mut i = 0;
        while i < 3 {
            number[at] = near[i];
            number[at + 1] = -near[i];
            at += 2;
            i += 1;
        }
        bits += if bits % 8 == 7 { 1 } else { 7 };
    }
    number[at] = i64::MAX;
    number[at + 1] = i64::MIN + 1;
    number
};

static NUM: [Asm; NUMBERS] = {
    let mut num = [Ops(&[]); NUMBERS];
    let mut at = 0;
    while at < NUMBERS {
        num[at] = Num(NUMBER[at]);
        at += 1;
    }
    num
};

/// Each part of `parts` as a block of its own, labeled with its place.
const fn blocks<const L: usize>(parts: &'static [Asm; L]) -> [Asm; L] {
    let mut blocks = [Ops(&[]); L];
    let mut at = 0;
    while at < L {
        blocks[at] = Block { label: at, body: std::slice::from_ref(&parts[at]) };
        at += 1;
    }
    blocks
}

#[test]
fn a_push_is_the_one_kaspa_writes() {
    static CODE: [Asm; PUSHES] = blocks(&PUSH);
    static ASSEMBLED: Assembled<{ Asm::len(&CODE) }, PUSHES> = Asm::assemble(&CODE);
    for (at, block) in ASSEMBLED.blocks.iter().enumerate() {
        let data = pushed(at);
        assert_eq!(ASSEMBLED.bytes[block.clone()], ScriptBuilder::new().add_data(data).unwrap().drain(), "{data:02x?}");
    }
}

#[test]
fn a_number_is_the_one_kaspa_writes() {
    static CODE: [Asm; NUMBERS] = blocks(&NUM);
    static ASSEMBLED: Assembled<{ Asm::len(&CODE) }, NUMBERS> = Asm::assemble(&CODE);
    for (at, block) in ASSEMBLED.blocks.iter().enumerate() {
        let number = NUMBER[at];
        assert_eq!(ASSEMBLED.bytes[block.clone()], ScriptBuilder::new().add_i64(number).unwrap().drain(), "{number}");
    }
}

/// Two labeled blocks, one of them the condition of a branch, and an
/// empty one at the start.
const BRANCH: &[Asm] = &[
    Block { label: 2, body: &[] },
    Block { label: 0, body: &[Ops(&[OpDup])] },
    If { condition: &[Block { label: 1, body: &[Ops(&[OpNot])] }], then: &[Num(32)], otherwise: &[Push(&[])] },
];

#[test]
fn a_branch_and_its_blocks_stand_where_they_are_written() {
    const ASSEMBLED: Assembled<8, 3> = Asm::assemble(BRANCH);
    assert_eq!(Asm::len(BRANCH), 8);
    assert_eq!(ASSEMBLED.bytes, [OpDup, OpNot, OpIf, OpData1, 32, OpElse, Op0, OpEndIf]);
    assert_eq!(ASSEMBLED.blocks, [0..1, 1..2, 0..0]);
}

#[test]
#[should_panic(expected = "every label stands in the code")]
fn a_label_without_its_block_is_refused() {
    Asm::assemble::<8, 4>(BRANCH);
}

#[test]
#[should_panic(expected = "a label stands once")]
fn a_label_stands_once() {
    let twice = [Block { label: 0, body: &[] }, Block { label: 0, body: &[] }];
    Asm::assemble::<0, 1>(&twice);
}

#[test]
#[should_panic(expected = "the code is shorter than its bytes")]
fn code_shorter_than_its_bytes_is_refused() {
    Asm::assemble::<9, 3>(BRANCH);
}
