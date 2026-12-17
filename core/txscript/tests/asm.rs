//! `Asm` assembles what Kaspa's `ScriptBuilder` writes, and notes where each labeled block stands.
//!
//! Each push and number below is a block of its own, labeled with its place, and all of them are
//! assembled once at compile time. The block of each then holds exactly what `ScriptBuilder` writes
//! for it. The built-ins are held to their listings, and Kaspa's script engine runs those it runs
//! without a transaction.

use kaa_core_txscript::{
    Asm::{self, AsPush, AuthorizedOutput, Block, If, Num, Ops, OwnCode, PayToScriptHash, Push},
    Assembled,
};
use kaspa_consensus_core::{hashing::sighash::SigHashReusedValuesUnsync, tx::PopulatedTransaction};
use kaspa_txscript::{
    EngineFlags, TxScriptEngine,
    caches::Cache,
    opcodes::codes::{
        Op0, OpAdd, OpAuthOutputIdx, OpBlake2b, OpCat, OpData1, OpData4, OpData32, OpDup, OpElse,
        OpEndIf, OpEqual, OpIf, OpNop, OpNot, OpSize, OpSwap, OpTrue, OpTxInputIndex,
        OpTxInputScriptSigLen, OpTxInputScriptSigSubstr,
    },
    pay_to_script_hash_script,
    script_builder::ScriptBuilder,
};

/// The data of push `at`.
const fn pushed(at: usize) -> &'static [u8] {
    if at < 76 { FILLER.split_at(at).0 } else { &SINGLE[at - 76] }
}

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
        assert_eq!(
            ASSEMBLED.bytes[block.clone()],
            ScriptBuilder::new().add_data(data).unwrap().drain(),
            "{data:02x?}"
        );
    }
}

#[test]
fn a_number_is_the_one_kaspa_writes() {
    static CODE: [Asm; NUMBERS] = blocks(&NUM);
    static ASSEMBLED: Assembled<{ Asm::len(&CODE) }, NUMBERS> = Asm::assemble(&CODE);
    for (at, block) in ASSEMBLED.blocks.iter().enumerate() {
        let number = NUMBER[at];
        assert_eq!(
            ASSEMBLED.bytes[block.clone()],
            ScriptBuilder::new().add_i64(number).unwrap().drain(),
            "{number}"
        );
    }
}

#[test]
fn a_branch_and_its_blocks_stand_where_they_are_written() {
    const ASSEMBLED: Assembled<8, 3> = Asm::assemble(BRANCH);
    assert_eq!(Asm::len(BRANCH), 8);
    assert_eq!(ASSEMBLED.bytes, [OpDup, OpNot, OpIf, OpData1, 32, OpElse, Op0, OpEndIf]);
    assert_eq!(ASSEMBLED.blocks, [0..1, 1..2, 0..0]);
}

/// Whether `script` runs to true in Kaspa's script engine, alone, with no transaction.
fn runs(script: &[u8]) -> bool {
    let (cache, reused) = (Cache::new(0), SigHashReusedValuesUnsync::new());
    TxScriptEngine::<PopulatedTransaction, _>::from_script(
        script,
        &reused,
        &cache,
        EngineFlags::default(),
    )
    .execute()
    .is_ok()
}

/// The push of `data`, as Kaspa's `ScriptBuilder` writes it.
fn push(data: &[u8]) -> Vec<u8> {
    ScriptBuilder::new().add_data(data).unwrap().drain()
}

#[test]
fn as_push_makes_the_push_of_1_to_75_bytes() {
    const CODE: &[Asm] = &[AsPush];
    const ASSEMBLED: Assembled<{ Asm::len(CODE) }, 0> = Asm::assemble(CODE);
    assert_eq!(ASSEMBLED.bytes, [OpSize, OpSwap, OpCat]);
    for len in 1..=75 {
        let data = &FILLER[..len];
        // The engine turns the data into its push, which is the one `ScriptBuilder` writes, and
        // which pushes the data when it runs.
        let made = [&push(data)[..], &ASSEMBLED.bytes, &push(&push(data)), &[OpEqual]].concat();
        assert!(runs(&made), "{len}");
        assert!(runs(&[&push(data)[..], &push(data), &[OpEqual]].concat()), "{len}");
    }
    // Empty data has no length byte: a limit the script checks itself.
    assert!(!runs(&[&push(&[])[..], &ASSEMBLED.bytes, &push(&push(&[])), &[OpEqual]].concat()));
}

#[test]
fn pay_to_script_hash_makes_the_script_public_key_kaspa_does() {
    const CODE: &[Asm] = &[PayToScriptHash];
    const ASSEMBLED: Assembled<{ Asm::len(CODE) }, 0> = Asm::assemble(CODE);
    assert_eq!(
        ASSEMBLED.bytes,
        [OpBlake2b, OpData4, 0, 0, OpBlake2b, OpData32, OpSwap, OpCat, OpData1, OpEqual, OpCat]
    );
    // Kaspa's script public key of a script, as `OpTxOutputSpk` pushes it: the version in two
    // bytes, big-endian, then the script. The engine makes exactly that from the script.
    for script in [&[OpTrue][..], &FILLER] {
        let spk = pay_to_script_hash_script(script);
        let pushed = [&spk.version().to_be_bytes()[..], spk.script()].concat();
        assert!(runs(&[&push(script)[..], &ASSEMBLED.bytes, &push(&pushed), &[OpEqual]].concat()));
        // Another script makes another one.
        assert!(!runs(
            &[&push(&[OpEqual])[..], &ASSEMBLED.bytes, &push(&pushed), &[OpEqual]].concat()
        ));
    }
}

#[test]
fn own_code_reads_back_as_many_bytes_as_the_whole_code_has() {
    // This input, its signature script's length twice, the code's length taken from one, and the
    // bytes between: the number as Kaspa writes it.
    let listing = |len: usize| {
        let number = ScriptBuilder::new().add_i64(-(len as i64)).unwrap().drain();
        [
            &[OpTxInputIndex, OpDup, OpTxInputScriptSigLen, OpDup][..],
            &number,
            &[OpAdd, OpSwap, OpTxInputScriptSigSubstr],
        ]
        .concat()
    };
    // Code padded to both sides of each width of that number. Where the number takes another byte
    // the code grows by it, so no code is 128 or 32,768 bytes long.
    for (padding, len) in [(0, 9), (118, 127), (119, 129), (32_757, 32_767), (32_758, 32_769)] {
        assert_eq!(Asm::len(&[Ops(&NOPS[..padding]), OwnCode]), len, "{padding}");
        assert_eq!(padding + listing(len).len(), len, "{padding}");
    }
    // Twice, in a block and in both arms of a branch, it is the length of all of the code both
    // times.
    const CODE: &[Asm] = &[
        Ops(&[OpNop; 119]),
        If { condition: &[], then: &[Block { label: 0, body: &[OwnCode] }], otherwise: &[OwnCode] },
    ];
    const ASSEMBLED: Assembled<{ Asm::len(CODE) }, 1> = Asm::assemble(CODE);
    assert_eq!(ASSEMBLED.bytes.len(), 142);
    assert_eq!(
        ASSEMBLED.bytes[..],
        [&NOPS[..119], &[OpIf], &listing(142), &[OpElse], &listing(142), &[OpEndIf]].concat()
    );
    assert_eq!(ASSEMBLED.bytes[ASSEMBLED.block(0)], listing(142));
}

#[test]
fn an_authorized_output_is_found_by_its_place() {
    // This input, the place as Kaspa writes the number, and the lookup.
    let listing = |n: usize| {
        let number = ScriptBuilder::new().add_i64(n as i64).unwrap().drain();
        [&[OpTxInputIndex][..], &number, &[OpAuthOutputIdx]].concat()
    };
    for n in [0, 1, 16, 17, 127, 128, 255, 256, 70_000] {
        assert_eq!(Asm::len(&[AuthorizedOutput(n)]), listing(n).len(), "{n}");
    }
    const CODE: &[Asm] = &[AuthorizedOutput(0), AuthorizedOutput(17)];
    const ASSEMBLED: Assembled<{ Asm::len(CODE) }, 0> = Asm::assemble(CODE);
    assert_eq!(ASSEMBLED.bytes[..], [listing(0), listing(17)].concat());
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

/// Data of every length a push here takes, 0 to 75 bytes, then every single byte.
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

static PUSH: [Asm; PUSHES] = {
    let mut push = [Ops(&[]); PUSHES];
    let mut at = 0;
    while at < PUSHES {
        push[at] = Push(pushed(at));
        at += 1;
    }
    push
};

/// Every number from -1,000 to 1,000, those around each power of two where a number takes another
/// byte, and the widest.
const NUMBERS: usize = 2001 + 14 * 6 + 2;

static NUMBER: [i64; NUMBERS] = {
    let mut number = [0; NUMBERS];
    let mut at = 0;
    while at < 2001 {
        number[at] = at as i64 - 1000;
        at += 1;
    }
    // 2^7, 2^8, 2^15, 2^16 and on to 2^56: where the top bit of the last byte is set, and where
    // another byte begins.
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

/// Two labeled blocks, one of them the condition of a branch, and an empty one at the start.
const BRANCH: &[Asm] = &[
    Block { label: 2, body: &[] },
    Block { label: 0, body: &[Ops(&[OpDup])] },
    If {
        condition: &[Block { label: 1, body: &[Ops(&[OpNot])] }],
        then: &[Num(32)],
        otherwise: &[Push(&[])],
    },
];

/// Opcodes that do nothing, which pad code to a length.
static NOPS: [u8; 32_758] = [OpNop; 32_758];
