//! Somebody holds one valid signed spend and tries to bend it.
//!
//! Each test starts from a transaction the owner really signed and changes one thing while keeping
//! the owner's witness. The one-time-signature sigscheme must refuse every variant. Where the
//! account has a rule of its own against the change, the test names that input as well. Where the
//! owner's key signs the altered layout itself, the test says so, and says what still refuses then
//! and what does not.
//!
//! The account names the sigscheme directly: the account is input 0, the sigscheme stands right
//! after it at input 1, and nothing stands between them. So the key decides everything the account
//! does, its successor included. What a policy between the two adds is tested in the crate of that
//! policy, such as `kaa-examples-policy-recovery-contract`.
//!
//! Inputs are run in Rusty Kaspa's script engine. Nothing is submitted anywhere, and every key here
//! is a public test value. One-time keys sign raw, with no journal.

use kaa_core_account::{
    Account,
    AccountOperation::{ChangeController, Keep},
    Address,
};
use kaa_devkit_argent::{Controller, Kit, LiveExt};
use kaa_devkit_wallet::{AccountExt, AddressExt, Coin, Live, P2sh, Word};
use kaa_examples_sigscheme_ots_contract::{Ots, Signature};
use kaa_examples_sigscheme_ots_testing::*;
use kaspa_consensus_core::{
    Hash,
    hashing::{
        covenant_id::covenant_id,
        sighash::{SigHashReusedValuesUnsync, calc_schnorr_signature_hash},
        sighash_type::{SIG_HASH_ALL, SIG_HASH_NONE},
    },
    subnets::SubnetworkId,
    tx::{
        CovenantBinding, PopulatedTransaction, ScriptPublicKey, Transaction, TransactionInput,
        TransactionOutput, UtxoEntry,
    },
};
use kaspa_txscript::opcodes::codes;

struct Scene {
    kit: Kit<'static>,
    chain: Chain,
    account: Live<Account>,
    signer: Live<Ots>,
    raw: Raw,
    signature: Signature,
    tx: Transaction,
    entries: Vec<UtxoEntry>,
}

/// 80 and 50 KAS in, 100 KAS to a payee, 29.95 KAS change to the account.
fn scene() -> Scene {
    let kit = kit();
    let chain = Chain::new(0x10, 3);
    let (account, signer) = open_account(&kit, 0x71, chain.head());
    let coins =
        vec![kit.deposit(account.id, 0x72, 80 * KAS), kit.deposit(account.id, 0x73, 50 * KAS)];
    let outputs = vec![pay(100 * KAS), kit.change(account.id, 30 * KAS - FEE)];
    let plan = spend(&account, &signer, chain.after(0), coins, outputs);
    let raw = Raw::honest(&kit, &plan);
    let signature = chain.key(0).sign(&raw.sighash());
    let tx = raw.build(&kit, &signature);
    let entries = raw.entries();
    tx.assert_accepted(&entries);
    Scene { kit, chain, account, signer, raw, signature, tx, entries }
}

impl Scene {
    /// The signed transaction with `change` applied.
    fn changed(&self, change: impl FnOnce(&mut Transaction)) -> Transaction {
        let mut tx = self.tx.clone();
        change(&mut tx);
        tx.finalize();
        tx
    }

    /// Apply `change` to the signed transaction and expect the controller to refuse it.
    fn refuses(&self, change: impl FnOnce(&mut Transaction)) {
        self.changed(change).assert_rejected(&self.entries, AT_OTS);
    }

    /// Rebuild with a changed layout but the owner's one signature, and expect the controller to
    /// refuse it.
    fn refuses_layout(&self, change: impl FnOnce(&mut Raw)) {
        let mut raw = self.raw.clone();
        change(&mut raw);
        raw.build(&self.kit, &self.signature).assert_rejected(&raw.entries(), AT_OTS);
    }

    /// A changed layout that the owner's key signs as it is, as a careless or coerced owner might:
    /// the transaction and what it spends.
    fn signed_as_changed(&self, change: impl FnOnce(&mut Raw)) -> (Transaction, Vec<UtxoEntry>) {
        let mut raw = self.raw.clone();
        change(&mut raw);
        (raw.owner_signed(&self.kit, self.chain.key(0)), raw.entries())
    }

    /// A further coin of the account, with its witness.
    fn coin(&self, tag: u8, value: u64) -> Extra {
        Extra::address(self.account.id, self.kit.deposit(self.account.id, tag, value))
    }
}

fn attacker_script() -> ScriptPublicKey {
    ScriptPublicKey::other()
}

#[test]
fn the_transaction_the_owner_signed_passes() {
    let scene = scene();
    for index in 0..scene.entries.len() {
        scene.tx.run(&scene.entries, index).unwrap();
    }
    // The hand-built transaction the other tests bend is the one the library assembles: the same
    // witnesses and the same outputs.
    let plan = spend(
        &scene.account,
        &scene.signer,
        scene.chain.after(0),
        scene.raw.extras.iter().map(|extra| extra.coin.clone()).collect(),
        vec![pay(100 * KAS), scene.kit.change(scene.account.id, 30 * KAS - FEE)],
    );
    assert_eq!(plan.message(&scene.kit).unwrap().sighash, scene.raw.sighash());
    let assembled = plan.prove(&scene.kit, &scene.signature).unwrap();
    assert_eq!(assembled.outputs, scene.tx.outputs);
    for index in 0..scene.entries.len() {
        assert_eq!(
            assembled.inputs[index].signature_script, scene.tx.inputs[index].signature_script,
            "input {index}"
        );
        assert_eq!(
            assembled.inputs[index].previous_outpoint,
            scene.tx.inputs[index].previous_outpoint
        );
    }
}

#[test]
fn the_payee_cannot_be_changed() {
    let scene = scene();
    scene.refuses(|tx| tx.outputs[PAYEE].script_public_key = attacker_script());
    // The same program under another script version.
    scene.refuses(|tx| {
        let program = tx.outputs[PAYEE].script_public_key.script().to_vec();
        tx.outputs[PAYEE].script_public_key = ScriptPublicKey::from_vec(1, program);
    });
}

#[test]
fn the_change_cannot_be_sent_elsewhere() {
    let scene = scene();
    scene.refuses(|tx| tx.outputs[CHANGE].script_public_key = attacker_script());
    // Another account's receive script is still a replacement.
    let (other, _) = open_account(&scene.kit, 0x7a, Chain::new(0x50, 1).head());
    let foreign = Address::try_new(other.id).unwrap().script_public_key();
    scene.refuses(|tx| tx.outputs[CHANGE].script_public_key = foreign);
}

#[test]
fn amounts_cannot_be_changed() {
    let scene = scene();
    // Take from the fee, give to the fee, or shift between payee and change.
    scene.refuses(|tx| tx.outputs[PAYEE].value += 1);
    scene.refuses(|tx| tx.outputs[PAYEE].value -= 1);
    scene.refuses(|tx| tx.outputs[CHANGE].value += FEE);
    scene.refuses(|tx| {
        tx.outputs[PAYEE].value -= KAS;
        tx.outputs[CHANGE].value += KAS;
    });
    // What the account and its controller hold is signed like any output.
    for successor in [AT_ACCOUNT, AT_OTS] {
        for (kept, paid) in [(RESERVE - KAS, 100 * KAS + KAS), (RESERVE + KAS, 100 * KAS - KAS)] {
            let tx = scene.changed(|tx| {
                tx.outputs[successor].value = kept;
                tx.outputs[PAYEE].value = paid;
            });
            tx.assert_rejected(&scene.entries, AT_OTS);
            // The owner's key signs the shifted values, and every input passes. Neither script has
            // a rule on its own value: signed, what each holds moves like any coin's value.
            let (tx, entries) = scene.signed_as_changed(|raw| {
                raw.outputs[successor].value = kept;
                raw.outputs[PAYEE].value = paid;
            });
            tx.assert_accepted(&entries);
        }
    }
}

#[test]
fn outputs_cannot_be_added_removed_or_reordered() {
    let scene = scene();
    // An extra output paid out of the fee. The witness holds no count that could be corrected to
    // match: the script signs as many outputs as the transaction has.
    scene.refuses(|tx| tx.outputs.push(TransactionOutput::new(FEE / 2, attacker_script())));
    // Splitting the payee output in two.
    scene.refuses(|tx| {
        tx.outputs[PAYEE].value -= KAS;
        tx.outputs.push(TransactionOutput::new(KAS, attacker_script()));
    });
    // Dropping the change output.
    scene.refuses(|tx| {
        tx.outputs.pop();
    });
    scene.refuses(|tx| tx.outputs.swap(PAYEE, CHANGE));

    // The two successors in each other's place. Each still names the input that admits it, so the
    // covenant rules have no objection, and neither has the account: its successor may stand at any
    // output. The controller signed the order, and refuses.
    let tx = scene.changed(|tx| tx.outputs.swap(AT_ACCOUNT, AT_OTS));
    tx.run(&scene.entries, AT_ACCOUNT).unwrap();
    tx.assert_rejected(&scene.entries, AT_OTS);
}

#[test]
fn coins_cannot_be_swapped_added_or_removed() {
    let scene = scene();
    // Another coin of the same account with the same value. The outpoint is what the owner signed.
    let same_value = scene.coin(0x74, 80 * KAS);
    scene.refuses_layout(|raw| raw.extras[0] = same_value.clone());
    // A larger one in its place, with the difference taken out.
    let larger = scene.coin(0x75, 90 * KAS);
    scene.refuses_layout(|raw| {
        raw.extras[0] = larger.clone();
        raw.outputs.push(TransactionOutput::new(10 * KAS, attacker_script()));
    });
    // A third coin added and its value sent away. The witness says nothing about how many inputs
    // were signed: the script signs as many as the transaction has.
    let third = scene.coin(0x76, 40 * KAS);
    let mut raw = scene.raw.clone();
    raw.extras.push(third.clone());
    raw.outputs.push(TransactionOutput::new(40 * KAS, attacker_script()));
    let tx = raw.build(&scene.kit, &scene.signature);
    // The coin's own script has no objection: its account is there.
    tx.run(&raw.entries(), SECOND_COIN + 1).unwrap();
    tx.assert_rejected(&raw.entries(), AT_OTS);
    // A coin left out, and the payment shrunk to fit.
    scene.refuses_layout(|raw| {
        raw.extras.pop();
        raw.outputs[PAYEE].value -= 50 * KAS;
    });
    // The two coins in each other's place.
    scene.refuses_layout(|raw| raw.extras.swap(0, 1));
    // The outpoint index is signed in full width. The value a coin holds is not: the engine's
    // signing hash covers the amount of the controller's own input and of no other
    // (`the_hash_leaves_out_the_amounts_of_the_other_inputs`). An outpoint holds one value, so
    // another value at the same outpoint is no transaction anyone can make.
    scene.refuses_layout(|raw| raw.extras[0].coin.outpoint.index += 1);
    // The same for the account's own output and the controller's, which are signed like any input.
    scene.refuses_layout(|raw| raw.account.coin.outpoint.index += 1);
    scene.refuses_layout(|raw| raw.signer.coin.outpoint.index += 1);
}

#[test]
fn only_the_key_changes_the_accounts_successor() {
    let scene = scene();
    let kit = &scene.kit;
    // Another one-time-signature sigscheme, open and live, on a key chain of somebody else's.
    let elsewhere = open_ots(kit, 0x7b, Chain::new(0x60, 1).head());

    // The account's witness holds no secret, so anyone can write another. One that names another
    // controller, beside the owner's signed spend, does not match the successor the owner signed,
    // and the account refuses it. The controller reads no witness but its own, and the transaction
    // is the one that was signed.
    let mut raw = scene.raw.clone();
    raw.operation = ChangeController(elsewhere.id);
    let tx = raw.build(kit, &scene.signature);
    tx.run(&raw.entries(), AT_OTS).unwrap();
    tx.assert_rejected(&raw.entries(), AT_ACCOUNT);

    // With the successor changed to match, the account is content: it follows whatever the
    // controller beside it approves. The controller refuses, because the owner signed output 0 like
    // every other output. Nobody who holds the signed spend can point the account elsewhere.
    raw.outputs[AT_ACCOUNT].script_public_key =
        Account::try_new(elsewhere.id).unwrap().script_public_key();
    let tx = raw.build(kit, &scene.signature);
    tx.run(&raw.entries(), AT_ACCOUNT).unwrap();
    tx.assert_rejected(&raw.entries(), AT_OTS);

    // The owner's key signs the redirect, and every input passes. This is what an account that
    // names the controller directly allows and an account behind a recovery policy
    // (`kaa-examples-policy-recovery-contract`) does not: there the spend path returns the account
    // only as it was, whoever signs. Here the signature covers output 0 and nothing else has a say,
    // so the key can move the account to another controller.
    // `the_key_points_the_account_at_another_controller` in `tests/spend.rs` follows such a move to
    // its end.
    let tx = raw.owner_signed(kit, scene.chain.key(0));
    tx.assert_accepted(&raw.entries());
}

#[test]
fn the_controllers_successor_cannot_be_changed() {
    let scene = scene();
    let kit = &scene.kit;
    let other = Chain::new(0x60, 2).head();
    let other_script = Ots { public_key: other }.script_public_key(kit).unwrap();

    // Another public key in output 1 while the witness names the signed one. The script rebuilds
    // its successor from the witness and finds another.
    scene.refuses(|tx| tx.outputs[AT_OTS].script_public_key = other_script.clone());
    // The witness changed to match. Now the successor is consistent, and the signature is not: the
    // public key installed is part of what was signed.
    scene.refuses_layout(|raw| {
        raw.next_public_key = other;
        raw.outputs[AT_OTS].script_public_key = other_script.clone();
    });
    // The witness alone changed.
    scene.refuses_layout(|raw| raw.next_public_key = other);
    // The successor is no controller at all.
    scene.refuses(|tx| tx.outputs[AT_OTS].script_public_key = attacker_script());
    let address_script = Address::try_new(scene.account.id).unwrap().script_public_key();
    scene.refuses(|tx| tx.outputs[AT_OTS].script_public_key = address_script);
}

#[test]
fn transaction_metadata_cannot_be_changed() {
    let scene = scene();
    scene.refuses(|tx| tx.lock_time = 1);
    scene.refuses(|tx| tx.inputs[AT_ACCOUNT].sequence = 1);
    scene.refuses(|tx| tx.inputs[AT_OTS].sequence = 1);
    scene.refuses(|tx| tx.inputs[SECOND_COIN].sequence = u64::MAX);
    // The shipped script once pinned these by rules of its own. The engine's signing hash covers
    // them.
    scene.refuses(|tx| tx.payload = vec![1]);
    scene.refuses(|tx| tx.payload = vec![0; 32]);
    scene.refuses(|tx| tx.gas = 1);
    scene.refuses(|tx| tx.subnetwork_id = SubnetworkId::from_byte(3));
    scene.refuses(|tx| tx.version = 2);
}

#[test]
fn covenant_bindings_cannot_be_added_or_removed() {
    let scene = scene();
    let lineages = [(AT_ACCOUNT, scene.account.id), (AT_OTS, scene.signer.id)];
    // The payee output or the change made a second output of the account's lineage or of the
    // controller's. The covenant ID of every output is signed, and zero was signed here.
    for (at, id) in lineages {
        scene.refuses(|tx| tx.outputs[PAYEE].covenant = Some(CovenantBinding::new(at as u16, id)));
        scene.refuses(|tx| tx.outputs[CHANGE].covenant = Some(CovenantBinding::new(at as u16, id)));
    }
    // Each of the two refuses a second output under its ID on its own, also when the owner's key
    // signs the binding.
    for (at, id) in lineages {
        let (tx, entries) = scene.signed_as_changed(|raw| {
            raw.outputs[PAYEE].covenant = Some(CovenantBinding::new(at as u16, id))
        });
        tx.assert_rejected(&entries, at);
    }

    // A binding taken away: a successor left as an ordinary coin with the script it had. The
    // controller signed an ID on that output, and the input the output continued finds no
    // successor. The account's first.
    let tx = scene.changed(|tx| tx.outputs[AT_ACCOUNT].covenant = None);
    tx.assert_rejected(&scene.entries, AT_OTS);
    tx.assert_rejected(&scene.entries, AT_ACCOUNT);
    // Then the controller's own.
    scene.refuses(|tx| tx.outputs[AT_OTS].covenant = None);
}

// What a test needs to craft signatures an honest signer never would: the digits of a challenge,
// the chain values of a key at any digits, and the steps of a chain.

/// The value of chain `chain` after `to` steps, from `word`, its value after `from` steps. A step
/// is keyed BLAKE3 of the public seed and the word, under the key of that chain and step.
fn hash_steps(public_seed: &Word, mut word: Word, chain: usize, from: u8, to: u8) -> Word {
    for step in from..to {
        let key = blake3::derive_key("Kaspa WOTS+C BLAKE3 chain key v1", &[chain as u8, step]);
        let mut hasher = blake3::Hasher::new_keyed(&key);
        hasher.update(public_seed);
        hasher.update(&word);
        word = *hasher.finalize().as_bytes();
    }
    word
}

/// The 52 digits of the challenge a key with `public_seed` signs for `hash` under `counter`.
fn digits(public_seed: &Word, counter: &Word, hash: &Word) -> [u8; Signature::CHAINS] {
    Signature::digits_of(&Signature::challenge(public_seed, hash, counter))
}

/// The chain values a holder of `seed` reveals for `digits` under `public_seed`, whatever their
/// sum. The start of a chain is keyed BLAKE3 of the byte 0x08 and the chain's index under the seed,
/// and its value is the start after as many steps as its digit.
fn values_for(seed: &Word, public_seed: &Word, digits: &[u8; Signature::CHAINS]) -> Vec<u8> {
    let mut values = Vec::new();
    for (chain, digit) in digits.iter().enumerate() {
        let mut hasher = blake3::Hasher::new_keyed(seed);
        hasher.update(&[0x08, chain as u8]);
        let start = *hasher.finalize().as_bytes();
        values.extend_from_slice(&hash_steps(public_seed, start, chain, 0, *digit));
    }
    values
}

/// The engine's canonical push of `data`, for the lengths these tests push: none, or 256 to 65,535
/// bytes.
fn push(data: &[u8]) -> Vec<u8> {
    match data.len() {
        0 => vec![codes::OpFalse],
        length @ 256..=65_535 => {
            [&[codes::OpPushData2][..], &(length as u16).to_le_bytes(), data].concat()
        }
        length => panic!("no push of {length} bytes here"),
    }
}

#[test]
fn a_signature_needs_the_chains_next_key() {
    let scene = scene();
    let m = scene.raw.sighash();
    let refused = |signature: Signature| {
        scene.raw.build(&scene.kit, &signature).assert_rejected(&scene.raw.entries(), AT_OTS);
    };
    // A later key of the same chain, the chain's last key, and a key of another chain. Each signs
    // the very hash the owner signed, and each signature is valid under its own public key. The
    // controller holds the public key of one key and of no other.
    for key in [scene.chain.key(1), scene.chain.key(2), Chain::new(0x90, 1).key(0)] {
        let public_key = key.public_key();
        let signature = key.sign(&m);
        assert!(signature.verify(&public_key, &m));
        assert!(!signature.verify(&scene.signer.state.public_key, &m));
        refused(signature);
    }
    // The right key is the owner's signature.
    assert_eq!(scene.chain.key(0).sign(&m), scene.signature);
    assert!(scene.signature.verify(&scene.signer.state.public_key, &m));
}

#[test]
fn an_altered_signature_is_refused() {
    let scene = scene();
    let refused = |signature: Signature| {
        scene.raw.build(&scene.kit, &signature).assert_rejected(&scene.raw.entries(), AT_OTS);
    };
    // One bit of one chain value, in the first lane, a middle one and the last.
    for lane in [0, 25, 51] {
        let mut signature = scene.signature.clone();
        signature.chain_values[32 * lane] ^= 1;
        refused(signature);
    }
    // Two lanes exchanged.
    let mut signature = scene.signature.clone();
    let (first, second) = signature.chain_values.split_at_mut(32);
    first.swap_with_slice(&mut second[..32]);
    refused(signature);
    // Another counter: the challenge changes, and with it the digits the chain values would have to
    // open.
    let mut signature = scene.signature.clone();
    signature.counter[31] ^= 1;
    refused(signature);
    // Another public seed: every hash of the signature starts with it.
    let mut signature = scene.signature.clone();
    signature.public_seed[0] ^= 1;
    refused(signature);
    // A signature of another length. The library writes no witness with one, so this is the owner's
    // witness with the push of the signature replaced.
    let honest = scene.raw.build(&scene.kit, &scene.signature);
    let script = &honest.inputs[AT_OTS].signature_script;
    let pushed = push(&scene.signature.bytes());
    let at = script.windows(pushed.len()).position(|window| window == pushed).unwrap();
    for length in [Signature::LEN - 1, Signature::LEN + 1, 0] {
        let mut bytes = scene.signature.bytes();
        bytes.resize(length, 0);
        let mut tx = honest.clone();
        tx.inputs[AT_OTS].signature_script =
            [&script[..at], &push(&bytes), &script[at + pushed.len()..]].concat();
        tx.finalize();
        assert!(tx.run(&scene.raw.entries(), AT_OTS).is_err(), "{length} bytes passed");
    }
}

#[test]
fn a_reground_counter_cannot_reuse_the_revealed_chain_values() {
    let scene = scene();
    let honest = scene.raw.sighash();
    let public_seed = scene.signature.public_seed;
    let honest_digits = digits(&public_seed, &scene.signature.counter, &honest);
    assert_eq!(
        scene.signature.chain_values,
        values_for(&scene.chain.seeds[0], &public_seed, &honest_digits)
    );

    // The attacker redirects the payment and searches for a counter that puts the new challenge on
    // the fixed sum. That part is easy.
    let mut raw = scene.raw.clone();
    raw.outputs[PAYEE].script_public_key = attacker_script();
    let forged = raw.sighash();
    let on_target = |digits: &[u8; Signature::CHAINS]| {
        digits.iter().map(|digit| u16::from(*digit)).sum::<u16>() == Signature::TARGET_SUM
    };
    let counter = (0u64..)
        .map(|n| *blake3::hash(&n.to_le_bytes()).as_bytes())
        .find(|counter| on_target(&digits(&public_seed, counter, &forged)))
        .unwrap();
    let wanted = digits(&public_seed, &counter, &forged);

    // Where the new digit is not smaller, hashing the revealed value forward gives the right chain
    // value. Equal sums force at least one digit to be smaller, and that lane needs a preimage the
    // attacker does not have.
    let mut chain_values = Vec::new();
    let mut stuck = 0;
    for lane in 0..Signature::CHAINS {
        let revealed: Word =
            scene.signature.chain_values[32 * lane..32 * lane + 32].try_into().unwrap();
        if wanted[lane] >= honest_digits[lane] {
            let value = hash_steps(&public_seed, revealed, lane, honest_digits[lane], wanted[lane]);
            chain_values.extend_from_slice(&value);
        } else {
            stuck += 1;
            chain_values.extend_from_slice(&revealed);
        }
    }
    assert!(stuck > 0);
    let forgery = Signature { chain_values, counter, ..scene.signature.clone() };
    raw.build(&scene.kit, &forgery).assert_rejected(&raw.entries(), AT_OTS);

    // With the secret, the same counter does verify. The forgery failed for want of those preimages
    // and for no other reason.
    let chain_values = values_for(&scene.chain.seeds[0], &public_seed, &wanted);
    let signed = Signature { chain_values, counter, ..scene.signature.clone() };
    raw.build(&scene.kit, &signed).assert_accepted(&raw.entries());
}

#[test]
fn nothing_can_be_appended_to_the_signed_transaction() {
    let scene = scene();
    // The controller's witness holds the next public key and the signature. It holds no count of
    // what was signed: the script signs as many inputs and outputs as the transaction has, so there
    // is no part of a transaction after the signed part.
    //
    // A stranger appends a key-locked coin and takes it back less a fee. The coin asks nothing of
    // the account, and its own signature is good. The controller refuses: nobody signed that input
    // or that output.
    let coin = Extra::ordinary(Coin::ordinary(0xa1, KAS));
    let mut raw = scene.raw.clone();
    raw.extras.push(coin.clone());
    raw.outputs.push(TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary()));
    let tx = raw.build(&scene.kit, &scene.signature);
    tx.run(&raw.entries(), SECOND_COIN + 1).unwrap();
    tx.assert_rejected(&raw.entries(), AT_OTS);
    // The coin alone, all of it added to the fee.
    scene.refuses_layout(|raw| raw.extras.push(coin.clone()));
    // The output alone, paid out of the fee.
    scene.refuses_layout(|raw| {
        raw.outputs.push(TransactionOutput::new(FEE / 2, ScriptPublicKey::ordinary()))
    });
}

/// Exchange inputs `a` and `b` of a transaction, with their spent entries, and let every output
/// keep naming the input that admits it.
fn exchanged(scene: &Scene, a: usize, b: usize) -> (Transaction, Vec<UtxoEntry>) {
    let mut tx = scene.tx.clone();
    tx.inputs.swap(a, b);
    for output in &mut tx.outputs {
        if let Some(binding) = &mut output.covenant {
            let index = usize::from(binding.authorizing_input);
            binding.authorizing_input = if index == a {
                b as u16
            } else if index == b {
                a as u16
            } else {
                index as u16
            };
        }
    }
    tx.finalize();
    let mut entries = scene.entries.clone();
    entries.swap(a, b);
    (tx, entries)
}

/// `tx` with the controller's witness at input `at` replaced by one in which the owner's key signs
/// the transaction as it stands, as a careless or coerced owner might. The witness starts with the
/// reference to input 0.
fn signed_as_it_stands(
    scene: &Scene,
    tx: &Transaction,
    entries: &[UtxoEntry],
    at: usize,
) -> Transaction {
    let signature = scene.chain.key(0).sign(&sighash(tx, entries, at));
    let mut tx = tx.clone();
    put_witness(
        &scene.kit,
        &mut tx,
        at,
        AT_ACCOUNT,
        &scene.signer.state,
        scene.raw.next_public_key,
        &signature,
    );
    tx
}

#[test]
fn the_account_and_its_controller_stand_where_the_key_signed_them() {
    let scene = scene();
    // The account and its controller in each other's place. Both refuse. The account at input 1
    // asks the controller it names, whose witness starts with the reference to input 0. The
    // controller signed another order of the inputs.
    let (tx, entries) = exchanged(&scene, AT_ACCOUNT, AT_OTS);
    tx.assert_rejected(&entries, AT_ACCOUNT);
    tx.assert_rejected(&entries, AT_OTS);

    // The account behind the coins, as the last input. The controller's witness still starts with
    // the reference to input 0, and the account refuses. The controller signed another order.
    let (tx, entries) = exchanged(&scene, AT_ACCOUNT, SECOND_COIN);
    tx.assert_rejected(&entries, SECOND_COIN);
    tx.assert_rejected(&entries, AT_OTS);

    // The controller behind a coin. The account finds it there by its covenant ID, with the
    // reference to input 0, and passes: no rule keeps the two side by side. The controller signed
    // another order, and refuses alone.
    let (tx, entries) = exchanged(&scene, AT_OTS, FIRST_COIN);
    assert_rejected_only_at(&tx, &entries, FIRST_COIN);
    // The owner's key signs that order, and every input passes. The controller's script lets it
    // stand at any input, its successor, still output 1, is bound to it, and the signature covers
    // where every input and every output stands.
    let signed = signed_as_it_stands(&scene, &tx, &entries, FIRST_COIN);
    signed.assert_accepted(&entries);

    // The same signing of the transaction as the owner built it gives the owner's signature back.
    assert_eq!(
        signed_as_it_stands(&scene, &scene.tx, &scene.entries, AT_OTS).inputs[AT_OTS]
            .signature_script,
        scene.tx.inputs[AT_OTS].signature_script
    );
}

#[test]
fn the_controllers_successor_stands_where_the_key_signed_it() {
    let scene = scene();
    // The controller's successor behind the payee or the change. It still names input 1 as the
    // input that admits it. The key signed another order, and the controller refuses.
    scene.refuses(|tx| tx.outputs.swap(AT_OTS, PAYEE));
    scene.refuses(|tx| tx.outputs.swap(AT_OTS, CHANGE));
    // The owner's key signs that order. Every input passes: the controller's successor is the
    // output bound to it, wherever it stands, and the signature covers where it stands. The library
    // finds it there.
    let (tx, entries) = scene.signed_as_changed(|raw| raw.outputs.swap(AT_OTS, PAYEE));
    tx.assert_accepted(&entries);
    let next = Ots { public_key: scene.raw.next_public_key };
    assert_eq!(scene.signer.successor(&next, &tx).unwrap().coin.outpoint.index as usize, PAYEE);
}

#[test]
fn the_account_cannot_be_left_out() {
    let scene = scene();
    // Without the account the controller is input 0 and its successor output 0. Its script allows
    // that place. It refuses because of what was signed: a transaction that began with another
    // input. No coin follows a controller.
    let mut tx = scene.tx.clone();
    tx.inputs.remove(AT_ACCOUNT);
    tx.outputs.remove(AT_ACCOUNT);
    for output in &mut tx.outputs {
        if let Some(binding) = &mut output.covenant {
            binding.authorizing_input -= 1;
        }
    }
    tx.finalize();
    let entries = scene.entries[1..].to_vec();
    // The controller and the two coins.
    assert_eq!(entries.len(), 3);
    for index in 0..entries.len() {
        tx.assert_rejected(&entries, index);
    }

    // The owner's key signs this transaction as it stands. Then the controller passes: its script
    // has no rule that keeps it from input 0, and none that asks for an account. It moves nothing
    // of the account that way: the coins still refuse, because no input carries their account's ID.
    let tx = signed_as_it_stands(&scene, &tx, &entries, 0);
    tx.run(&entries, 0).unwrap();
    for index in 1..entries.len() {
        tx.assert_rejected(&entries, index);
    }

    // With an ordinary coin for the fee in place of the coins, every input passes. That is a whole
    // transaction with no account in it. It moves nothing of any account and uses up a key of the
    // chain.
    let inputs = [
        Extra { coin: scene.signer.coin.clone(), signature_script: vec![] },
        Extra::ordinary(Coin::ordinary(0xe7, KAS)),
    ];
    let moved_on =
        Ots { public_key: scene.raw.next_public_key }.script_public_key(&scene.kit).unwrap();
    let outputs = [
        TransactionOutput::with_covenant(
            scene.signer.coin.utxo.amount,
            moved_on,
            Some(CovenantBinding::new(0, scene.signer.id)),
        ),
        TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary()),
    ];
    let (tx, entries) = raw(&inputs, &outputs);
    let tx = signed_as_it_stands(&scene, &tx, &entries, 0);
    assert_eq!(entries.len(), 2);
    tx.assert_accepted(&entries);
}

/// The scene's spend with `front` at input 0 in place of the account and `first` as output 0, with
/// `signature` in the controller's witness.
fn with_front(
    scene: &Scene,
    front: Extra,
    first: TransactionOutput,
    signature: &Signature,
) -> (Transaction, Vec<UtxoEntry>) {
    let mut inputs =
        vec![front, Extra { coin: scene.signer.coin.clone(), signature_script: vec![] }];
    inputs.extend(scene.raw.extras.iter().cloned());
    let mut outputs = scene.raw.outputs.clone();
    outputs[AT_ACCOUNT] = first;
    let (mut tx, entries) = raw(&inputs, &outputs);
    put_witness(
        &scene.kit,
        &mut tx,
        AT_OTS,
        AT_ACCOUNT,
        &scene.signer.state,
        scene.raw.next_public_key,
        signature,
    );
    (tx, entries)
}

#[test]
fn an_ordinary_coin_cannot_stand_in_for_the_account() {
    let scene = scene();
    let coin = Coin::ordinary(0x7c, RESERVE);
    let first = TransactionOutput::new(RESERVE, ScriptPublicKey::ordinary());

    // With the owner's signature for the real spend.
    let (tx, entries) =
        with_front(&scene, Extra::ordinary(coin.clone()), first.clone(), &scene.signature);
    tx.assert_rejected(&entries, AT_OTS);
    // The coins refuse as well: no input carries their account's ID.
    tx.assert_rejected(&entries, FIRST_COIN);
    tx.assert_rejected(&entries, SECOND_COIN);

    // The owner's key signs this very layout, with the coin's outpoint as input 0. The controller
    // verifies a signature over the transaction and asks for no account, so it passes. The coins
    // still refuse, and with them the transaction: nothing of the account moves without it.
    let mut read = scene.raw.clone();
    read.account = Live { id: Hash::default(), coin: coin.clone(), state: scene.account.state };
    read.outputs[AT_ACCOUNT] = first.clone();
    let signature = scene.chain.key(0).sign(&read.sighash());
    let (tx, entries) = with_front(&scene, Extra::ordinary(coin), first, &signature);
    tx.run(&entries, AT_OTS).unwrap();
    tx.assert_rejected(&entries, FIRST_COIN);
    tx.assert_rejected(&entries, SECOND_COIN);
}

#[test]
fn a_copy_of_the_controller_outside_every_covenant_is_not_spent() {
    // Anyone can pay to a controller's script in an output that belongs to no covenant. Such a copy
    // is never spent: the script asks for the one output bound to its input, and the engine counts
    // an output for an input only where the input carries the output's covenant ID already. The
    // owner signs here, to give the copy every chance.
    //
    // The account at input 0 refuses as well: it asks for an input that carries the ID it names,
    // and the copy carries none. That is no cover for the rule. A copy need not stand behind an
    // account, and then only the copy's own script refuses.
    let kit = kit();
    let chain = Chain::new(0x10, 3);
    let (account, mut signer) = open_account(&kit, 0x71, chain.head());
    let coin = kit.deposit(account.id, 0x72, 10 * KAS);
    signer.coin.utxo.covenant_id = None;
    signer.id = Hash::default();
    let mut layout = Raw::honest(
        &kit,
        &spend(&account, &signer, chain.after(0), vec![coin], vec![pay(10 * KAS - FEE)]),
    );
    layout.outputs[AT_OTS].covenant = None;
    let tx = layout.owner_signed(&kit, chain.key(0));
    tx.assert_rejected(&layout.entries(), AT_OTS);
    tx.assert_rejected(&layout.entries(), AT_ACCOUNT);

    // The copy's successor bound to the copy's input after all, which opens a covenant of its own.
    // That is no successor the script finds either: the copy carried no ID.
    let mut opening = layout.clone();
    let outputs = [(AT_OTS as u32, &opening.outputs[AT_OTS])];
    let id = covenant_id(signer.coin.outpoint, outputs.into_iter());
    opening.outputs[AT_OTS].covenant = Some(CovenantBinding::new(AT_OTS as u16, id));
    let tx = opening.owner_signed(&kit, chain.key(0));
    tx.assert_rejected(&opening.entries(), AT_OTS);
}

#[test]
fn a_coin_at_an_address_follows_only_its_own_account_even_when_the_owner_signs() {
    let scene = scene();
    let kit = &scene.kit;
    // A second account that names the same controller. Nothing in a script forbids it: an account
    // names whatever its opener chose.
    let second = kit.open_account(0x7d, scene.signer.id);
    let front = Extra {
        coin: second.coin.clone(),
        signature_script: second.state.signature_script(Keep).to_vec(),
    };
    let first = TransactionOutput::with_covenant(
        RESERVE,
        second.state.script_public_key(),
        Some(CovenantBinding::new(AT_ACCOUNT as u16, second.id)),
    );

    // The owner's signature for the first account's spend, with the second account in front. The
    // controller did not sign that.
    let (tx, entries) = with_front(&scene, front.clone(), first.clone(), &scene.signature);
    tx.assert_rejected(&entries, AT_OTS);

    // The owner's key signs it. The controller verifies a signature and knows nothing of the
    // account's address, so it passes. So does the second account, which finds the controller it
    // names, with the reference to that account. The first account's coins do not: their account is
    // not in the transaction.
    let mut read = scene.raw.clone();
    read.account = second.clone();
    read.outputs[AT_ACCOUNT] = first.clone();
    let signature = scene.chain.key(0).sign(&read.sighash());
    let (tx, entries) = with_front(&scene, front, first, &signature);
    tx.run(&entries, AT_ACCOUNT).unwrap();
    tx.run(&entries, AT_OTS).unwrap();
    tx.assert_rejected(&entries, FIRST_COIN);
    tx.assert_rejected(&entries, SECOND_COIN);
}

#[test]
fn fields_outside_the_signing_hash_are_documented_not_protected() {
    // The engine's signing hash leaves out an input's compute budget and the storage-mass
    // commitment at this transaction version, and the script reads neither. A relayer can change
    // them without invalidating the owner's witness. Neither moves value, and the node checks both
    // on its own.
    let scene = scene();
    let mut tx = scene.tx.clone();
    for index in [AT_ACCOUNT, AT_OTS] {
        let input = tx.inputs[index].clone();
        tx.inputs[index] = TransactionInput::new_with_compute_budget(
            input.previous_outpoint,
            input.signature_script,
            input.sequence,
            500,
        );
    }
    tx.set_storage_mass(123_456);
    tx.finalize();
    tx.assert_accepted(&scene.entries);
    let _ = Coin::from_output(&tx, 0).unwrap();
}

// ---------------------------------------------------------------------------
// The signing hash
// ---------------------------------------------------------------------------

/// The signed transaction with the payee redirected and the owner's one signature kept.
fn redirected(scene: &Scene) -> Transaction {
    scene.changed(|tx| tx.outputs[PAYEE].script_public_key = attacker_script())
}

#[test]
fn a_redirected_payee_with_the_original_witness_is_refused() {
    // The script takes the hash of the transaction it runs in, and the owner's signature is over
    // the hash of the transaction the owner signed.
    let scene = scene();
    let tx = redirected(&scene);
    assert_ne!(sighash(&tx, &scene.entries, AT_OTS), scene.raw.sighash());
    assert_rejected_only_at(&tx, &scene.entries, AT_OTS);
}

#[test]
fn a_signature_over_the_hash_of_a_weaker_type_is_refused() {
    // The engine's signing hash with hash type "none" leaves the outputs out. A signature by the
    // owner's key over that hash is refused: the script asks the engine for the hash under "all",
    // and a witness holds no hash type.
    let scene = scene();
    let reused = SigHashReusedValuesUnsync::new();
    let none = calc_schnorr_signature_hash(
        &PopulatedTransaction::new(&scene.tx, scene.entries.clone()),
        AT_OTS,
        SIG_HASH_NONE,
        &reused,
    )
    .as_bytes();
    let all = calc_schnorr_signature_hash(
        &PopulatedTransaction::new(&scene.tx, scene.entries.clone()),
        AT_OTS,
        SIG_HASH_ALL,
        &reused,
    )
    .as_bytes();
    assert_eq!(all, scene.raw.sighash());
    assert_ne!(none, all);
    let signature = scene.chain.key(0).sign(&none);
    let tx = scene.raw.build(&scene.kit, &signature);
    assert_rejected_only_at(&tx, &scene.entries, AT_OTS);
}

#[test]
fn the_hash_leaves_out_the_amounts_of_the_other_inputs() {
    // The engine's signing hash covers the amount of the input it is made for and of no other. A
    // wallet told a wrong amount for a coin computes the same `m`, and the owner's signature
    // passes. Every output is signed, so what a wrong amount changes is the fee the owner thinks
    // the transaction pays.
    let scene = scene();
    let mut told = scene.entries.clone();
    told[FIRST_COIN].amount += KAS;
    assert_eq!(sighash(&scene.tx, &told, AT_OTS), scene.raw.sighash());
    scene.tx.run(&told, AT_OTS).unwrap();
    scene.tx.assert_accepted(&scene.entries);
    // The controller's own amount is covered.
    let mut own = scene.entries.clone();
    own[AT_OTS].amount += KAS;
    assert_ne!(sighash(&scene.tx, &own, AT_OTS), scene.raw.sighash());
}

/// Where things sit in the spend of [`scene`]: the account, the controller it names and two coins,
/// then the two successors, the payee and the change.
const FIRST_COIN: usize = FIRST_FREE;
const SECOND_COIN: usize = FIRST_FREE + 1;
const PAYEE: usize = FIRST_FREE;
const CHANGE: usize = FIRST_FREE + 1;
