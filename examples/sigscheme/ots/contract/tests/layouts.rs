//! Where the account and its controller stand.
//!
//! The account stands at any input and asks the controller it names, whose witness starts with the
//! reference to the account: the input the account stands at. The one-time-signature sigscheme
//! reads nothing of that reference, and its signature names no account. It is over the engine's
//! signing hash of the sigscheme's own input, which covers every input by its outpoint: a signature
//! is for one transaction, with whatever stands in it.
//!
//! The tests here put the account behind other inputs, hand the controller a reference to every
//! other input, put two accounts with a sigscheme each into one transaction, present a signature in
//! another layout, lay out two accounts that name one sigscheme in every order, and let a second
//! sigscheme sign along beside the one an account names.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant rules on. It is not
//! acceptance by a node. Every key is a public test value.

use argent_runtime::{ArtifactValue, state};
use kaa_core_account::{Account, AccountOperation::Keep, CallerRef};
use kaa_devkit_argent::{ArtifactExt, Controller, Kit};
use kaa_devkit_wallet::{Coin, Error as WalletError, Live, P2sh, Word};
use kaa_examples_sigscheme_ots_contract::{Ots, Signature};
use kaa_examples_sigscheme_ots_testing::*;
use kaspa_consensus_core::tx::{
    CovenantBinding, ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry,
};

/// A chain of keys and the controller that holds its next public key.
struct Signer {
    chain: Chain,
    controller: Live<Ots>,
}

impl Signer {
    fn next_public_key(&self) -> Word {
        self.chain.after(0)
    }

    /// As an input, with no witness yet, and its successor at output `at`.
    fn pair(&self, kit: &Kit<'_>, at: usize) -> (Input, TransactionOutput) {
        let script = Ots { public_key: self.next_public_key() }.script_public_key(kit).unwrap();
        let output = TransactionOutput::with_covenant(
            self.controller.coin.utxo.amount,
            script,
            Some(CovenantBinding::new(at as u16, self.controller.id)),
        );
        (Input { coin: self.controller.coin.clone(), signature_script: vec![] }, output)
    }

    /// The controller's witness with `signature` and with the reference to a caller at input
    /// `caller` that is only spent.
    fn witness(&self, caller: usize, signature: &Signature) -> Vec<u8> {
        let caller_ref = CallerRef::new(caller as u16, false).unwrap();
        let args = [
            ArtifactValue::Bytes(caller_ref.number().to_vec()),
            ArtifactValue::Bytes(self.next_public_key().to_vec()),
            ArtifactValue::Bytes(signature.bytes()),
        ];
        scripts()
            .entry_signature_script(
                "SigScheme",
                state! { public_key: self.controller.state.public_key },
                "authorize",
                &args,
            )
            .unwrap()
    }

    /// Sign exactly `tx` with the first key and write the witness of this controller at input `at`,
    /// which starts with the reference to input `caller`. Returns the signature and the signing
    /// hash it covers.
    fn sign(
        &self,
        tx: &mut Transaction,
        entries: &[UtxoEntry],
        at: usize,
        caller: usize,
    ) -> (Signature, Word) {
        let m = sighash(tx, entries, at);
        let signature = self.chain.key(0).sign(&m);
        tx.inputs[at].signature_script = self.witness(caller, &signature);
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
fn kept(account: &Live<Account>, at: usize) -> (Input, TransactionOutput) {
    let signature_script = account.state.signature_script(Keep);
    let output = TransactionOutput::with_covenant(
        account.coin.utxo.amount,
        account.state.script_public_key(),
        Some(CovenantBinding::new(at as u16, account.id)),
    );
    (Input { coin: account.coin.clone(), signature_script: signature_script.to_vec() }, output)
}

/// The coin of `account`, paid out in full less the fee.
fn paid(account: &Live<Account>, coin: &kaa_devkit_wallet::Coin) -> (Input, TransactionOutput) {
    (
        Input::address(account.id, coin.clone()),
        TransactionOutput::new(coin.utxo.amount - FEE, ScriptPublicKey::other()),
    )
}

/// A coin of whoever builds the transaction, and its change.
fn ordinary(tag: u8) -> (Input, TransactionOutput) {
    (
        Input::ordinary(Coin::ordinary(tag, KAS)),
        TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary()),
    )
}

fn paired(pairs: Vec<(Input, TransactionOutput)>) -> (Transaction, Vec<UtxoEntry>) {
    let (inputs, outputs): (Vec<Input>, Vec<TransactionOutput>) = pairs.into_iter().unzip();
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
fn the_account_stands_behind_other_inputs_and_checks_the_caller_reference_itself() {
    let kit = kit();
    let (account, signer, coin) = opened(&kit, 0x10);

    // The account behind a coin of whoever pays the fee, the controller right after it, and the
    // coin. The controller's witness starts with the reference to the account at input 1.
    let layout = || {
        paired(vec![ordinary(0x11), kept(&account, 1), signer.pair(&kit, 2), paid(&account, &coin)])
    };
    let (mut tx, entries) = layout();
    let (signature, _) = signer.sign(&mut tx, &entries, 2, 1);
    tx.assert_accepted(&entries);

    // The caller reference is the account's to check, and the account does: with one that names any
    // other input, the controller passes, and the account refuses. The signature is the same one:
    // it covers no witness.
    for caller in [0, 2, 3] {
        let (mut tx, entries) = layout();
        assert_eq!(signer.sign(&mut tx, &entries, 2, caller).0, signature);
        assert_eq!(refusing(&tx, &entries), [1], "the caller reference names input {caller}");
    }
}

#[test]
fn the_library_finds_each_account_at_its_own_input() {
    // The library says at which input an account stands: `Live::check_input` passes there and
    // nowhere else, and `Live::check_continued` gives the input of each account.
    let kit = kit();
    let (account, signer, coin) = opened(&kit, 0x18);
    let (tx, entries) = paired(vec![
        ordinary(0x19),
        kept(&account, 1),
        signer.pair(&kit, 2),
        paid(&account, &coin),
    ]);
    account.check_input(&tx, 1).unwrap();
    assert_eq!(Live::check_continued(&tx, &entries, &[&account]).unwrap(), [1]);
    for pointed in [0, 2, 3, 4] {
        assert_eq!(
            account.check_input(&tx, pointed).unwrap_err(),
            WalletError::NotSpentAt { outpoint: account.coin.outpoint, input: pointed }
        );
    }

    // Two accounts with controllers of their own: each stands at its own input and at no other.
    let (second, second_signer, second_coin) = opened(&kit, 0x1c);
    let (tx, entries) = paired(vec![
        kept(&account, 0),
        signer.pair(&kit, 1),
        kept(&second, 2),
        second_signer.pair(&kit, 3),
        paid(&account, &coin),
        paid(&second, &second_coin),
    ]);
    assert_eq!(Live::check_continued(&tx, &entries, &[&account, &second]).unwrap(), [0, 2]);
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
            paid(&first, &first_coin),
            paid(&second, &second_coin),
        ])
    };
    let (mut tx, entries) = both();
    let (signature, m) = first_signer.sign(&mut tx, &entries, 1, 0);
    second_signer.sign(&mut tx, &entries, 3, 2);
    tx.assert_accepted(&entries);

    // Each signature is needed. With a signature of the second chain over another hash in its
    // place, the signing hash of the first controller's input, the second controller refuses. The
    // second account and its coin only ask that their controller is an input, and pass.
    let (mut wrong, entries) = both();
    first_signer.sign(&mut wrong, &entries, 1, 0);
    let other = second_signer.chain.key(0).sign(&sighash(&wrong, &entries, 1));
    wrong.inputs[3].signature_script = second_signer.witness(2, &other);
    wrong.finalize();
    assert_eq!(refusing(&wrong, &entries), [3]);

    // The first signature in another layout: the second pair in front. The signing hash of its
    // input there is not the one it signed.
    let (mut swapped, entries) = paired(vec![
        kept(&second, 0),
        second_signer.pair(&kit, 1),
        kept(&first, 2),
        first_signer.pair(&kit, 3),
        paid(&second, &second_coin),
        paid(&first, &first_coin),
    ]);
    second_signer.sign(&mut swapped, &entries, 1, 0);
    assert_ne!(sighash(&swapped, &entries, 3), m);
    swapped.inputs[3].signature_script = first_signer.witness(2, &signature);
    swapped.finalize();
    assert_eq!(refusing(&swapped, &entries), [3]);

    // The first account alone, its controller and its coin.
    let (mut alone, entries) =
        paired(vec![kept(&first, 0), first_signer.pair(&kit, 1), paid(&first, &first_coin)]);
    alone.inputs[1].signature_script = first_signer.witness(0, &signature);
    alone.finalize();
    assert_eq!(refusing(&alone, &entries), [1]);
}

#[test]
fn two_accounts_that_name_one_controller_never_act_in_one_transaction() {
    // Two accounts name one controller, and each holds one coin. The five inputs in all 120 orders.
    // The controller signs exactly each transaction. Its witness starts with one caller reference,
    // which names one input: once the one of each account. The account that stands there passes,
    // wherever the controller stands, and the other account refuses: the reference is not the one
    // to it. So in every order one account refuses, and nothing else does.
    let kit = kit();
    let (first, signer, first_coin) = opened(&kit, 0x30);
    let second = kit.open_account(0x38, signer.controller.id);
    let second_coin = kit.deposit(second.id, 0x38, 10 * KAS);
    let part = |which: usize, at: usize| match which {
        0 => kept(&first, at),
        1 => kept(&second, at),
        2 => signer.pair(&kit, at),
        3 => paid(&first, &first_coin),
        _ => paid(&second, &second_coin),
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
                "inputs in the order {order:?}, with the reference to account {answered}"
            );
            // The library refuses the two accounts before it looks at the order.
            assert_eq!(
                Live::check_continued(&tx, &entries, &[&first, &second]).unwrap_err(),
                WalletError::SharedController(first.state.controller)
            );
            signed += 1;
        }
    }
    assert_eq!(signed, 240);
}

/// A payment of the coin at the account's address with two one-time-signature sigschemes in it:
/// `front` at input 1 and `behind` at input 2, each with its successor at the output of its own
/// index. Each signs the engine's signing hash of its own input with the first key of its chain.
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
    layout.extras.insert(0, Input { coin: other.coin.clone(), signature_script: vec![] });
    layout.outputs.insert(
        FIRST_FREE,
        TransactionOutput::with_covenant(
            other.coin.utxo.amount,
            Ots { public_key: chain.after(0) }.script_public_key(kit).unwrap(),
            Some(CovenantBinding::new(FIRST_FREE as u16, other.id)),
        ),
    );
    // The other controller signs the signing hash of its own input, input 2.
    let m = sighash(&layout.unsigned(), &layout.entries(), FIRST_FREE);
    let signature = chain.key(0).sign(&m);
    layout.extras[0].signature_script =
        signature_script(kit, &other.state, &layout.caller_ref(), chain.after(0), &signature)
            .unwrap();
    (layout.owner_signed(kit, front.1.key(0)), layout.entries())
}

#[test]
fn a_second_controller_may_sign_along() {
    // No rule says at which input a controller stands, so two one-time-signature sigschemes can
    // stand in one transaction: the one the account names, and a second one, which signs the same
    // transaction at its own input. Every input of it passes.
    //
    // Nobody gains by it. Each signature covers the whole transaction through the signing hash of
    // its own input, so the second controller adds nothing that the first has not signed and takes
    // nothing away. And the account still asks the controller it names, so the second one decides
    // nothing for the account. It uses up a key of its own chain.
    let kit = kit();
    let chain = Chain::new(0x10, 3);
    let (account, sigscheme) = open_account(&kit, 0x71, chain.head());
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    let other = Chain::new(0x30, 2);
    let second = open_ots(&kit, 0x75, other.head());
    let (tx, entries) =
        two_sign(&kit, &account, coin.clone(), (&sigscheme, &chain), (&second, &other));
    // The account, the two controllers and the coin.
    assert_eq!((tx.inputs.len(), tx.outputs.len()), (4, 4));
    tx.assert_accepted(&entries);

    // The other half: the second controller in front of the one the account names, which signs at
    // input 2. The account finds its controller there by its covenant ID, with the reference to the
    // account, and every input passes as before.
    let (tx, entries) =
        two_sign(&kit, &account, coin.clone(), (&second, &other), (&sigscheme, &chain));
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
