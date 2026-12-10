//! The framework is the two scripts of `src/scripts.rs`, and nothing else.
//!
//! They are written opcode by opcode, not compiled. This file holds them
//! once more as a listing, so that a change to either is a change here
//! too, and pins their sizes. `tests/necessity.rs` shows what each rule
//! is for.

mod common;

use common::*;
use kaa_account::{AccountState, scripts};
use kaspa_consensus_core::Hash;
use kaspa_txscript::{opcodes::codes::*, pay_to_script_hash_script};

/// The account's script around its slot, the covenant ID of the controller
/// it names. It runs on `[next, controller]`: the witness pushes the
/// controller it names next.
fn account_listing(controller: &[u8; 32]) -> Vec<u8> {
    let mut script = vec![OpData32];
    script.extend(controller);
    script.extend([
        // The input right after the account carries that controller.
        OpTxInputIndex,
        Op1Add,
        OpInputCovenantId,
        OpEqualVerify,
        // Zero, or anything else that reads as false, closes the account.
        OpDup,
        OpIf,
        // The next controller is 32 bytes.
        OpSize,
        OpData1,
        32,
        OpNumEqualVerify,
        // The account authorizes one output, which keeps its value.
        OpTxInputIndex,
        OpAuthOutputCount,
        Op1,
        OpNumEqualVerify,
        OpTxInputIndex,
        Op0,
        OpAuthOutputIdx,
        OpDup,
        OpTxOutputAmount,
        OpTxInputIndex,
        OpTxInputAmount,
        OpNumEqualVerify,
        // That output holds this script, naming the next controller:
        // the push of it, then the last 57 bytes of this input's
        // signature script, which end with this script's tail.
        OpSwap,
        OpData1,
        32,
        OpSwap,
        OpCat,
        OpTxInputIndex,
        OpDup,
        OpTxInputScriptSigLen,
        OpDup,
        OpData1,
        0x80 | 57,
        OpAdd,
        OpSwap,
        OpTxInputScriptSigSubstr,
        OpCat,
        OpBlake2b,
        OpData4,
        0x00,
        0x00,
        0xaa,
        0x20,
        OpSwap,
        OpCat,
        OpData1,
        0x87,
        OpCat,
        OpSwap,
        OpTxOutputSpk,
        OpEqual,
        OpElse,
        // Closed, it authorizes no output.
        OpDrop,
        OpTxInputIndex,
        OpAuthOutputCount,
        OpNot,
        OpEndIf,
    ]);
    script
}

/// The address script around its slot, the account ID. It runs on an
/// empty stack: its witness is the script alone.
#[rustfmt::skip]
fn address_listing(account_id: &[u8; 32]) -> Vec<u8> {
    let mut script = vec![
        // A coin at the address authorizes no output.
        OpTxInputIndex, OpAuthOutputCount, OpNot, OpVerify,
        OpData32,
    ];
    script.extend(account_id);
    // An input carries the account ID.
    script.push(OpCovInputCount);
    script
}

#[test]
fn the_account_script_is_this_listing() {
    let controller = [0x5a; 32];
    let template = scripts::account();
    assert_eq!(template.redeem(&controller), account_listing(&controller));
    assert_eq!(template.len(), 90);
    // The tail after the slot is the 57 bytes the script reads back.
    assert_eq!(template.len() - 33, 57);
    assert_eq!(template.script(&controller), pay_to_script_hash_script(&account_listing(&controller)));
}

#[test]
fn the_address_script_is_this_listing() {
    let id = [0xa5; 32];
    let template = scripts::address();
    assert_eq!(template.redeem(&id), address_listing(&id));
    assert_eq!(template.len(), 38);
}

#[test]
fn an_address_is_the_hash_of_the_template_with_the_account_id_in_it() {
    // The address is a function of the account ID and nothing else: the
    // template with the ID in its slot, hashed into a P2SH script. A kit
    // gives the same, and the KCC-2 commitment is that hash.
    let kit = kit();
    let id = Hash::from_bytes([0x3c; 32]);
    let redeem = address_listing(&id.as_bytes());
    assert_eq!(kit.address_script(id).unwrap(), pay_to_script_hash_script(&redeem));
    assert_eq!(kit.address_commitment(id).unwrap()[..], pay_to_script_hash_script(&redeem).script()[2..34]);
    assert_eq!(kit.framework().address.script(&id.as_bytes()), pay_to_script_hash_script(&redeem));
    // And the account's script is the account template with the
    // controller in it.
    let state = AccountState::naming(Hash::from_bytes([0x4d; 32]));
    assert_eq!(kaa_account::Account::script(&kit, &state).unwrap(), pay_to_script_hash_script(&account_listing(&state.controller)));
}

#[test]
fn the_framework_reports_its_two_scripts() {
    assert_eq!(kit().framework().script_bytes(), [("Account".to_string(), 90), ("Address".to_string(), 38)]);
}
