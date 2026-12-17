//! The crate is two scripts, the account's of `src/account.rs` and the address script of
//! `src/address.rs`, and nothing else.
//!
//! They are written opcode by opcode, rule by rule, in `src/account_rule.rs` and
//! `src/address_rule.rs`, not compiled. This file holds them once more as a listing, so that a
//! change to either is a change here too, and pins their sizes. `tests/necessity.rs` shows what
//! each rule is for.

mod common;

use common::*;
use kaa_core_account::{
    Account,
    AccountOperation::{ChangeController, Close, Keep},
    AccountRule, Address, AddressRule, RedeemScript,
};
use kaa_devkit_wallet::P2sh;
use kaspa_consensus_core::Hash;
use kaspa_txscript::{opcodes::codes::*, pay_to_script_hash_script};
use zerocopy::{FromBytes, IntoBytes};

/// The account's script around its slot, the covenant ID of the controller it names. It runs on
/// `[next, controller]`: the witness pushes the controller it names next.
fn account_listing(controller: &[u8; 32]) -> Vec<u8> {
    let mut script = vec![OpData32];
    script.extend(controller);
    script.extend([
        // The account is only spent when it names the same controller next.
        Op2Dup,
        OpEqual,
        // The reference to it: twice its input index and that flag, in two bytes, behind the
        // opcode that pushes two bytes, which is the byte 2.
        OpTxInputIndex,
        OpDup,
        OpAdd,
        OpAdd,
        Op2,
        OpTuck,
        OpNum2Bin,
        OpCat,
        // The signature script of the first input that carries that controller's covenant ID
        // starts with it.
        OpSwap,
        Op0,
        OpCovInputIdx,
        Op0,
        Op3,
        OpTxInputScriptSigSubstr,
        OpEqualVerify,
        // A next controller that reads as true is named. Anything else goes to the branch that
        // closes.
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
        // That output holds this script, naming the next controller: the push of it, with the
        // opcode its size makes, then the last 68 bytes of this input's signature script, which
        // end with this script's tail.
        OpSwap,
        OpSize,
        OpSwap,
        OpCat,
        OpTxInputIndex,
        OpDup,
        OpTxInputScriptSigLen,
        OpDup,
        OpData1,
        0x80 | 68,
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
        // Closed, it authorizes no output, and the witness pushed nothing for the next controller:
        // the count is zero, which the engine writes as no bytes, and the two are the same bytes.
        OpTxInputIndex,
        OpAuthOutputCount,
        OpEqual,
        OpEndIf,
    ]);
    script
}

/// The address script around its slot, the account ID. It runs on an empty stack: its witness is
/// the script alone.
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
    let account = Account::new(controller);
    assert_eq!(account.redeem_script(), account_listing(&controller.as_bytes()));
    assert_eq!(size_of::<Account>(), 101);
    // Field by field: the push of the controller, the controller, and the 68 bytes of code that the
    // script reads back.
    assert_eq!((account.push, account.controller, account.code.len()), (OpData32, controller, 68));
    assert_eq!(
        account.script_public_key(),
        pay_to_script_hash_script(&account_listing(&controller.as_bytes()))
    );
    assert_eq!(account.controller, controller);
}

#[test]
fn the_address_script_is_this_listing() {
    let id = Hash::from_bytes([0xa5; 32]);
    let address = Address::new(id);
    assert_eq!(address.redeem_script(), address_listing(&id.as_bytes()));
    assert_eq!(size_of::<Address>(), 34);
    assert_eq!((address.push, address.account_id, address.code), (OpData32, id, [OpCovInputCount]));
}

#[test]
fn an_address_is_the_hash_of_the_template_with_the_account_id_in_it() {
    // The address is a function of the account ID and nothing else: the template with the ID in its
    // slot, hashed into a P2SH script. A kit gives the same, and the KCC-2 commitment is that hash.
    let kit = kit();
    let id = Hash::from_bytes([0x3c; 32]);
    let redeem = address_listing(&id.as_bytes());
    assert_eq!(Address::new(id).script_public_key(), pay_to_script_hash_script(&redeem));
    assert_eq!(kit.framework.address(id).unwrap(), Address::new(id));
    assert_eq!(
        kit.framework.address(id).unwrap().script_hash()[..],
        pay_to_script_hash_script(&redeem).script()[2..34]
    );
    // And the account's script is the account template with the controller in it.
    let controller = Hash::from_bytes([0x4d; 32]);
    assert_eq!(kit.framework.account(controller).unwrap(), Account::new(controller));
    assert_eq!(
        Account::new(controller).script_public_key(),
        pay_to_script_hash_script(&account_listing(&controller.as_bytes()))
    );
}

#[test]
fn the_scripts_take_zero_and_the_kit_refuses_it() {
    // kaa-core-account writes any covenant ID, as the scripts take any. The kit, the wallet layer,
    // refuses zero as a controller and as an account ID.
    assert_eq!(Account::new(Hash::default()), Account::default());
    assert_eq!(Address::new(Hash::default()), Address::default());
    let kit = kit();
    assert!(kit.framework.account(Hash::default()).is_err());
    assert!(kit.framework.address(Hash::default()).is_err());
}

#[test]
fn each_signature_script_spends_the_account_as_it_was() {
    // Each signature script pushes what the account names next, then the account's script as it
    // was: the script of the output it spends.
    let first = Hash::from_bytes([0x64; 32]);
    let next = Hash::from_bytes([0x65; 32]);
    let spent = account_listing(&first.as_bytes());
    let account = Account::new(first);
    // Kept, the account comes back as it is: its witness pushes the controller it names. Changing
    // to that controller is the same witness.
    let kept = [&[OpData32][..], &first.as_bytes(), &[OpPushData1, 101], &spent].concat();
    assert_eq!(account.signature_script(Keep)[..], kept);
    assert_eq!(account.signature_script(ChangeController(first))[..], kept);
    assert_eq!(account.next_account(Keep), Some(account));
    // Naming another, the witness pushes that one, then the script as it was.
    let signature_script = account.signature_script(ChangeController(next));
    assert_eq!(account.next_account(ChangeController(next)), Some(Account::new(next)));
    assert_eq!(
        signature_script[..],
        [&[OpData32][..], &next.as_bytes(), &[OpPushData1, 101], &spent].concat()
    );
    assert_eq!((signature_script.len(), Account::SIGNATURE_SCRIPT_LEN), (136, 136));
    // The close pushes an empty item, the one form the account closes for, then the script.
    let closing = account.signature_script(Close);
    assert_eq!(closing[..], [&[OpFalse][..], &[OpPushData1, 101], &spent].concat());
    assert_eq!((closing.len(), Account::CLOSING_SIGNATURE_SCRIPT_LEN), (104, 104));
    assert_eq!(account.next_account(Close), None);
}

#[test]
fn an_account_and_an_address_are_their_bytes_read_and_written_in_place() {
    // Each is its script field by field, with an alignment of one and no padding: its bytes are its
    // script.
    assert_eq!((size_of::<Account>(), align_of::<Account>()), (101, 1));
    assert_eq!((size_of::<Address>(), align_of::<Address>()), (34, 1));
    let controller = Hash::from_bytes([0x66; 32]);
    let account = Account::new(controller);
    assert_eq!(account.as_bytes(), account_listing(&controller.as_bytes()));
    // A signature script ends with the account's script, here after 35 bytes, an odd offset. The
    // account is read there, in place.
    let signature_script = account.signature_script(Keep);
    let (witness, read) = Account::ref_from_suffix(&signature_script).unwrap();
    assert_eq!((witness.len(), *read, read.controller), (35, account, controller));
    assert!(Account::ref_from_bytes(&signature_script[36..]).is_err());
    // Written in place, the next controller lands in those bytes, and nothing before them changes.
    let next = Hash::from_bytes([0x67; 32]);
    let mut bytes = signature_script.to_vec();
    Account::mut_from_suffix(&mut bytes).unwrap().1.controller = next;
    assert_eq!(bytes[..35], signature_script[..35]);
    assert_eq!(*Account::ref_from_suffix(&bytes).unwrap().1, Account::new(next));
    // The address likewise.
    let id = Hash::from_bytes([0x68; 32]);
    let signature_script = Address::new(id).signature_script();
    assert_eq!(Address::ref_from_suffix(&signature_script).unwrap().1.account_id, id);
}

#[test]
fn the_default_is_the_standard_script_with_zero_in_the_slot() {
    // An account and an address with zero in the slot, which no account comes to hold, and nothing
    // else changed. The openings refuse it.
    assert_eq!(Account::default().redeem_script(), account_listing(&[0; 32]));
    assert_eq!(Account::default().controller, Hash::default());
    assert!(Account::default().is_standard());
    assert_eq!(Address::default().redeem_script(), address_listing(&[0; 32]));
    assert_eq!(Address::default().account_id, Hash::default());
    let controller = Hash::from_bytes([0x60; 32]);
    assert_eq!(Account { controller, ..Account::default() }, Account::new(controller));
}

#[test]
fn code_in_place_of_a_rule_keeps_the_length_and_is_seen() {
    // Code put in place of a rule is padded with `OpNop` to the rule's block in the code, so the
    // code keeps its length, which the script holds. Nothing else changes.
    let account = Account::new(Hash::from_bytes([0x61; 32]));
    let block = AccountRule::ControllerReceivesCallerRef.block();
    assert_eq!(
        Account::CODE.bytes[block.clone()],
        [
            Op2Dup,
            OpEqual,
            OpTxInputIndex,
            OpDup,
            OpAdd,
            OpAdd,
            Op2,
            OpTuck,
            OpNum2Bin,
            OpCat,
            OpSwap,
            Op0,
            OpCovInputIdx,
            Op0,
            Op3,
            OpTxInputScriptSigSubstr,
            OpEqualVerify
        ]
    );
    assert_eq!(account.code, Account::CODE.bytes);
    let edited = account.replacing(AccountRule::ControllerReceivesCallerRef, &[OpDrop]);
    assert!(!edited.is_standard());
    assert_eq!(edited.code[block.start], OpDrop);
    assert!(edited.code[block.start + 1..block.end].iter().all(|byte| *byte == OpNop));
    assert_eq!(edited.code[block.end..], account.code[block.end..]);
    assert_eq!(Account { code: account.code, ..edited }, account);
    // Its successor carries the same code, and so does a kit's account.
    let next = Hash::from_bytes([0x62; 32]);
    let successor = Account { controller: next, ..edited };
    let kit = kit().replacing(AccountRule::ControllerReceivesCallerRef, &[OpDrop]);
    assert_eq!(kit.framework.account(next).unwrap(), successor);
    // The address likewise.
    let address =
        Address::new(Hash::from_bytes([0x63; 32])).without_rule(AddressRule::AccountIsSpent);
    assert!(!address.is_standard());
    assert_eq!(address.code, [OpNop]);
}

#[test]
#[should_panic(expected = "the code is longer than the block of the rule it stands in")]
fn code_longer_than_the_rule_is_refused() {
    let block = AccountRule::ControllerReceivesCallerRef.block();
    let _ = Account::default()
        .replacing(AccountRule::ControllerReceivesCallerRef, &vec![OpNop; block.len() + 1]);
}
