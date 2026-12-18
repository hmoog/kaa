//! What the script engine and the Argent compiler guarantee about the outputs an input authorizes,
//! shown against the scripts as they are.
//!
//! A covenant output carries a binding: the covenant ID it belongs to and the index of the input
//! that authorizes it. `OpAuthOutputIdx(i, k)` gives the index of the k-th output that input `i`
//! authorized and `OpAuthOutputCount(i)` how many there are. The tests here establish what a script
//! may rely on when it finds an output that way:
//!
//! - The engine counts an output as authorized by input `i` only if the output is bound to `i`
//!   under the covenant ID that input `i` carries. It finds such outputs wherever they stand, in
//!   the order of the outputs. It never returns an output without a binding, an output bound to
//!   another input, or the first output of a new lineage, and it counts nothing for an input
//!   outside every covenant
//!   (`the_engine_finds_for_an_input_only_the_outputs_bound_to_it_under_its_own_covenant_id`).
//! - An output under a covenant ID that its authorizing input does not carry is the first output of
//!   a new lineage. Its ID must be the one the engine derives from that input's outpoint and the
//!   outputs of the group, or the whole transaction is invalid, in every input. So no output can
//!   carry the ID of a lineage unless an input of that lineage authorizes it
//!   (`an_output_under_an_id_its_input_does_not_carry_is_a_new_lineage_or_the_transaction_is_invalid`).
//! - For every entry that emits a successor, the compiler writes that the input authorizes exactly
//!   one output, and takes that output as the successor: the value rule and the successor's script
//!   and state are checked on it. An entry that emits nothing requires that the input authorizes no
//!   output. This holds in every checked-in script of the workspace
//!   (`the_compiler_requires_one_authorized_output_and_makes_it_the_successor`).
//! - So a second output bound to the account's input under the account's ID is refused wherever it
//!   stands, and the same holds for the controller's input. The first output of a new lineage bound
//!   to the account's input is no successor and is not refused
//!   (`a_second_output_bound_to_the_account_or_its_controller_is_refused_wherever_it_stands`).
//! - A script that reads another input's successor through `OpAuthOutputIdx` finds the account's
//!   real successor in every order of the outputs, and never a decoy with the account's script at
//!   another output, unbound or starting a lineage of its own. The library finds the same output
//!   (`a_reader_finds_the_accounts_successor_by_its_binding_in_every_order`).
//!
//! This is execution in Rusty Kaspa's script engine with covenant rules on, not acceptance by a
//! node. Every UTXO is a public test value.

mod common;

use std::{fs, path::Path};

use common::*;
use kaa_core_account::Account;
use kaa_devkit_wallet::{AccountExt, Coin};
use kaspa_consensus_core::{
    Hash,
    hashing::covenant_id::covenant_id,
    tx::{CovenantBinding, ScriptPublicKey, TransactionOutpoint, TransactionOutput, UtxoEntry},
};
use kaspa_txscript::{opcodes::codes, script_builder::ScriptBuilder};
use kaspa_txscript_errors::{CovenantsError, TxScriptError};

// ---------------------------------------------------------------------------
// Probes: plain scripts that ask the engine what an input authorized
// ---------------------------------------------------------------------------

/// A script that passes only if, for each `(input, outputs)`, the engine counts exactly `outputs`
/// as authorized by `input`, in that order.
fn probe(expected: &[(usize, Vec<usize>)]) -> ScriptPublicKey {
    let mut builder = ScriptBuilder::new();
    for (input, outputs) in expected {
        builder.add_i64(*input as i64).unwrap().add_op(codes::OpAuthOutputCount).unwrap();
        builder.add_i64(outputs.len() as i64).unwrap().add_op(codes::OpNumEqualVerify).unwrap();
        for (k, output) in outputs.iter().enumerate() {
            builder
                .add_i64(*input as i64)
                .unwrap()
                .add_i64(k as i64)
                .unwrap()
                .add_op(codes::OpAuthOutputIdx)
                .unwrap();
            builder.add_i64(*output as i64).unwrap().add_op(codes::OpNumEqualVerify).unwrap();
        }
    }
    builder.add_op(codes::OpTrue).unwrap();
    ScriptPublicKey::from_vec(0, builder.drain())
}

/// A script that asks for the k-th output `input` authorized, and passes if the engine gives any.
fn asks_for(input: usize, k: usize) -> ScriptPublicKey {
    let mut builder = ScriptBuilder::new();
    builder
        .add_i64(input as i64)
        .unwrap()
        .add_i64(k as i64)
        .unwrap()
        .add_op(codes::OpAuthOutputIdx)
        .unwrap();
    builder.add_op(codes::OpDrop).unwrap().add_op(codes::OpTrue).unwrap();
    ScriptPublicKey::from_vec(0, builder.drain())
}

/// A script that passes only if the first output input `input` authorized stands at `at` and holds
/// the script input `input` spends: what a reader does that finds another input's successor through
/// its binding.
fn reads_successor_of(input: usize, at: usize) -> ScriptPublicKey {
    let mut builder = ScriptBuilder::new();
    builder
        .add_i64(input as i64)
        .unwrap()
        .add_i64(0)
        .unwrap()
        .add_op(codes::OpAuthOutputIdx)
        .unwrap();
    builder
        .add_op(codes::OpDup)
        .unwrap()
        .add_i64(at as i64)
        .unwrap()
        .add_op(codes::OpNumEqualVerify)
        .unwrap();
    builder.add_op(codes::OpTxOutputSpk).unwrap();
    builder.add_i64(input as i64).unwrap().add_op(codes::OpTxInputSpk).unwrap();
    builder.add_op(codes::OpEqual).unwrap();
    ScriptPublicKey::from_vec(0, builder.drain())
}

/// An input with `script`, under covenant `id` or none, spent with an empty signature script.
fn fabricated(tag: u8, script: ScriptPublicKey, id: Option<Hash>) -> Extra {
    let coin = Coin {
        outpoint: TransactionOutpoint::new(Hash::from_bytes([tag; 32]), 0),
        utxo: UtxoEntry::new(KAS, script, 0, false, id),
    };
    Extra { coin, signature_script: vec![] }
}

fn bound(input: u16, id: Hash) -> TransactionOutput {
    TransactionOutput::with_covenant(
        KAS,
        ScriptPublicKey::other(),
        Some(CovenantBinding::new(input, id)),
    )
}

/// Every order of `items`.
fn permutations<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
    if items.len() <= 1 {
        return vec![items.to_vec()];
    }
    let mut all = Vec::new();
    for at in 0..items.len() {
        let mut rest = items.to_vec();
        let first = rest.remove(at);
        for mut tail in permutations(&rest) {
            tail.insert(0, first.clone());
            all.push(tail);
        }
    }
    all
}

/// Give each output of `outputs` that is bound to an input that does not carry its covenant ID the
/// ID the engine derives for it, now that it stands where it stands. Outputs bound to one input
/// form one group.
fn derive_new_lineages(inputs: &[Extra], outputs: &mut [TransactionOutput], new: &[usize]) {
    let mut groups: Vec<(u16, Vec<usize>)> = Vec::new();
    for &at in new {
        let input = outputs[at].covenant.unwrap().authorizing_input;
        match groups.iter_mut().find(|(other, _)| *other == input) {
            Some((_, members)) => members.push(at),
            None => groups.push((input, vec![at])),
        }
    }
    for (input, mut members) in groups {
        members.sort();
        let outpoint = inputs[input as usize].coin.outpoint;
        let id = covenant_id(outpoint, members.iter().map(|&at| (at as u32, &outputs[at])));
        for at in members {
            outputs[at].covenant = Some(CovenantBinding::new(input, id));
        }
    }
}

#[test]
fn the_engine_finds_for_an_input_only_the_outputs_bound_to_it_under_its_own_covenant_id() {
    // Input 0 carries lineage A and authorizes two outputs of it. Input 1 carries lineage B and
    // authorizes one. Input 2 belongs to no covenant. Beside them stand an output without a binding
    // that holds the script of input 0, a new lineage authorized by input 0 and one authorized by
    // input 2. In every order of these seven outputs the engine gives input 0 exactly its two
    // outputs of lineage A, in the order they stand, input 1 its one, and input 2 none.
    let a = Hash::from_bytes([0xa1; 32]);
    let b = Hash::from_bytes([0xb1; 32]);
    let script_of_0 = probe(&[]);
    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        A,
        B,
        Unbound,
        NewFrom0,
        NewFrom2,
    }
    let kinds =
        [Kind::A, Kind::A, Kind::B, Kind::Unbound, Kind::NewFrom0, Kind::NewFrom0, Kind::NewFrom2];
    let mut checked = 0;
    for order in permutations(&kinds) {
        let mut outputs: Vec<TransactionOutput> = order
            .iter()
            .map(|kind| match kind {
                Kind::A => bound(0, a),
                Kind::B => bound(1, b),
                Kind::Unbound => TransactionOutput::new(KAS, script_of_0.clone()),
                Kind::NewFrom0 => bound(0, Hash::default()),
                Kind::NewFrom2 => bound(2, Hash::default()),
            })
            .collect();
        let at = |wanted: Kind| {
            order
                .iter()
                .enumerate()
                .filter(|(_, kind)| **kind == wanted)
                .map(|(at, _)| at)
                .collect::<Vec<_>>()
        };
        let expected = vec![(0, at(Kind::A)), (1, at(Kind::B)), (2, vec![])];
        let inputs = [
            fabricated(0x01, probe(&expected), Some(a)),
            fabricated(0x02, probe(&[]), Some(b)),
            fabricated(0x03, probe(&[]), None),
        ];
        let new: Vec<usize> = [at(Kind::NewFrom0), at(Kind::NewFrom2)].concat();
        derive_new_lineages(&inputs, &mut outputs, &new);
        let (tx, entries) = raw(&inputs, &outputs);
        tx.assert_passes(&entries, 0);
        // The probe is a comparison: with the two outputs of lineage A in the other order, or with
        // the unbound output counted for input 0, it fails.
        let a_outputs = at(Kind::A);
        for wrong in
            [vec![a_outputs[1], a_outputs[0]], [a_outputs.clone(), at(Kind::Unbound)].concat()]
        {
            let mut probing = inputs.clone();
            probing[0] = fabricated(0x01, probe(&[(0, wrong)]), Some(a));
            let (tx, entries) = raw(&probing, &outputs);
            assert!(tx.run(&entries, 0).is_err());
        }

        // Past the last authorized output, and for the input outside every covenant, the engine
        // gives no index at all.
        for (input, k) in [(0, 2), (1, 1), (2, 0)] {
            let mut asking = inputs.clone();
            asking[0] = fabricated(0x01, asks_for(input, k), Some(a));
            let (tx, entries) = raw(&asking, &outputs);
            match tx.run(&entries, 0) {
                Err(TxScriptError::CovenantsError(CovenantsError::InvalidAuthCovOutIndex(..))) => {}
                other => panic!("input {input}, k {k}: {other:?}"),
            }
        }
        checked += 1;
    }
    assert_eq!(checked, 5040);
}

#[test]
fn an_output_under_an_id_its_input_does_not_carry_is_a_new_lineage_or_the_transaction_is_invalid() {
    // Inputs as above: lineage A, lineage B, and a coin outside every covenant. Each output below
    // claims lineage A while bound to an input that does not carry it, or claims an ID the engine
    // does not derive, or names an input the transaction does not have. The engine refuses to build
    // the covenant context, so every input of the transaction fails, whatever its script, wherever
    // the output stands.
    let a = Hash::from_bytes([0xa1; 32]);
    let b = Hash::from_bytes([0xb1; 32]);
    let inputs = [
        fabricated(0x01, probe(&[]), Some(a)),
        fabricated(0x02, probe(&[]), Some(b)),
        fabricated(0x03, probe(&[]), None),
    ];
    let honest =
        vec![bound(0, a), bound(1, b), TransactionOutput::new(KAS, ScriptPublicKey::ordinary())];
    let (tx, entries) = raw(&inputs, &honest);
    tx.assert_accepted(&entries);

    for (claim, what) in [
        (bound(1, a), "lineage A, bound to the input of lineage B"),
        (bound(2, a), "lineage A, bound to the input outside every covenant"),
        (bound(0, Hash::from_bytes([0xc1; 32])), "an ID nobody derived, bound to input 0"),
        (bound(3, a), "lineage A, bound to an input that does not exist"),
    ] {
        for at in 0..=honest.len() {
            let mut outputs = honest.clone();
            outputs.insert(at, claim.clone());
            let (tx, entries) = raw(&inputs, &outputs);
            for index in 0..inputs.len() {
                match tx.run(&entries, index) {
                    Err(TxScriptError::CovenantsError(
                        CovenantsError::WrongGenesisCovenantId(..)
                        | CovenantsError::AuthInputOutOfBounds(..),
                    )) => {}
                    other => panic!("{what} at output {at}, input {index}: {other:?}"),
                }
            }
        }
    }

    // The same output with the ID the engine derives is a new lineage. It is valid, and it is not
    // counted as authorized by its input.
    for input in [0u16, 1, 2] {
        for at in 0..=honest.len() {
            let mut outputs = honest.clone();
            outputs.insert(at, bound(input, Hash::default()));
            derive_new_lineages(&inputs, &mut outputs, &[at]);
            let successor_of = |lineage: usize| if at <= lineage { lineage + 1 } else { lineage };
            let mut checking = inputs.clone();
            checking[0] = fabricated(
                0x01,
                probe(&[(0, vec![successor_of(0)]), (1, vec![successor_of(1)]), (2, vec![])]),
                Some(a),
            );
            let (tx, entries) = raw(&checking, &outputs);
            tx.assert_accepted(&entries);
        }
    }
}

// ---------------------------------------------------------------------------
// The compiler
// ---------------------------------------------------------------------------

/// Every checked-in Silverscript file of the workspace, by its path from the workspace's root.
fn generated_scripts() -> Vec<(String, String)> {
    fn walk(directory: &Path, found: &mut Vec<(String, String)>) {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "sil") {
                found.push((path.display().to_string(), fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    for folder in ["core", "devkit", "examples"] {
        walk(&root.join(folder), &mut found);
    }
    let root = root.display().to_string() + "/";
    let mut found: Vec<(String, String)> = found
        .into_iter()
        .map(|(path, source)| (path.strip_prefix(&root).unwrap().to_string(), source))
        .collect();
    found.sort();
    found
}

/// The statements of a Silverscript file, each on one line with the indentation it starts at: its
/// lines without the comments and the blank ones, and a statement the compiler wraps over several
/// lines joined again. A statement ends where its parentheses are closed and the line ends with
/// `;`, `{` or `}`.
fn statements_of(source: &str) -> Vec<String> {
    let mut statements: Vec<String> = Vec::new();
    let mut open = 0;
    let mut whole = true;
    for line in source.lines() {
        let piece = line.trim();
        if piece.is_empty() || piece.starts_with("//") {
            continue;
        }
        match statements.last_mut() {
            Some(statement) if !whole => {
                if !(statement.ends_with('(') || piece.starts_with(')')) {
                    statement.push(' ');
                }
                statement.push_str(piece);
            }
            _ => statements.push(line.trim_end().to_string()),
        }
        open += piece.matches('(').count();
        open -= piece.matches(')').count();
        whole = open == 0 && piece.ends_with([';', '{', '}']);
    }
    assert!(whole, "the file ends inside a statement");
    statements
}

/// The entries of a Silverscript file: each one's name and the statements of its body, without
/// their indentation.
fn entries_of(source: &str) -> Vec<(String, Vec<String>)> {
    let mut entries = Vec::new();
    let statements = statements_of(source);
    let mut statements = statements.iter();
    while let Some(statement) = statements.next() {
        let Some(rest) = statement.strip_prefix("    entry ") else { continue };
        let name = rest.split('(').next().unwrap().to_string();
        let body: Vec<String> = statements
            .by_ref()
            .take_while(|statement| statement.as_str() != "    }")
            .map(|statement| statement.trim().to_string())
            .collect();
        entries.push((name, body));
    }
    entries
}

#[test]
fn the_compiler_requires_one_authorized_output_and_makes_it_the_successor() {
    // For `emits next: X` the compiler opens the entry with two statements: the input authorizes
    // exactly one output, and that output, the first and only one `OpAuthOutputIdx` gives, is
    // `next`. Every rule about the successor reads it there: its script, either the input's own
    // (`become next <- self`) or the script with the new state (`validateOutputState`). None of
    // these scripts has a rule on what its successor holds. For `emits none` the input authorizes
    // no output. The account and its address are written by hand, not in Argent, and have no
    // Silverscript: `tests/scripts.rs` holds what they are. Upstream: `current_output_prelude` in
    // upstream/argent/src/compiler/codegen/sil/body.rs.
    let scripts = generated_scripts();
    let names: Vec<&str> = scripts.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(
        names,
        [
            "examples/policy/recovery/contract/contracts/generated/Policy.sil",
            "examples/sigscheme/ots/contract/contracts/generated/SigScheme.sil",
            "examples/sigscheme/schnorr-masked/contract/contracts/generated/SigScheme.sil",
            "examples/sigscheme/schnorr/contract/contracts/generated/SigScheme.sil",
            "examples/sigscheme/slh-dsa/contract/contracts/generated/SigScheme.sil",
        ]
    );
    let mut successors = 0;
    for (path, source) in &scripts {
        let entries = entries_of(source);
        assert!(!entries.is_empty(), "{path}");
        for (name, body) in entries {
            let at = format!("{path}, entry {name}");
            if body.iter().any(|line| line.contains("gen__next_output_idx")) {
                successors += 1;
                assert_eq!(
                    body[0], "require(OpAuthOutputCount(this.activeInputIndex) == 1);",
                    "{at}"
                );
                assert_eq!(
                    body[1],
                    "int gen__next_output_idx = OpAuthOutputIdx(this.activeInputIndex, 0);",
                    "{at}"
                );
                assert!(!body.iter().any(|line| line.contains(".value")), "{at}");
                let same = "require(tx.outputs[gen__next_output_idx].scriptPubKey == tx.inputs[this.activeInputIndex].scriptPubKey);";
                let updated = body
                    .iter()
                    .filter(|line| line.starts_with("validateOutputState(gen__next_output_idx, "))
                    .count();
                assert_eq!(body.iter().filter(|line| *line == same).count() + updated, 1, "{at}");
                assert_eq!(
                    body.iter().filter(|line| line.starts_with("validateOutputState(")).count(),
                    updated,
                    "{at}"
                );
                // Nothing asks for another authorized output of this input than its first and only
                // one, the successor, and nothing asks where the successor stands. The compiler
                // asks once. The recover entry of the recovery policy asks once more, in its own
                // source: it reads its successor's script to tell whether it comes back changed.
                let count = |asked: &str| -> usize {
                    body.iter().map(|line| line.matches(asked).count()).sum()
                };
                let asked = count("OpAuthOutputIdx(this.activeInputIndex, ");
                assert_eq!(asked, count("OpAuthOutputIdx(this.activeInputIndex, 0)"), "{at}");
                let own = path.contains("policy/recovery") && name == "recover";
                assert_eq!(asked, 1 + own as usize, "{at}");
                assert!(!body.iter().any(|line| line.contains("gen__next_output_idx ==")), "{at}");
            } else {
                assert_eq!(
                    body[0], "require(OpAuthOutputCount(this.activeInputIndex) == 0);",
                    "{at}"
                );
            }
        }
    }
    // Both entries of the recovery policy and the four sigschemes.
    assert_eq!(successors, 6);
}

// ---------------------------------------------------------------------------
// The account and its controller, as they are
// ---------------------------------------------------------------------------

#[test]
fn a_second_output_bound_to_the_account_or_its_controller_is_refused_wherever_it_stands() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x91);
    let theirs = OpenController::open(&kit, 0x92);
    let coin = kit.deposit(account.id, 0x93, 5 * KAS);
    let (inputs, honest_outputs) =
        honest(&kit, &account, &controller, std::slice::from_ref(&coin), &[paid(5 * KAS - FEE)]);
    let (tx, entries) = raw(&inputs, &honest_outputs);
    tx.assert_accepted(&entries);

    // An extra output at every place.
    for at in 0..=honest_outputs.len() {
        let with = |extra: TransactionOutput| {
            let mut outputs = honest_outputs.clone();
            outputs.insert(at, extra);
            outputs
        };
        // A second successor of the account: the same, or one that names another controller, or
        // another script under the ID.
        for extra in [
            honest_outputs[0].clone(),
            account_output(&account, &Account::try_new(theirs.id).unwrap(), RESERVE, 0),
            TransactionOutput::with_covenant(
                KAS,
                ScriptPublicKey::other(),
                Some(CovenantBinding::new(0, account.id)),
            ),
        ] {
            let (tx, entries) = raw(&inputs, &with(extra));
            assert!(tx.run(&entries, 0).is_err(), "a second account output at {at}");
            assert_rejected(&tx, &entries, 0);
        }
        // A second successor of the controller.
        let (tx, entries) = raw(&inputs, &with(controller_output(&kit, &controller, 1)));
        assert_rejected(&tx, &entries, 1);

        // The first output of a new lineage, bound to the account's input: no successor, and nobody
        // refuses it. Its ID comes from the account's outpoint, so it is no ID that exists already.
        let mut outputs = with(TransactionOutput::with_covenant(
            KAS,
            ScriptPublicKey::other(),
            Some(CovenantBinding::new(0, Hash::default())),
        ));
        derive_new_lineages(&inputs, &mut outputs, &[at]);
        assert_ne!(outputs[at].covenant.unwrap().covenant_id, account.id);
        let (tx, entries) = raw(&inputs, &outputs);
        tx.assert_accepted(&entries);
    }
}

#[test]
fn a_reader_finds_the_accounts_successor_by_its_binding_in_every_order() {
    // The account, its controller, a coin and a reader: an input whose script finds the account's
    // successor through `OpAuthOutputIdx(0, 0)` and compares its script with the account's. Beside
    // the account's successor stand the controller's, a payment, and two decoys that hold the
    // account's script: one without a binding and one that starts a lineage of its own from the
    // coin. In every order of the five outputs every input passes, and the reader lands on the real
    // successor, and so does the library. The decoys are never returned.
    let kit = kit();
    let (account, controller) = open_account(&kit, 0xa1);
    let coin = kit.deposit(account.id, 0xa2, 5 * KAS);
    let (mut inputs, honest_outputs) =
        honest(&kit, &account, &controller, std::slice::from_ref(&coin), &[]);
    let script = account.coin.utxo.script_public_key.clone();
    let decoy = TransactionOutput::new(RESERVE, script.clone());
    let new_lineage = TransactionOutput::with_covenant(
        RESERVE,
        script,
        Some(CovenantBinding::new(2, Hash::default())),
    );
    let parts = [
        honest_outputs[0].clone(),
        honest_outputs[1].clone(),
        paid(5 * KAS - FEE),
        decoy,
        new_lineage,
    ];
    let reader = inputs.len();
    inputs.push(fabricated(0xa3, reads_successor_of(0, 0), None));
    let mut checked = 0;
    for order in permutations(&[0usize, 1, 2, 3, 4]) {
        let mut outputs: Vec<TransactionOutput> =
            order.iter().map(|&part| parts[part].clone()).collect();
        let started = order.iter().position(|&part| part == 4).unwrap();
        derive_new_lineages(&inputs, &mut outputs, &[started]);
        let successor = order.iter().position(|&part| part == 0).unwrap();
        inputs[reader] = fabricated(0xa3, reads_successor_of(0, successor), None);
        let (tx, entries) = raw(&inputs, &outputs);
        tx.assert_accepted(&entries);
        assert_eq!(
            account.successor(&account.state, &tx).unwrap().coin.outpoint.index as usize,
            successor
        );
        // A reader that expects the successor anywhere else is refused.
        for elsewhere in (0..outputs.len()).filter(|&at| at != successor) {
            let mut wrong = inputs.clone();
            wrong[reader] = fabricated(0xa3, reads_successor_of(0, elsewhere), None);
            let (tx, entries) = raw(&wrong, &outputs);
            assert!(tx.run(&entries, reader).is_err());
        }
        checked += 1;
    }
    assert_eq!(checked, 120);
}

/// A payment of `value` to an ordinary script, as an output.
fn paid(value: u64) -> TransactionOutput {
    let output = pay(value);
    TransactionOutput::with_covenant(output.value, output.script_public_key, output.covenant)
}
