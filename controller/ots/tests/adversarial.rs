//! Somebody holds one valid signed spend and tries to bend it.
//!
//! Each test starts from a transaction the owner really signed and changes
//! one thing while keeping the owner's witness. The one-time-signature
//! controller must refuse every variant: with the witness as it is, and
//! with a fresh helper signature over the changed transaction, beside the
//! signed `m` or with the new hash as `m`. Where the account has a rule of
//! its own against the change, the test names that input as well. Where
//! the owner's key signs the altered layout itself, the test says so, and
//! says what still refuses then and what does not.
//!
//! The account names the controller directly: the account is input 0, the
//! controller stands right after it at input 1, and nothing stands between
//! them. So the key decides everything the account does, its successor
//! included. What a
//! controller between the two adds is tested where such a controller
//! lives, for example in `kaa-controller-recoverable`.
//!
//! Inputs are run in Rusty Kaspa's script engine. Nothing is submitted
//! anywhere, and every key here is a public test value. One-time keys sign
//! raw, with no journal.

mod common;

use common::*;
use kaa_controller_ots::{
    Account, AccountState, Coin, Controller, Kit, OtsController, OtsState, Signature, SpendMessage, Word, message::helper_signature,
};
use kaspa_consensus_core::{
    Hash,
    hashing::{
        sighash::{SigHashReusedValuesUnsync, calc_schnorr_signature_hash},
        sighash_type::{SIG_HASH_ALL, SIG_HASH_NONE},
    },
    subnets::SubnetworkId,
    tx::{CovenantBinding, PopulatedTransaction, ScriptPublicKey, Transaction, TransactionInput, TransactionOutput, UtxoEntry},
};
use kaspa_txscript_errors::TxScriptError;

/// Where things sit in the spend of [`scene`]: the account, the controller
/// it names and two assets, then the two successors, the payee and the
/// change.
const FIRST_ASSET: usize = FIRST_FREE;
const SECOND_ASSET: usize = FIRST_FREE + 1;
const PAYEE: usize = FIRST_FREE;
const CHANGE: usize = FIRST_FREE + 1;

struct Scene {
    kit: Kit<'static>,
    chain: Chain,
    account: Account,
    signer: OtsController,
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
    let assets = vec![deposit(&kit, account.id, 0x72, 80 * KAS), deposit(&kit, account.id, 0x73, 50 * KAS)];
    let outputs = vec![pay(100 * KAS), change(&kit, account.id, 30 * KAS - FEE)];
    let plan = spend(&account, &signer, chain.after(0), assets, outputs);
    let raw = Raw::honest(&kit, &plan);
    let signature = chain.key(0).sign_v2(&raw.message());
    let tx = raw.build(&kit, &signature);
    let entries = raw.entries();
    assert_accepted(&tx, &entries);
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

    /// Apply `change` to the signed transaction and expect the controller
    /// to refuse it. When the change reaches the engine's signing hash,
    /// expect the same with a fresh helper signature over the new hash,
    /// beside the signed `m` and with the new hash as `m`.
    fn refuses(&self, change: impl FnOnce(&mut Transaction)) {
        let tx = self.changed(change);
        assert_rejected(&tx, &self.entries, AT_OTS_CONTROLLER);
        let (signed, new) = (self.raw.sighash(), sighash(&tx, &self.entries, AT_OTS_CONTROLLER));
        if new == signed {
            return;
        }
        for m in [signed, new] {
            let mut fresh = tx.clone();
            fresh.inputs[AT_OTS_CONTROLLER].signature_script = OtsController::unlock_with_helper(
                &self.kit,
                &self.signer.state,
                AT_ACCOUNT,
                self.raw.previous,
                &self.signature,
                m,
                &helper_signature(&new),
            )
            .unwrap();
            fresh.finalize();
            assert_rejected(&fresh, &self.entries, AT_OTS_CONTROLLER);
        }
    }

    /// Rebuild with a changed layout but the owner's one signature, and
    /// expect the controller to refuse it.
    fn refuses_layout(&self, change: impl FnOnce(&mut Raw)) {
        let mut raw = self.raw.clone();
        change(&mut raw);
        assert_rejected(&raw.build(&self.kit, &self.signature), &raw.entries(), AT_OTS_CONTROLLER);
    }

    /// A changed layout that the owner's key signs as it is, as a careless
    /// or coerced owner might: the transaction and what it spends.
    fn signed_as_changed(&self, change: impl FnOnce(&mut Raw)) -> (Transaction, Vec<UtxoEntry>) {
        let mut raw = self.raw.clone();
        change(&mut raw);
        (raw.owner_signed(&self.kit, self.chain.key(0)), raw.entries())
    }

    /// A changed layout that the owner's key signs as it is. The
    /// controller's rules alone must refuse it.
    fn refuses_even_signed(&self, change: impl FnOnce(&mut Raw)) {
        let (tx, entries) = self.signed_as_changed(change);
        assert_rejected(&tx, &entries, AT_OTS_CONTROLLER);
    }

    /// A further asset of the account, with its witness.
    fn asset(&self, tag: u8, value: u64) -> Extra {
        Extra::asset(&self.kit, self.account.id, deposit(&self.kit, self.account.id, tag, value))
    }
}

fn attacker_script() -> ScriptPublicKey {
    other_script()
}

#[test]
fn the_transaction_the_owner_signed_passes() {
    let scene = scene();
    for index in 0..scene.entries.len() {
        run(&scene.tx, &scene.entries, index).unwrap();
    }
    // The hand-built transaction the other tests bend is the one the
    // library assembles: the same witnesses and the same outputs.
    let plan = spend(
        &scene.account,
        &scene.signer,
        scene.chain.after(0),
        scene.raw.extras.iter().map(|extra| extra.coin.clone()).collect(),
        vec![pay(100 * KAS), change(&scene.kit, scene.account.id, 30 * KAS - FEE)],
    );
    assert_eq!(plan.message(&scene.kit).unwrap().bytes().unwrap().to_vec(), scene.raw.message());
    let assembled = plan.prove(&scene.kit, &scene.signature).unwrap();
    assert_eq!(assembled.outputs, scene.tx.outputs);
    for index in 0..scene.entries.len() {
        assert_eq!(assembled.inputs[index].signature_script, scene.tx.inputs[index].signature_script, "input {index}");
        assert_eq!(assembled.inputs[index].previous_outpoint, scene.tx.inputs[index].previous_outpoint);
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
    let foreign = scene.kit.asset_script(other.id).unwrap();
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
    // Each of the two also refuses on its own to give anything up, or to
    // take anything in.
    for successor in [AT_ACCOUNT, AT_OTS_CONTROLLER] {
        for (kept, paid) in [(RESERVE - KAS, 100 * KAS + KAS), (RESERVE + KAS, 100 * KAS - KAS)] {
            let tx = scene.changed(|tx| {
                tx.outputs[successor].value = kept;
                tx.outputs[PAYEE].value = paid;
            });
            assert_rejected(&tx, &scene.entries, AT_OTS_CONTROLLER);
            assert_rejected(&tx, &scene.entries, successor);
            // The owner's key signs the shifted values. The output whose
            // value moved still refuses.
            let (tx, entries) = scene.signed_as_changed(|raw| {
                raw.outputs[successor].value = kept;
                raw.outputs[PAYEE].value = paid;
            });
            assert_rejected(&tx, &entries, successor);
        }
    }
}

#[test]
fn outputs_cannot_be_added_removed_or_reordered() {
    let scene = scene();
    // An extra output paid out of the fee. The witness holds no count that
    // could be corrected to match: the script signs as many outputs as the
    // transaction has.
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

    // The two successors in each other's place. Each still names the input
    // that admits it, so the covenant rules have no objection. The scripts
    // have. The account's successor is output 0, the controller's stands
    // at the index the controller is spent at, and the controller signed
    // the order. Both refuse.
    let tx = scene.changed(|tx| tx.outputs.swap(AT_ACCOUNT, AT_OTS_CONTROLLER));
    assert_rejected(&tx, &scene.entries, AT_ACCOUNT);
    assert_rejected(&tx, &scene.entries, AT_OTS_CONTROLLER);
}

#[test]
fn assets_cannot_be_swapped_added_or_removed() {
    let scene = scene();
    // Another asset of the same account with the same value. The outpoint
    // is what the owner signed.
    let same_value = scene.asset(0x74, 80 * KAS);
    scene.refuses_layout(|raw| raw.extras[0] = same_value.clone());
    // A larger one in its place, with the difference taken out.
    let larger = scene.asset(0x75, 90 * KAS);
    scene.refuses_layout(|raw| {
        raw.extras[0] = larger.clone();
        raw.outputs.push(TransactionOutput::new(10 * KAS, attacker_script()));
    });
    // A third asset added and its value sent away. The witness says
    // nothing about how many inputs were signed: the script signs as many
    // as the transaction has.
    let third = scene.asset(0x76, 40 * KAS);
    let mut raw = scene.raw.clone();
    raw.extras.push(third.clone());
    raw.outputs.push(TransactionOutput::new(40 * KAS, attacker_script()));
    let tx = raw.build(&scene.kit, &scene.signature);
    // The asset's own script has no objection: its account is there.
    run(&tx, &raw.entries(), SECOND_ASSET + 1).unwrap();
    assert_rejected(&tx, &raw.entries(), AT_OTS_CONTROLLER);
    // An asset left out, and the payment shrunk to fit.
    scene.refuses_layout(|raw| {
        raw.extras.pop();
        raw.outputs[PAYEE].value -= 50 * KAS;
    });
    // The two assets in each other's place.
    scene.refuses_layout(|raw| raw.extras.swap(0, 1));
    // The outpoint index is signed in full width. The value an asset holds
    // is not: the engine's signing hash covers the amount of the
    // controller's own input and of no other
    // (`the_hash_leaves_out_the_amounts_of_the_other_inputs`). An outpoint
    // holds one value, so another value at the same outpoint is no
    // transaction anyone can make.
    scene.refuses_layout(|raw| raw.extras[0].coin.outpoint.index += 1);
    // The same for the account's own output and the controller's, which
    // are signed like any input.
    scene.refuses_layout(|raw| raw.account.coin.outpoint.index += 1);
    scene.refuses_layout(|raw| raw.signer.coin.outpoint.index += 1);
}

#[test]
fn only_the_key_changes_the_accounts_successor() {
    let scene = scene();
    let kit = &scene.kit;
    // Another one-time-signature controller, open and live, on a key chain
    // of somebody else's.
    let elsewhere = open_ots_controller(kit, 0x7b, Chain::new(0x60, 1).head());

    // The account's witness holds no secret, so anyone can write another.
    // One that names another controller, beside the owner's signed spend,
    // does not match the successor the owner signed, and the account
    // refuses it. The controller reads no witness but its own, and the
    // transaction is the one that was signed.
    let mut raw = scene.raw.clone();
    raw.next_controller = elsewhere.id.as_bytes();
    let tx = raw.build(kit, &scene.signature);
    run(&tx, &raw.entries(), AT_OTS_CONTROLLER).unwrap();
    assert_rejected(&tx, &raw.entries(), AT_ACCOUNT);

    // With the successor changed to match, the account is content: it
    // follows whatever the controller beside it approves. The controller
    // refuses, because the owner signed output 0 like every other output.
    // Nobody who holds the signed spend can point the account elsewhere.
    raw.outputs[AT_ACCOUNT].script_public_key = Account::script(kit, &AccountState::naming(elsewhere.id)).unwrap();
    let tx = raw.build(kit, &scene.signature);
    run(&tx, &raw.entries(), AT_ACCOUNT).unwrap();
    assert_rejected(&tx, &raw.entries(), AT_OTS_CONTROLLER);

    // The owner's key signs the redirect, and every input passes. This is
    // what an account that names the controller directly allows and an
    // account behind a recoverable controller (`kaa-controller-recoverable`)
    // does not: there the spend path returns the account only as it was,
    // whoever signs. Here the signature covers output 0 and nothing else
    // has a say, so the key can move the account to another controller.
    // `the_key_points_the_account_at_another_controller` in `tests/spend.rs`
    // follows such a move to its end.
    let tx = raw.owner_signed(kit, scene.chain.key(0));
    assert_accepted(&tx, &raw.entries());
}

#[test]
fn the_controllers_successor_cannot_be_changed() {
    let scene = scene();
    let kit = &scene.kit;
    let other = Chain::new(0x60, 2).head();
    let other_script = OtsController::script(kit, &OtsState { guard: other }).unwrap();

    // Another guard in output 1 while the witness names the signed one.
    // The script rebuilds its successor from the witness and finds another.
    scene.refuses(|tx| tx.outputs[AT_OTS_CONTROLLER].script_public_key = other_script.clone());
    // The witness changed to match. Now the successor is consistent, and
    // the signature is not: the guard installed is part of what was signed.
    scene.refuses_layout(|raw| {
        raw.previous = other;
        raw.outputs[AT_OTS_CONTROLLER].script_public_key = other_script.clone();
    });
    // The witness alone changed.
    scene.refuses_layout(|raw| raw.previous = other);
    // The successor is no controller at all.
    scene.refuses(|tx| tx.outputs[AT_OTS_CONTROLLER].script_public_key = attacker_script());
    let asset_script = kit.asset_script(scene.account.id).unwrap();
    scene.refuses(|tx| tx.outputs[AT_OTS_CONTROLLER].script_public_key = asset_script);
}

#[test]
fn transaction_metadata_cannot_be_changed() {
    let scene = scene();
    scene.refuses(|tx| tx.lock_time = 1);
    scene.refuses(|tx| tx.inputs[AT_ACCOUNT].sequence = 1);
    scene.refuses(|tx| tx.inputs[AT_OTS_CONTROLLER].sequence = 1);
    scene.refuses(|tx| tx.inputs[SECOND_ASSET].sequence = u64::MAX);
    // The shipped script once pinned these by rules of its own. The
    // engine's signing hash covers them.
    scene.refuses(|tx| tx.payload = vec![1]);
    scene.refuses(|tx| tx.payload = vec![0; 32]);
    scene.refuses(|tx| tx.gas = 1);
    scene.refuses(|tx| tx.subnetwork_id = SubnetworkId::from_byte(3));
    scene.refuses(|tx| tx.version = 2);
}

#[test]
fn covenant_bindings_cannot_be_added_or_removed() {
    let scene = scene();
    let lineages = [(AT_ACCOUNT, scene.account.id), (AT_OTS_CONTROLLER, scene.signer.id)];
    // The payee output or the change made a second output of the account's
    // lineage or of the controller's. The covenant ID of every output is
    // signed, and zero was signed here.
    for (at, id) in lineages {
        scene.refuses(|tx| tx.outputs[PAYEE].covenant = Some(CovenantBinding::new(at as u16, id)));
        scene.refuses(|tx| tx.outputs[CHANGE].covenant = Some(CovenantBinding::new(at as u16, id)));
    }
    // Each of the two refuses a second output under its ID on its own,
    // also when the owner's key signs the binding.
    for (at, id) in lineages {
        let (tx, entries) = scene.signed_as_changed(|raw| raw.outputs[PAYEE].covenant = Some(CovenantBinding::new(at as u16, id)));
        assert_rejected(&tx, &entries, at);
    }

    // A binding taken away: a successor left as an ordinary coin with the
    // script it had. The controller signed an ID on that output, and the
    // input the output continued finds no successor. The account's first.
    let tx = scene.changed(|tx| tx.outputs[AT_ACCOUNT].covenant = None);
    assert_rejected(&tx, &scene.entries, AT_OTS_CONTROLLER);
    assert_rejected(&tx, &scene.entries, AT_ACCOUNT);
    // Then the controller's own.
    scene.refuses(|tx| tx.outputs[AT_OTS_CONTROLLER].covenant = None);
}

// The KOC key derivation, repeated here so that a test can craft proofs an
// honest signer never would. See kaspa-ots-chain/docs/cryptography.md.

fn chain_start(seed: &Word, index: u8) -> Word {
    let mut hasher = blake3::Hasher::new_keyed(seed);
    hasher.update(b"KOC1/start");
    hasher.update(&[index]);
    *hasher.finalize().as_bytes()
}

fn hash_steps(mut word: Word, steps: u8) -> Word {
    for _ in 0..steps {
        word = *blake3::hash(&word).as_bytes();
    }
    word
}

/// The 64 base-16 digits of the message digest for `salt` and `message`.
fn digits(salt: &Word, message: &[u8]) -> [u8; 64] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"KOC2/msg");
    hasher.update(salt);
    hasher.update(message);
    let digest = hasher.finalize();
    let mut digits = [0; 64];
    for (byte, pair) in digest.as_bytes().iter().zip(digits.as_chunks_mut::<2>().0) {
        pair[0] = byte >> 4;
        pair[1] = byte & 15;
    }
    digits
}

/// The proof words a holder of `seed` reveals for `digits`, whatever their sum.
fn proof_for(seed: &Word, digits: &[u8; 64]) -> Vec<u8> {
    let mut proof = Vec::with_capacity(2048);
    for (index, digit) in digits.iter().enumerate() {
        proof.extend_from_slice(&hash_steps(chain_start(seed, index as u8), *digit));
    }
    proof
}

#[test]
fn a_signature_needs_the_chains_next_key() {
    let scene = scene();
    let message = scene.raw.message();
    let refused = |signature: Signature| {
        assert_rejected(&scene.raw.build(&scene.kit, &signature), &scene.raw.entries(), AT_OTS_CONTROLLER);
    };
    // A later key of the same chain, the chain's last key, and a key of
    // another chain. Each signs the very message the owner signed. The
    // guard commits to one key and to no other.
    refused(scene.chain.key(1).sign_v2(&message));
    refused(scene.chain.key(2).sign_v2(&message));
    refused(Chain::new(0x90, 1).key(0).sign_v2(&message));
    // The right key under upstream's other message domain.
    refused(scene.chain.key(0).sign(&message));
    // The right key in the right domain is the owner's signature.
    assert_eq!(scene.chain.key(0).sign_v2(&message), scene.signature);
}

#[test]
fn an_altered_proof_or_salt_is_refused() {
    let scene = scene();
    let refused = |signature: Signature| {
        assert_rejected(&scene.raw.build(&scene.kit, &signature), &scene.raw.entries(), AT_OTS_CONTROLLER);
    };
    // One bit of one chain value, in the first lane, a middle one and the last.
    for lane in [0, 31, 63] {
        let mut signature = scene.signature.clone();
        signature.proof[32 * lane] ^= 1;
        refused(signature);
    }
    // Two lanes exchanged.
    let mut signature = scene.signature.clone();
    let (first, second) = signature.proof.split_at_mut(32);
    first.swap_with_slice(&mut second[..32]);
    refused(signature);
    // Another salt: the digest changes, and with it the digits the proof
    // would have to open.
    let mut signature = scene.signature.clone();
    signature.salt[0] ^= 1;
    refused(signature);
    // A proof of another length.
    for length in [2047, 2049, 0] {
        let mut signature = scene.signature.clone();
        signature.proof.resize(length, 0);
        let tx = scene.raw.build(&scene.kit, &signature);
        assert!(run(&tx, &scene.raw.entries(), AT_OTS_CONTROLLER).is_err(), "a proof of {length} bytes passed");
    }
}

#[test]
fn a_reground_salt_cannot_reuse_the_revealed_chain_values() {
    let scene = scene();
    let honest = scene.raw.message();
    let honest_digits = digits(&scene.signature.salt, &honest);
    assert_eq!(scene.signature.proof, proof_for(&scene.chain.seeds[0], &honest_digits));

    // The attacker redirects the payment and searches for a salt that puts
    // the new digest on the fixed sum. That part is easy.
    let mut raw = scene.raw.clone();
    raw.outputs[PAYEE].script_public_key = attacker_script();
    let forged = raw.message();
    let sum = |d: &[u8; 64]| d.iter().map(|x| u32::from(*x)).sum::<u32>();
    let salt = (0u64..).map(|n| *blake3::hash(&n.to_le_bytes()).as_bytes()).find(|salt| sum(&digits(salt, &forged)) == 480).unwrap();
    let wanted = digits(&salt, &forged);

    // Where the new digit is not smaller, hashing the revealed value forward
    // gives the right chain value. Equal sums force at least one digit to be
    // smaller, and that lane needs a preimage the attacker does not have.
    let mut proof = Vec::new();
    let mut stuck = 0;
    for lane in 0..64 {
        let revealed: [u8; 32] = scene.signature.proof[32 * lane..32 * lane + 32].try_into().unwrap();
        if wanted[lane] >= honest_digits[lane] {
            proof.extend_from_slice(&hash_steps(revealed, wanted[lane] - honest_digits[lane]));
        } else {
            stuck += 1;
            proof.extend_from_slice(&revealed);
        }
    }
    assert!(stuck > 0);
    assert_rejected(&raw.build(&scene.kit, &Signature { salt, proof }), &raw.entries(), AT_OTS_CONTROLLER);

    // With the secret, the same salt does verify. The forgery failed for want
    // of those preimages and for no other reason.
    let proof = proof_for(&scene.chain.seeds[0], &wanted);
    assert_accepted(&raw.build(&scene.kit, &Signature { salt, proof }), &raw.entries());
}

#[test]
fn nothing_can_be_appended_to_the_signed_transaction() {
    let scene = scene();
    // The controller's witness holds the next guard and the signature. It
    // holds no count of what was signed: the script signs as many inputs
    // and outputs as the transaction has, so there is no part of a
    // transaction after the signed part.
    //
    // A stranger appends a key-locked coin and takes it back less a fee.
    // The coin asks nothing of the account, and its own signature is good.
    // The controller refuses: nobody signed that input or that output.
    let coin = Extra::ordinary(ordinary_coin(0xa1, KAS));
    let mut raw = scene.raw.clone();
    raw.extras.push(coin.clone());
    raw.outputs.push(TransactionOutput::new(KAS - FEE, ordinary_script()));
    let tx = raw.build(&scene.kit, &scene.signature);
    run(&tx, &raw.entries(), SECOND_ASSET + 1).unwrap();
    assert_rejected(&tx, &raw.entries(), AT_OTS_CONTROLLER);
    // The coin alone, all of it added to the fee.
    scene.refuses_layout(|raw| raw.extras.push(coin.clone()));
    // The output alone, paid out of the fee.
    scene.refuses_layout(|raw| raw.outputs.push(TransactionOutput::new(FEE / 2, ordinary_script())));
}

/// Exchange inputs `a` and `b` of a transaction, with their spent entries,
/// and let every output keep naming the input that admits it.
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

/// `tx` with the controller's witness at input `at` replaced by one in
/// which the owner's key signs the transaction as it stands, as a careless
/// or coerced owner might. The witness says that the account stands at
/// input 0, and the message names what the script will read there:
/// whatever input 0 carries for a covenant ID is the account.
fn signed_as_it_stands(scene: &Scene, tx: &Transaction, entries: &[UtxoEntry], at: usize) -> Transaction {
    let m = sighash(tx, entries, at);
    let message = SpendMessage {
        controller_id: scene.signer.id.as_bytes(),
        account_id: entries[0].covenant_id.unwrap_or_default().as_bytes(),
        guard: scene.signer.state.guard,
        previous: scene.raw.previous,
        sighash: m,
    };
    let signature = scene.chain.key(0).sign_v2(&message.bytes().unwrap());
    let mut tx = tx.clone();
    put_witness(&scene.kit, &mut tx, at, AT_ACCOUNT, &scene.signer.state, scene.raw.previous, &signature, m);
    tx
}

#[test]
fn the_account_and_its_controller_stand_together() {
    let scene = scene();
    // The account and its controller in each other's place. Both refuse.
    // The account at input 1 asks for the controller it names at input 2,
    // and finds an asset. The controller signed another order of the
    // inputs, and its witness points at input 0 for the account, which
    // now carries the controller itself.
    let (tx, entries) = exchanged(&scene, AT_ACCOUNT, AT_OTS_CONTROLLER);
    assert_rejected(&tx, &entries, AT_ACCOUNT);
    assert_rejected(&tx, &entries, AT_OTS_CONTROLLER);

    // The account behind the assets, as the last input. No input stands
    // after it, and it refuses. The controller finds no account at input
    // 0, where its witness points.
    let (tx, entries) = exchanged(&scene, AT_ACCOUNT, SECOND_ASSET);
    assert_rejected(&tx, &entries, SECOND_ASSET);
    assert_rejected(&tx, &entries, AT_OTS_CONTROLLER);

    // The controller behind an asset. The account looks for the controller
    // it names right after it and finds the asset. The controller signed
    // another order.
    let (tx, entries) = exchanged(&scene, AT_OTS_CONTROLLER, FIRST_ASSET);
    assert_rejected(&tx, &entries, AT_ACCOUNT);
    assert_rejected(&tx, &entries, FIRST_ASSET);
    // The owner's key signs that order. The controller still refuses, and
    // not for where it stands: its script lets it stand at any input. It
    // asks for its successor at the output with the same index, and the
    // successor is still output 1.
    let signed = signed_as_it_stands(&scene, &tx, &entries, FIRST_ASSET);
    assert_rejected(&signed, &entries, FIRST_ASSET);
    // With the successor moved behind the payee as well, and that signed,
    // the controller is content at input 2. What refuses now is the
    // account alone. It asks for the controller it names right after it,
    // and that rule is what keeps the two side by side.
    let mut moved = tx.clone();
    moved.outputs.swap(AT_OTS_CONTROLLER, PAYEE);
    moved.finalize();
    let moved = signed_as_it_stands(&scene, &moved, &entries, FIRST_ASSET);
    // The asset at input 1, the controller at input 2 and the other asset.
    for index in 1..entries.len() {
        run(&moved, &entries, index).unwrap();
    }
    assert_rejected(&moved, &entries, AT_ACCOUNT);

    // The same signing of the transaction as the owner built it gives the
    // owner's signature back.
    assert_eq!(
        signed_as_it_stands(&scene, &scene.tx, &scene.entries, AT_OTS_CONTROLLER).inputs[AT_OTS_CONTROLLER].signature_script,
        scene.tx.inputs[AT_OTS_CONTROLLER].signature_script
    );
}

#[test]
fn the_controllers_successor_stands_at_its_own_index() {
    let scene = scene();
    // The controller's successor behind the payee or the change. It still
    // names input 1 as the input that admits it.
    scene.refuses(|tx| tx.outputs.swap(AT_OTS_CONTROLLER, PAYEE));
    scene.refuses(|tx| tx.outputs.swap(AT_OTS_CONTROLLER, CHANGE));
    // The owner's key signs that order. The controller still refuses: its
    // successor stands at the output with the index the controller is
    // spent at, which is 1 here. So what is signed as output 1 is always
    // the controller's next state.
    scene.refuses_even_signed(|raw| raw.outputs.swap(AT_OTS_CONTROLLER, PAYEE));
}

#[test]
fn the_account_cannot_be_left_out() {
    let scene = scene();
    // Without the account the controller is input 0 and its successor
    // output 0. Its script allows that place. It refuses because of what
    // was signed: another account, and a transaction that began with
    // another input. No asset follows a controller.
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
    // The controller and the two assets.
    assert_eq!(entries.len(), 3);
    for index in 0..entries.len() {
        assert_rejected(&tx, &entries, index);
    }

    // The owner's key signs this transaction as the script reads it: the
    // witness points at input 0, and the controller's own ID stands where
    // the account ID does, because the controller is what input 0
    // carries. Then the controller passes. Its script has no rule that
    // keeps it from input 0. It moves nothing of
    // the account that way: the assets still refuse, because no input
    // carries their account's ID.
    let tx = signed_as_it_stands(&scene, &tx, &entries, 0);
    run(&tx, &entries, 0).unwrap();
    for index in 1..entries.len() {
        assert_rejected(&tx, &entries, index);
    }

    // With an ordinary coin for the fee in place of the assets, every
    // input passes. That is a whole transaction with no account in it.
    // It moves nothing of any account and uses up a key of the chain.
    let inputs = [Extra { coin: scene.signer.coin.clone(), unlock: vec![] }, Extra::ordinary(ordinary_coin(0xe7, KAS))];
    let moved_on = OtsController::script(&scene.kit, &OtsState { guard: scene.raw.previous }).unwrap();
    let outputs = [
        TransactionOutput::with_covenant(scene.signer.coin.utxo.amount, moved_on, Some(CovenantBinding::new(0, scene.signer.id))),
        TransactionOutput::new(KAS - FEE, ordinary_script()),
    ];
    let (tx, entries) = raw(&inputs, &outputs, &[], 0);
    let tx = signed_as_it_stands(&scene, &tx, &entries, 0);
    assert_eq!(entries.len(), 2);
    assert_accepted(&tx, &entries);
}

/// The scene's spend with `front` at input 0 in place of the account and
/// `first` as output 0, signed by `signature`. The controller's witness
/// carries this transaction's own signing hash as `m`.
fn with_front(scene: &Scene, front: Extra, first: TransactionOutput, signature: &Signature) -> (Transaction, Vec<UtxoEntry>) {
    let mut inputs = vec![front, Extra { coin: scene.signer.coin.clone(), unlock: vec![] }];
    inputs.extend(scene.raw.extras.iter().cloned());
    let mut outputs = scene.raw.outputs.clone();
    outputs[AT_ACCOUNT] = first;
    let (mut tx, entries) = raw(&inputs, &outputs, &[], 0);
    let m = sighash(&tx, &entries, AT_OTS_CONTROLLER);
    put_witness(&scene.kit, &mut tx, AT_OTS_CONTROLLER, AT_ACCOUNT, &scene.signer.state, scene.raw.previous, signature, m);
    (tx, entries)
}

#[test]
fn an_ordinary_coin_cannot_stand_in_for_the_account() {
    let scene = scene();
    let coin = ordinary_coin(0x7c, RESERVE);
    let first = TransactionOutput::new(RESERVE, ordinary_script());

    // With the owner's signature for the real spend.
    let (tx, entries) = with_front(&scene, Extra::ordinary(coin.clone()), first.clone(), &scene.signature);
    assert_rejected(&tx, &entries, AT_OTS_CONTROLLER);
    // The assets refuse as well: no input carries their account's ID.
    assert_rejected(&tx, &entries, FIRST_ASSET);
    assert_rejected(&tx, &entries, SECOND_ASSET);

    // The owner's key signs this very layout, as the script reads it: the
    // coin's outpoint as input 0 and zero where the account ID stands. The
    // controller refuses to act for no account.
    let mut read = scene.raw.clone();
    read.account = Account { id: Hash::default(), coin: coin.clone(), state: scene.account.state };
    read.outputs[AT_ACCOUNT] = first.clone();
    let signature = scene.chain.key(0).sign_v2(&read.message());
    let (tx, entries) = with_front(&scene, Extra::ordinary(coin), first, &signature);
    assert_rejected(&tx, &entries, AT_OTS_CONTROLLER);
    assert_rejected(&tx, &entries, FIRST_ASSET);
    assert_rejected(&tx, &entries, SECOND_ASSET);
}

#[test]
fn an_asset_follows_only_its_own_account_even_when_the_owner_signs() {
    let scene = scene();
    let kit = &scene.kit;
    // A second account that names the same controller. Nothing in a script
    // forbids it: an account names whatever its opener chose.
    let second = open_account_naming(kit, 0x7d, scene.signer.id);
    let front = Extra { coin: second.coin.clone(), unlock: Account::unlock(kit, &second.state, second.state.controller).unwrap() };
    let first = TransactionOutput::with_covenant(
        RESERVE,
        Account::script(kit, &second.state).unwrap(),
        Some(CovenantBinding::new(AT_ACCOUNT as u16, second.id)),
    );

    // The owner's signature for the first account's spend, with the second
    // account in front. The controller did not sign that.
    let (tx, entries) = with_front(&scene, front.clone(), first.clone(), &scene.signature);
    assert_rejected(&tx, &entries, AT_OTS_CONTROLLER);

    // The owner's key signs it. The controller verifies a signature and
    // knows nothing of assets, so it passes. So does the second account,
    // which sees the controller it names right after it. The first account's
    // assets do not: their account is not in the transaction.
    let mut read = scene.raw.clone();
    read.account = second.clone();
    read.outputs[AT_ACCOUNT] = first.clone();
    let signature = scene.chain.key(0).sign_v2(&read.message());
    let (tx, entries) = with_front(&scene, front, first, &signature);
    run(&tx, &entries, AT_ACCOUNT).unwrap();
    run(&tx, &entries, AT_OTS_CONTROLLER).unwrap();
    assert_rejected(&tx, &entries, FIRST_ASSET);
    assert_rejected(&tx, &entries, SECOND_ASSET);
}

#[test]
fn fields_outside_the_message_are_documented_not_protected() {
    // The engine's signing hash leaves out an input's compute budget and
    // the storage-mass commitment at this transaction version, and the
    // script reads neither. A relayer can change them without invalidating
    // the owner's witness. Neither moves value, and the node checks both
    // on its own.
    let scene = scene();
    let mut tx = scene.tx.clone();
    for index in [AT_ACCOUNT, AT_OTS_CONTROLLER] {
        let input = tx.inputs[index].clone();
        tx.inputs[index] =
            TransactionInput::new_with_compute_budget(input.previous_outpoint, input.signature_script, input.sequence, 500);
    }
    tx.set_storage_mass(123_456);
    tx.finalize();
    assert_accepted(&tx, &scene.entries);
    let _ = Coin::from_output(&tx, 0).unwrap();
}

// ---------------------------------------------------------------------------
// The helper signature
// ---------------------------------------------------------------------------

/// The signed transaction with the payee redirected and the owner's one
/// signature kept.
fn redirected(scene: &Scene) -> Transaction {
    scene.changed(|tx| tx.outputs[PAYEE].script_public_key = attacker_script())
}

/// `tx` with the owner's signature, `m` and `helper` in the controller's
/// witness.
///
/// The entry's encoder takes 64 bytes for `helper` and nothing else. So
/// the witness is encoded with a placeholder of 64 bytes, and the push of
/// the placeholder is then replaced with a push of `helper`, of whatever
/// length. A witness is only pushes, and the engine reads it as written.
fn with_helper(scene: &Scene, tx: &Transaction, m: Word, helper: &[u8]) -> Transaction {
    const PLACEHOLDER: [u8; 64] = [0x5a; 64];
    let encoded = OtsController::unlock_with_helper(
        &scene.kit,
        &scene.signer.state,
        AT_ACCOUNT,
        scene.raw.previous,
        &scene.signature,
        m,
        &PLACEHOLDER,
    )
    .unwrap();
    let pushed = [&[64u8][..], &PLACEHOLDER].concat();
    let at: Vec<usize> = (0..encoded.len() - pushed.len()).filter(|at| encoded[*at..].starts_with(&pushed)).collect();
    assert_eq!(at.len(), 1, "the placeholder is pushed once");
    // A push of 1 to 75 bytes is its length and the bytes. An empty push
    // is OP_0.
    assert!(helper.len() <= 75);
    let push = if helper.is_empty() { vec![0] } else { [&[helper.len() as u8][..], helper].concat() };
    let witness = [&encoded[..at[0]], &push, &encoded[at[0] + pushed.len()..]].concat();
    let mut tx = tx.clone();
    tx.inputs[AT_OTS_CONTROLLER].signature_script = witness;
    tx.finalize();
    tx
}

/// A BIP-340 signature of `digest` by the key of `secret`.
fn schnorr(secret: &Word, digest: Word) -> [u8; 64] {
    let keypair = secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, secret).unwrap();
    secp256k1::SECP256K1.sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(digest), &keypair).serialize()
}

#[test]
fn a_redirected_payee_with_the_original_witness_is_refused_by_the_check_against_the_engine() {
    let scene = scene();
    let tx = redirected(&scene);
    assert_ne!(sighash(&tx, &scene.entries, AT_OTS_CONTROLLER), scene.raw.sighash());
    assert_rejected_only_at(&tx, &scene.entries, AT_OTS_CONTROLLER);
}

#[test]
fn a_fresh_helper_signature_with_the_signed_m_is_refused() {
    let scene = scene();
    let tx = redirected(&scene);
    let new = sighash(&tx, &scene.entries, AT_OTS_CONTROLLER);
    assert_rejected_only_at(
        &with_helper(&scene, &tx, scene.raw.sighash(), &helper_signature(&new)),
        &scene.entries,
        AT_OTS_CONTROLLER,
    );
}

#[test]
fn a_fresh_helper_signature_with_the_new_hash_as_m_is_refused_by_the_one_time_signature() {
    // Both helper checks pass for this one. `tests/necessity.rs` shows it
    // passing a copy of the script without the check of the one-time
    // signature.
    let scene = scene();
    let tx = redirected(&scene);
    let new = sighash(&tx, &scene.entries, AT_OTS_CONTROLLER);
    assert_rejected_only_at(&with_helper(&scene, &tx, new, &helper_signature(&new)), &scene.entries, AT_OTS_CONTROLLER);
}

#[test]
fn a_helper_signature_by_another_key_is_refused() {
    let scene = scene();
    let m = scene.raw.sighash();
    let mut other = [0; 32];
    other[31] = 2;
    let tx = with_helper(&scene, &scene.tx, m, &schnorr(&other, m));
    assert_rejected_only_at(&tx, &scene.entries, AT_OTS_CONTROLLER);
}

#[test]
fn a_helper_signature_of_another_length_is_refused() {
    // The helper is a `byte[64]` argument, and the compiled script checks
    // the length of each such argument on entry (`OpSize`, 64,
    // `OpNumEqualVerify`; `generated.rs` finds it). A helper of any other
    // length is refused there, before either signature check runs.
    let scene = scene();
    let m = scene.raw.sighash();
    let helper = helper_signature(&m);
    let longer = [&helper[..], &[0]].concat();
    for wrong in [&helper[..63], &longer[..], &[][..]] {
        let tx = with_helper(&scene, &scene.tx, m, wrong);
        let result = run(&tx, &scene.entries, AT_OTS_CONTROLLER);
        assert!(matches!(result, Err(TxScriptError::VerifyError)), "{} bytes: {result:?}", wrong.len());
        assert_rejected_only_at(&tx, &scene.entries, AT_OTS_CONTROLLER);
    }
    // The same splice with the right helper passes, so the splice is not
    // what is refused.
    assert_accepted(&with_helper(&scene, &scene.tx, m, &helper), &scene.entries);
}

#[test]
fn a_witness_cannot_choose_a_weaker_hash_type() {
    // The engine's signing hash with hash type "none" leaves the outputs
    // out. A helper signature over it, with that hash as `m`, is refused:
    // the script appends the type byte for "all" itself, and the engine
    // checks the helper against the hash under "all".
    let scene = scene();
    let reused = SigHashReusedValuesUnsync::new();
    let none = calc_schnorr_signature_hash(
        &PopulatedTransaction::new(&scene.tx, scene.entries.clone()),
        AT_OTS_CONTROLLER,
        SIG_HASH_NONE,
        &reused,
    )
    .as_bytes();
    let all = calc_schnorr_signature_hash(
        &PopulatedTransaction::new(&scene.tx, scene.entries.clone()),
        AT_OTS_CONTROLLER,
        SIG_HASH_ALL,
        &reused,
    )
    .as_bytes();
    assert_eq!(all, scene.raw.sighash());
    assert_ne!(none, all);
    let helper = helper_signature(&none);
    assert_rejected_only_at(&with_helper(&scene, &scene.tx, none, &helper), &scene.entries, AT_OTS_CONTROLLER);
    // A type byte of the witness's own makes the helper 65 bytes, and the
    // script refuses an argument of that length on entry.
    let typed = [&helper[..], &[SIG_HASH_NONE.to_u8()]].concat();
    let tx = with_helper(&scene, &scene.tx, none, &typed);
    assert!(matches!(run(&tx, &scene.entries, AT_OTS_CONTROLLER), Err(TxScriptError::VerifyError)));
    assert_rejected_only_at(&tx, &scene.entries, AT_OTS_CONTROLLER);
}

#[test]
fn the_hash_leaves_out_the_amounts_of_the_other_inputs() {
    // The engine's signing hash covers the amount of the input it is made
    // for and of no other. A wallet told a wrong amount for an asset
    // computes the same `m`, and the owner's signature passes. Every
    // output is signed, so what a wrong amount changes is the fee the
    // owner thinks the transaction pays.
    let scene = scene();
    let mut told = scene.entries.clone();
    told[FIRST_ASSET].amount += KAS;
    assert_eq!(sighash(&scene.tx, &told, AT_OTS_CONTROLLER), scene.raw.sighash());
    assert_accepted(&scene.tx, &scene.entries);
    // The controller's own amount is covered.
    let mut own = scene.entries.clone();
    own[AT_OTS_CONTROLLER].amount += KAS;
    assert_ne!(sighash(&scene.tx, &own, AT_OTS_CONTROLLER), scene.raw.sighash());
}
