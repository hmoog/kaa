//! Pushes in a signature script that a test writes by hand.

use kaspa_txscript::script_builder::ScriptBuilder;

/// The engine's canonical push of `data`.
pub fn push(data: &[u8]) -> Vec<u8> {
    ScriptBuilder::new().add_data(data).unwrap().drain()
}

/// `script` with the canonical push of `data` where that of `stand_in` stands. Panics unless
/// `stand_in` is pushed exactly once.
pub fn replace_push(script: &[u8], stand_in: &[u8], data: &[u8]) -> Vec<u8> {
    let pushed = push(stand_in);
    let at: Vec<usize> = (0..=script.len().saturating_sub(pushed.len()))
        .filter(|at| script[*at..].starts_with(&pushed))
        .collect();
    assert_eq!(at.len(), 1, "the stand-in is pushed once");
    [&script[..at[0]], &push(data), &script[at[0] + pushed.len()..]].concat()
}
