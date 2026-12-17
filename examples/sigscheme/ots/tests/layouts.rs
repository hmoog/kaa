//! Where the account stands, and which account a signature is for.
//!
//! The account stands at any input and asks the controller it names, whose witness starts with the
//! reference to the account: the input the account stands at. The one-time-signature sigscheme
//! reads nothing of that reference. It takes the input of the account from a second argument of its
//! witness and puts that input's covenant ID into the signed message. So the witness says which
//! account a signature is for, and the signature holds the witness to it.
//!
//! The tests here put the account behind other inputs, point the witness at every other input, put
//! two accounts with a sigscheme each into one transaction, present a signature in another layout,
//! lay out two accounts that name one sigscheme in every order, and let a second sigscheme sign
//! along beside the one an account names.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant rules on. It is not
//! acceptance by a node. Every key is a public test value.

mod common;

use argent_runtime::{ArtifactValue, state};
use common::*;
use kaa_core_account::{Account, AccountOperation::Keep, CallerRef};
use kaa_devkit_argent::{ArtifactExt, Controller, Kit};
use kaa_devkit_wallet::{Coin, Live, P2sh, Word};
use kaa_examples_sigscheme_ots::{Ots, Signature, SpendMessage};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry},
};
use kaspa_txscript_errors::TxScriptError;

/// A chain of keys and the controller that holds its next guard.
struct Signer {
    chain: Chain,
    controller: Live<Ots>,
}

impl Signer {
    fn previous(&self) -> Word {
        self.chain.after(0)
    }

    /// As an input, with no witness yet, and its successor at output `at`.
    fn pair(&self, kit: &Kit<'_>, at: usize) -> (Extra, TransactionOutput) {
        let script = Ots { guard: self.previous() }.script_public_key(kit).unwrap();
        let output = TransactionOutput::with_covenant(
            self.controller.coin.utxo.amount,
            script,
            Some(CovenantBinding::new(at as u16, self.controller.id)),
        );
        (Extra { coin: self.controller.coin.clone(), signature_script: vec![] }, output)
    }

    /// The first key's signature over the message for `account`, with the signing hash `m`.
    /// Assembled by hand, because the library refuses a message for the account ID zero.
    fn signature(&self, account: Hash, m: Word) -> Signature {
        let mut message = Vec::new();
        for word in [
            self.controller.id.as_bytes(),
            account.as_bytes(),
            self.controller.state.guard,
            self.previous(),
            m,
        ] {
            message.extend_from_slice(&word);
        }
        if account != Hash::default() {
            let checked = SpendMessage {
                controller_id: self.controller.id.as_bytes(),
                account_id: account.as_bytes(),
                guard: self.controller.state.guard,
                previous: self.previous(),
                sighash: m,
            };
            assert_eq!(checked.bytes().unwrap().to_vec(), message);
        }
        self.chain.key(0).sign(&message)
    }

    /// The controller's witness with the reference to a caller at input `caller` that is only
    /// spent, and with `account_input` as the account's input, which may be any integer.
    fn witness(
        &self,
        caller: usize,
        account_input: i64,
        signature: &Signature,
        m: Word,
    ) -> Vec<u8> {
        let caller_ref = CallerRef::new(caller as u16, false).unwrap();
        let args = [
            ArtifactValue::Bytes(caller_ref.number().to_vec()),
            ArtifactValue::Int(account_input),
            ArtifactValue::Bytes(self.previous().to_vec()),
            ArtifactValue::Bytes(signature.salt.to_vec()),
            ArtifactValue::Bytes(signature.proof.clone()),
            ArtifactValue::Bytes(m.to_vec()),
            ArtifactValue::Bytes(Ots::helper_signature(&m).to_vec()),
        ];
        scripts()
            .entry_signature_script(
                "SigScheme",
                state! { guard: self.controller.state.guard },
                "authorize",
                &args,
            )
            .unwrap()
    }

    /// Sign exactly `tx` for the account at input `account` and write the witness of this
    /// controller at input `at`, which starts with the reference to that account. Returns the
    /// signature and the signing hash it covers.
    fn sign(
        &self,
        tx: &mut Transaction,
        entries: &[UtxoEntry],
        at: usize,
        account: usize,
    ) -> (Signature, Word) {
        self.sign_asked(tx, entries, at, account, account)
    }

    /// [`Signer::sign`] with a witness that starts with the reference to input `caller`.
    fn sign_asked(
        &self,
        tx: &mut Transaction,
        entries: &[UtxoEntry],
        at: usize,
        account: usize,
        caller: usize,
    ) -> (Signature, Word) {
        let m = sighash(tx, entries, at);
        let signature = self.signature(entries[account].covenant_id.unwrap_or_default(), m);
        tx.inputs[at].signature_script = self.witness(caller, account as i64, &signature, m);
        tx.finalize();
        (signature, m)
    }
}

/// An account that names a fresh controller of its own, and one coin of 10 KAS.
fn opened(kit: &Kit<'_>, tag: u8) -> (Live<Account>, Signer, kaa_devkit_wallet::Coin) {
    let chain = Chain::new(tag, 2);
    let (account, controller) = open_account(kit, tag, chain.head());
    let coin = kit.deposit(account.id, tag, 10 * KAS);
    (account, Signer { chain, controller }, coin)
}

/// The account as it is, and its successor at output `at`.
fn kept(account: &Live<Account>, at: usize) -> (Extra, TransactionOutput) {
    let signature_script = account.state.signature_script(Keep);
    let output = TransactionOutput::with_covenant(
        account.coin.utxo.amount,
        account.state.script_public_key(),
        Some(CovenantBinding::new(at as u16, account.id)),
    );
    (Extra { coin: account.coin.clone(), signature_script: signature_script.to_vec() }, output)
}

/// The coin of `account`, paid out in full less the fee.
fn paid(
    kit: &Kit<'_>,
    account: &Live<Account>,
    coin: &kaa_devkit_wallet::Coin,
) -> (Extra, TransactionOutput) {
    (
        Extra::address(kit, account.id, coin.clone()),
        TransactionOutput::new(coin.utxo.amount - FEE, ScriptPublicKey::other()),
    )
}

/// A coin of whoever builds the transaction, and its change.
fn ordinary(tag: u8) -> (Extra, TransactionOutput) {
    (
        Extra::ordinary(Coin::ordinary(tag, KAS)),
        TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary()),
    )
}

fn paired(pairs: Vec<(Extra, TransactionOutput)>) -> (Transaction, Vec<UtxoEntry>) {
    let (inputs, outputs): (Vec<Extra>, Vec<TransactionOutput>) = pairs.into_iter().unzip();
    raw(&inputs, &outputs)
}

/// The inputs whose own scripts refuse `tx`, each for a reason of its own script.
fn refusing(tx: &Transaction, entries: &[UtxoEntry]) -> Vec<usize> {
    let refusing: Vec<usize> =
        (0..entries.len()).filter(|index| tx.run(entries, *index).is_err()).collect();
    for index in &refusing {
        tx.assert_rejected(entries, *index);
    }
    refusing
}

#[test]
fn the_witness_says_where_the_account_stands_and_the_signature_holds_it_there() {
    let kit = kit();
    let (account, signer, coin) = opened(&kit, 0x10);

    // The account behind a coin of whoever pays the fee, the controller right after it, and the
    // coin. Signed for the account at input 1.
    let layout = || {
        paired(vec![
            ordinary(0x11),
            kept(&account, 1),
            signer.pair(&kit, 2),
            paid(&kit, &account, &coin),
        ])
    };
    let (mut tx, entries) = layout();
    let (signature, m) = signer.sign(&mut tx, &entries, 2, 1);
    tx.assert_accepted(&entries);

    // The same signature with the witness pointing elsewhere: at the coin and at the coin, which
    // belong to no covenant; at the controller itself, whose ID is not the one signed; and past the
    // last input. The controller refuses each, and only the controller: the caller reference still
    // names the account's input.
    for pointed in [0, 2, 3, 4] {
        let mut pointing = tx.clone();
        pointing.inputs[2].signature_script = signer.witness(1, pointed, &signature, m);
        pointing.finalize();
        assert_eq!(refusing(&pointing, &entries), [2], "the witness points at input {pointed}");
    }
    // At a negative index the engine stops the controller's script: no input has that index.
    let mut negative = tx.clone();
    negative.inputs[2].signature_script = signer.witness(1, -1, &signature, m);
    negative.finalize();
    assert!(matches!(negative.run(&entries, 2), Err(TxScriptError::InvalidIndex(-1))));
    for index in [0, 1, 3] {
        negative.run(&entries, index).unwrap();
    }

    // Signed for each of those inputs instead, with the message naming what stands there: the
    // controller accepts a signature for its own ID, and refuses the ordinary coin and the coin at
    // the address, whose ID is zero.
    for (pointed, refused) in [(0, vec![2]), (2, vec![]), (3, vec![2])] {
        let (mut tx, entries) = layout();
        signer.sign_asked(&mut tx, &entries, 2, pointed, 1);
        assert_eq!(refusing(&tx, &entries), refused, "signed for input {pointed}");
    }

    // The caller reference is the account's to check, and the account does: with one that names any
    // other input, the controller passes, and the account refuses.
    for caller in [0, 2, 3] {
        let (mut tx, entries) = layout();
        signer.sign_asked(&mut tx, &entries, 2, 1, caller);
        assert_eq!(refusing(&tx, &entries), [1], "the caller reference names input {caller}");
    }
}

#[test]
fn the_library_refuses_a_witness_index_that_does_not_point_at_the_account() {
    // The library checks the index before anything is signed: the account it acts for stands there.
    // Signed for the controller's own input, the controller passes above, and the signature acts
    // for no account; the library refuses that index as well.
    let kit = kit();
    let (account, signer, coin) = opened(&kit, 0x18);
    let (tx, entries) = paired(vec![
        ordinary(0x19),
        kept(&account, 1),
        signer.pair(&kit, 2),
        paid(&kit, &account, &coin),
    ]);
    account.check_input(&tx, 1).unwrap();
    assert_eq!(Live::check_paired(&tx, &entries, &[&account]).unwrap(), [1]);
    for pointed in [0, 2, 3, 4] {
        let refusal = account.check_input(&tx, pointed).unwrap_err().to_string();
        assert_eq!(
            refusal,
            format!(
                "the witness points at input {pointed}, and the account it acts for is not there"
            )
        );
    }

    // Two accounts with controllers of their own: each index points at its own account and at no
    // other.
    let (second, second_signer, second_coin) = opened(&kit, 0x1c);
    let (tx, entries) = paired(vec![
        kept(&account, 0),
        signer.pair(&kit, 1),
        kept(&second, 2),
        second_signer.pair(&kit, 3),
        paid(&kit, &account, &coin),
        paid(&kit, &second, &second_coin),
    ]);
    assert_eq!(Live::check_paired(&tx, &entries, &[&account, &second]).unwrap(), [0, 2]);
    account.check_input(&tx, 0).unwrap();
    second.check_input(&tx, 2).unwrap();
    assert!(account.check_input(&tx, 2).is_err());
    assert!(second.check_input(&tx, 0).is_err());
}

#[test]
fn two_accounts_with_controllers_of_their_own_pay_in_one_transaction() {
    let kit = kit();
    let (first, first_signer, first_coin) = opened(&kit, 0x20);
    let (second, second_signer, second_coin) = opened(&kit, 0x28);
    let both = || {
        paired(vec![
            kept(&first, 0),
            first_signer.pair(&kit, 1),
            kept(&second, 2),
            second_signer.pair(&kit, 3),
            paid(&kit, &first, &first_coin),
            paid(&kit, &second, &second_coin),
        ])
    };
    let (mut tx, entries) = both();
    let (signature, m) = first_signer.sign(&mut tx, &entries, 1, 0);
    second_signer.sign(&mut tx, &entries, 3, 2);
    tx.assert_accepted(&entries);

    // Each signature is needed. With a signature of the second chain over another message in its
    // place, the second controller refuses. The second account and its coin only ask that their
    // controller is an input, and pass.
    let (mut wrong, entries) = both();
    first_signer.sign(&mut wrong, &entries, 1, 0);
    let other = sighash(&wrong, &entries, 3);
    wrong.inputs[3].signature_script =
        second_signer.witness(2, 2, &second_signer.signature(first.id, other), other);
    wrong.finalize();
    assert_eq!(refusing(&wrong, &entries), [3]);

    // The first signature with the witness pointing at the second account, the second controller,
    // either coin or nothing: the first controller refuses each.
    for pointed in [2, 3, 4, 5, 6] {
        let mut pointing = tx.clone();
        pointing.inputs[1].signature_script = first_signer.witness(0, pointed, &signature, m);
        pointing.finalize();
        assert_eq!(refusing(&pointing, &entries), [1], "the witness points at input {pointed}");
    }

    // The first chain may sign for the second account: the message then names the second account,
    // and the first controller passes. That gives it nothing. The second account still asks its own
    // controller, whose signature the transaction needs as before.
    let (mut other, entries) = both();
    first_signer.sign_asked(&mut other, &entries, 1, 2, 0);
    second_signer.sign(&mut other, &entries, 3, 2);
    other.assert_accepted(&entries);

    // The first signature in another layout: the second pair in front. Its own signing hash beside
    // it, or the one it signed, which is not this transaction's.
    let (mut swapped, entries) = paired(vec![
        kept(&second, 0),
        second_signer.pair(&kit, 1),
        kept(&first, 2),
        first_signer.pair(&kit, 3),
        paid(&kit, &second, &second_coin),
        paid(&kit, &first, &first_coin),
    ]);
    second_signer.sign(&mut swapped, &entries, 1, 0);
    let own = sighash(&swapped, &entries, 3);
    assert_ne!(own, m);
    for m in [own, m] {
        swapped.inputs[3].signature_script = first_signer.witness(2, 2, &signature, m);
        swapped.finalize();
        assert_eq!(refusing(&swapped, &entries), [3]);
    }

    // The first account alone, its controller and its coin.
    let (mut alone, entries) =
        paired(vec![kept(&first, 0), first_signer.pair(&kit, 1), paid(&kit, &first, &first_coin)]);
    alone.inputs[1].signature_script = first_signer.witness(0, 0, &signature, m);
    alone.finalize();
    assert_eq!(refusing(&alone, &entries), [1]);
}

#[test]
fn two_accounts_that_name_one_controller_never_act_in_one_transaction() {
    // Two accounts name one controller, and each holds one coin. The five inputs in all 120 orders.
    // The controller signs exactly each transaction, once for each account. Its witness starts with
    // one caller reference, which names one input. The account that stands there passes, wherever
    // the controller stands, and the other account refuses: the reference is not the one to it. So
    // in every order one account refuses, and nothing else does.
    let kit = kit();
    let (first, signer, first_coin) = opened(&kit, 0x30);
    let second = kit.open_account(0x38, signer.controller.id);
    let second_coin = kit.deposit(second.id, 0x38, 10 * KAS);
    let part = |which: usize, at: usize| match which {
        0 => kept(&first, at),
        1 => kept(&second, at),
        2 => signer.pair(&kit, at),
        3 => paid(&kit, &first, &first_coin),
        _ => paid(&kit, &second, &second_coin),
    };
    let mut signed = 0;
    for order in orders(5) {
        let place = |which: usize| order.iter().position(|part| *part == which).unwrap();
        for (answered, refusing_account) in [(0, 1), (1, 0)] {
            let (mut tx, entries) =
                paired(order.iter().enumerate().map(|(at, which)| part(*which, at)).collect());
            signer.sign(&mut tx, &entries, place(2), place(answered));
            assert_eq!(
                refusing(&tx, &entries),
                [place(refusing_account)],
                "inputs in the order {order:?}, signed for account {answered}"
            );
            // The library refuses the two accounts before it looks at the order.
            let refusal =
                Live::check_paired(&tx, &entries, &[&first, &second]).unwrap_err().to_string();
            assert_eq!(refusal, "two accounts in one transaction name one controller");
            signed += 1;
        }
    }
    assert_eq!(signed, 240);
}

/// A payment of the coin at the account's address with two one-time-signature sigschemes in it:
/// `front` at input 1 and `behind` at input 2, each with its successor at the output of its own
/// index. Each signs the engine's signing hash of its own input under its own ID with the first key
/// of its chain.
fn two_sign(
    kit: &Kit<'_>,
    account: &Live<Account>,
    coin: Coin,
    front: (&Live<Ots>, &Chain),
    behind: (&Live<Ots>, &Chain),
) -> (Transaction, Vec<UtxoEntry>) {
    let mut layout = Raw::honest(
        kit,
        &spend(account, front.0, front.1.after(0), vec![coin], vec![pay(10 * KAS - FEE)]),
    );
    let (other, chain) = behind;
    layout.extras.insert(0, Extra { coin: other.coin.clone(), signature_script: vec![] });
    layout.outputs.insert(
        FIRST_FREE,
        TransactionOutput::with_covenant(
            other.coin.utxo.amount,
            Ots { guard: chain.after(0) }.script_public_key(kit).unwrap(),
            Some(CovenantBinding::new(FIRST_FREE as u16, other.id)),
        ),
    );
    // The same account as the controller at input 1 signs for, under the other controller's ID,
    // guard and successor guard, and the signing hash of input 2.
    let m = sighash(&layout.unsigned(), &layout.entries(), FIRST_FREE);
    let theirs = SpendMessage {
        controller_id: other.id.as_bytes(),
        account_id: account.id.as_bytes(),
        guard: other.state.guard,
        previous: chain.after(0),
        sighash: m,
    };
    let signature = chain.key(0).sign(&theirs.bytes().unwrap());
    layout.extras[0].signature_script = signature_script(
        kit,
        &other.state,
        &layout.caller_ref(),
        AT_ACCOUNT,
        chain.after(0),
        &signature,
        m,
        &Ots::helper_signature(&m),
    )
    .unwrap();
    (layout.owner_signed(kit, front.1.key(0)), layout.entries())
}

#[test]
fn a_second_controller_may_sign_along() {
    // No rule says at which input a controller stands, so two one-time-signature sigschemes can
    // stand in one transaction: the one the account names, and a second one, which signs the same
    // transaction under its own ID. Every input of it passes.
    //
    // Nobody gains by it. Each signature covers the whole transaction through the signing hash of
    // its own input, so the second controller adds nothing that the first has not signed and takes
    // nothing away. And the account still asks the controller it names, so the second one decides
    // nothing for the account. It uses up a key of its own chain.
    let kit = kit();
    let chain = Chain::new(0x10, 3);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    let other = Chain::new(0x30, 2);
    let second = open_ots(&kit, 0x75, other.head());
    let (tx, entries) =
        two_sign(&kit, &account, coin.clone(), (&signer, &chain), (&second, &other));
    // The account, the two controllers and the coin.
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (4, 4));
    tx.assert_accepted(&entries);

    // The other half: the second controller in front of the one the account names, which signs at
    // input 2. The account finds its controller there by its covenant ID, with the reference to the
    // account, and every input passes as before.
    let (tx, entries) =
        two_sign(&kit, &account, coin.clone(), (&second, &other), (&signer, &chain));
    assert_eq!(entries.len(), 4);
    tx.assert_accepted(&entries);

    // Without the one the account names, the second controller's signature opens nothing: the
    // account refuses, and nothing else does.
    let layout = Raw::honest(
        &kit,
        &spend(&account, &second, other.after(0), vec![coin], vec![pay(10 * KAS - FEE)]),
    );
    let tx = layout.owner_signed(&kit, other.key(0));
    assert_rejected_only_at(&tx, &layout.entries(), AT_ACCOUNT);
}
