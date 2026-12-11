//! The crate is two scripts, the account's of `src/account.rs` and the
//! address script of `src/address.rs`, and nothing else.
//!
//! They are written opcode by opcode, not compiled. This file holds them
//! once more as a listing, so that a change to either is a change here
//! too, and pins their sizes. `tests/necessity.rs` shows what each rule
//! is for.

mod common;

use common::*;
use kaa_account::{Account, AccountCode, AccountRule, Address, AddressCode, AddressRule, Error};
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
    let mut script = vec![OpData32];
    script.extend(account_id);
    // An input carries the account ID.
    script.push(OpCovInputCount);
    script
}

#[test]
fn the_account_script_is_this_listing() {
    let controller = Hash::from_bytes([0x5a; 32]);
    let account = Account::new(controller).unwrap();
    assert_eq!(account.redeem_script(), account_listing(&controller.as_bytes()));
    assert_eq!(account.redeem_script().len(), 90);
    // The code after the controller is the 57 bytes the script reads back.
    assert_eq!(AccountCode::LEN, 57);
    assert_eq!(account.redeem_script()[33..], AccountCode::STANDARD.0);
    assert_eq!(account.script_public_key(), pay_to_script_hash_script(&account_listing(&controller.as_bytes())));
    assert_eq!(account.controller, controller);
    assert!(account.code.is_standard());
}

#[test]
fn the_address_script_is_this_listing() {
    let id = Hash::from_bytes([0xa5; 32]);
    let address = Address::new(id).unwrap();
    assert_eq!(address.redeem_script(), address_listing(&id.as_bytes()));
    assert_eq!(address.redeem_script().len(), 34);
    assert_eq!(address.redeem_script()[33..], AddressCode::STANDARD.0);
    assert_eq!(address.account_id, id);
    assert!(address.code.is_standard());
}

#[test]
fn an_address_is_the_hash_of_the_template_with_the_account_id_in_it() {
    // The address is a function of the account ID and nothing else: the
    // template with the ID in its slot, hashed into a P2SH script. A kit
    // gives the same, and the KCC-2 commitment is that hash.
    let kit = kit();
    let id = Hash::from_bytes([0x3c; 32]);
    let redeem = address_listing(&id.as_bytes());
    assert_eq!(Address::new(id).unwrap().script_public_key(), pay_to_script_hash_script(&redeem));
    assert_eq!(kit.address(id).unwrap(), Address::new(id).unwrap());
    assert_eq!(kit.address_commitment(id).unwrap()[..], pay_to_script_hash_script(&redeem).script()[2..34]);
    // And the account's script is the account template with the
    // controller in it.
    let controller = Hash::from_bytes([0x4d; 32]);
    assert_eq!(kit.account(controller).unwrap(), Account::new(controller).unwrap());
    assert_eq!(
        Account::new(controller).unwrap().script_public_key(),
        pay_to_script_hash_script(&account_listing(&controller.as_bytes()))
    );
}

#[test]
fn zero_names_no_account_and_no_address() {
    assert_eq!(Account::new(Hash::default()), Err(Error::ZeroController));
    assert_eq!(Account::new(Hash::from_bytes([1; 32])).unwrap().update(Hash::default()), Err(Error::ZeroController));
    assert_eq!(Address::new(Hash::default()), Err(Error::ZeroAccountId));
}

#[test]
fn an_update_spends_the_account_as_it_was() {
    // The signature script pushes the next controller, then the account's
    // script as it was: the script of the output it spends. Afterwards the
    // account names the next controller.
    let first = Hash::from_bytes([0x64; 32]);
    let next = Hash::from_bytes([0x65; 32]);
    let mut account = Account::new(first).unwrap();
    let signature_script = account.update(next).unwrap();
    assert_eq!(account, Account::new(next).unwrap());
    let spent = account_listing(&first.as_bytes());
    assert_eq!(signature_script, [&[OpData32][..], &next.as_bytes(), &[OpPushData1, 90], &spent].concat());
    assert_eq!(signature_script.len(), 125);
    // Refused, it leaves the account as it was.
    assert_eq!(account.update(Hash::default()), Err(Error::ZeroController));
    assert_eq!(account, Account::new(next).unwrap());
    // The close pushes an empty item, which reads as zero, then the script.
    let closing = account.close();
    assert_eq!(closing, [&[OpFalse][..], &[OpPushData1, 90], &account_listing(&next.as_bytes())].concat());
    assert_eq!(closing.len(), 93);
}

#[test]
fn the_default_is_the_standard_script_with_zero_in_the_slot() {
    // An account and an address with zero in the slot, which no account
    // comes to hold, and nothing else changed. The openings refuse it.
    assert_eq!(Account::default().redeem_script(), account_listing(&[0; 32]));
    assert_eq!(Account::default().controller, Hash::default());
    assert!(Account::default().code.is_standard());
    assert_eq!(Address::default().redeem_script(), address_listing(&[0; 32]));
    assert_eq!(Address::default().account_id, Hash::default());
    let controller = Hash::from_bytes([0x60; 32]);
    let mut account = Account::default();
    account.update(controller).unwrap();
    assert_eq!(account, Account::new(controller).unwrap());
}

#[test]
fn code_in_place_of_a_rule_keeps_the_length_and_is_seen() {
    // Code put in place of a rule is padded with `OpNop` to the rule's
    // block, so the code keeps its length, and with it the length the
    // account's script holds of its own code.
    let account = Account::new(Hash::from_bytes([0x61; 32])).unwrap();
    let block = AccountCode::block(AccountRule::ControllerRightAfter);
    assert_eq!(account.code.0[block.clone()], *AccountRule::ControllerRightAfter.code());
    let edited = account.replacing(AccountRule::ControllerRightAfter, &[OpDrop]);
    assert!(!edited.code.is_standard());
    assert_eq!(edited.code.0[block.start], OpDrop);
    assert!(edited.code.0[block.start + 1..block.end].iter().all(|byte| *byte == OpNop));
    assert_eq!(edited.code.0[block.end..], account.code.0[block.end..]);
    assert_eq!(edited.redeem_script().len(), account.redeem_script().len());
    // Its successor carries the same code, and so does a kit's account.
    let next = Hash::from_bytes([0x62; 32]);
    let mut successor = edited;
    successor.update(next).unwrap();
    assert_eq!(successor.code, edited.code);
    let kit = kit().replacing(AccountRule::ControllerRightAfter, &[OpDrop]);
    assert_eq!(kit.account(next).unwrap(), successor);
    // The address likewise.
    let address = Address::new(Hash::from_bytes([0x63; 32])).unwrap().without_rule(AddressRule::AccountIsSpent);
    assert!(!address.code.is_standard());
    assert_eq!(address.code.0, [OpNop]);
}

#[test]
#[should_panic(expected = "the code is longer than the block of the rule it stands in")]
fn code_longer_than_the_rule_is_refused() {
    let block = AccountCode::block(AccountRule::ControllerRightAfter);
    let _ = Account::default().replacing(AccountRule::ControllerRightAfter, &vec![OpNop; block.len() + 1]);
}
