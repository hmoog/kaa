//! The sigscheme behind policies it does not know.
//!
//! The one-time-signature sigscheme names no controller. An account names it directly in the other
//! tests of this crate. Here policies stand between the account and it. The account names the first
//! of them, each names the next, and the last names the sigscheme. None of them checks a signature.
//!
//! This crate ships no policy. A [`Spend`] takes them as a path of [`Policy`]s: for each one its
//! output, the script that spends it and the script of its successor, made by whoever wrote it. The
//! tests use the fixture in `tests/contracts/pass.ag`, which names one controller and asks it what
//! its own caller asks. A real one is kaa-examples-policy-recovery, and the tests of the two
//! together are in that crate.
//!
//! What is shown:
//!
//! - the sigscheme signs at whatever input the path leaves it, and in the builder's order its
//!   successor stands at the output of the same index;
//! - the signature covers every policy, input and output, like everything else in the transaction;
//! - a token of the account moves from behind a policy;
//! - the library refuses what it can see is wrong with a path, a policy that is asked about a
//!   change and answers none among it, and the journal runs the rest in the script engine before it
//!   binds a key.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant rules on. It is not
//! acceptance by a node. Every key is a public test value.

mod common;

use std::{collections::BTreeMap, path::Path, sync::OnceLock};

use argent_runtime::{Artifact, ArtifactValue, InputSigScript, state};
use common::*;
use kaa_core_account::{Account, AccountOperation::Keep, CallerRef};
use kaa_devkit_argent::{
    ArtifactExt, Kit, LiveExt,
    kcc20::{Token, TokenOutput, TokenState, Transfer},
};
use kaa_devkit_wallet::{Coin, Live, Policy, TransactionExt};
use kaa_examples_sigscheme_ots::{Ots, SpendMessage, Wallet};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, Transaction},
};

fn pass_policy() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/contracts/pass.ag");
        argent::build_file(source, directory.path().join("pass")).unwrap()
    })
}

/// A kit that also holds the fixture, as the wallet of an account behind such a controller would
/// build it.
fn path_kit() -> Kit<'static> {
    Kit::new(&[scripts(), pass_policy()]).unwrap()
}

/// The live output of the fixture, which names `named`.
#[derive(Clone)]
struct Pass {
    id: Hash,
    coin: Coin,
    named: Hash,
}

impl Pass {
    /// Fund a fixture output that names `named` and return it verified.
    fn open(kit: &Kit<'_>, tag: u8, named: Hash) -> Self {
        let script = kit.script_public_key_for_actor(PASS, Self::state(named)).unwrap();
        let tx = kit
            .launch(
                &Coin::funding(tag, 5, RESERVE + FEE),
                InputSigScript::ordinary(),
                script.clone(),
                RESERVE,
                &[],
            )
            .unwrap();
        let (id, coin) = tx.verify_singleton_genesis(&script, "fixture").unwrap();
        Self { id, coin, named }
    }

    fn state(named: Hash) -> BTreeMap<String, ArtifactValue> {
        state! { named: named.as_bytes() }
    }

    /// The fixture as a policy: what its author hands to the library of whatever signs. Its witness
    /// holds a caller reference and nothing else, it comes back as it is, and it passes on what
    /// every caller asks, a change included.
    fn policy(&self) -> Policy {
        let caller_ref = [ArtifactValue::Bytes(caller_at(0, false).number().to_vec())];
        Policy {
            id: self.id,
            coin: self.coin.clone(),
            signature_script_after_caller_ref: pass_policy()
                .entry_signature_script(PASS_CONTRACT, Self::state(self.named), "pass", &caller_ref)
                .unwrap()[size_of::<CallerRef>()..]
                .to_vec(),
            next_script_public_key: self.coin.utxo.script_public_key.clone(),
            changed: false,
            answers_change: true,
            asks_for: Some(self.named),
            names: vec![self.named],
        }
    }
}

/// An account behind `depth` fixture controllers, the last of which names a one-time-signature
/// sigscheme on `chain`, with one coin of 10 KAS.
struct Behind {
    account: Live<Account>,
    passes: Vec<Pass>,
    signer: Live<Ots>,
    coin: Coin,
}

fn behind(kit: &Kit<'_>, tag: u8, depth: u8, chain: &Chain) -> Behind {
    let signer = open_ots(kit, tag, chain.head());
    let mut named = signer.id;
    let mut passes = Vec::new();
    for level in 0..depth {
        let pass = Pass::open(kit, tag + level, named);
        named = pass.id;
        passes.insert(0, pass);
    }
    let account = kit.open_account(tag, named);
    let coin = kit.deposit(account.id, tag, 10 * KAS);
    Behind { account, passes, signer, coin }
}

impl Behind {
    fn path(&self) -> Vec<Policy> {
        self.passes.iter().map(Pass::policy).collect()
    }

    /// The whole coin paid out, less the fee.
    fn payment(&self, chain: &Chain) -> Plan {
        (spend(
            &self.account,
            &self.signer,
            chain.after(0),
            vec![self.coin.clone()],
            vec![pay(10 * KAS - FEE)],
        ))
        .path(self.path())
    }
}

// ---------------------------------------------------------------------------
// Where the controller stands
// ---------------------------------------------------------------------------

#[test]
fn the_controller_signs_from_behind_a_policy_it_does_not_know() {
    let kit = path_kit();
    let chain = Chain::new(0x10, 3);
    let scene = behind(&kit, 0x11, 1, &chain);
    let plan = scene.payment(&chain);
    // One policy: the controller that signs moves one place back, and so does everything behind it.
    assert_eq!((plan.signer_index(), plan.first_free()), (2, 3));
    let tx = signed(&kit, &plan, chain.key(0));
    let entries = plan.entries();
    assert_eq!(entries.len(), 4);
    tx.assert_accepted(&entries);

    // In the builder's order each comes back at the output with the index of its input.
    let (account, signer) = plan.successors(&tx).unwrap();
    assert_eq!(account.state, scene.account.state);
    assert_eq!(signer.coin.outpoint.index, 2);
    assert_eq!(signer.state.guard, chain.after(0));
    signer.check(&kit).unwrap();
    let policy = &plan.path[0];
    let again = policy.successor(&tx).unwrap();
    assert_eq!(again.utxo, policy.coin.utxo);

    // The policy's witness holds the reference to the account, no signature and nothing else about
    // the transaction. The witness of the controller that signs starts with the reference to the
    // policy. The work is in the controller that signs.
    assert_eq!(tx.inputs[1].signature_script, policy.signature_script(&caller_at(0, false)));
    assert_eq!(tx.inputs[2].signature_script[..3], *caller_at(1, false).script());
    let units: Vec<u64> =
        (0..entries.len()).map(|index| tx.run(&entries, index).unwrap()).collect();
    assert!(units[2] > 50 * units[1], "{units:?}");

    // And the next key signs from there, behind the same policy.
    let next = plan
        .clone()
        .account(account)
        .path(vec![Policy { coin: again, ..policy.clone() }])
        .signer(signer)
        .next_state(Ots { guard: chain.after(1) })
        .coins(vec![])
        .outputs(vec![]);
    // Nothing pays a fee here, so only the scripts are asked.
    (signed(&kit, &next, chain.key(1))).assert_accepted(&next.entries());
}

#[test]
fn the_controller_signs_from_behind_two_policies() {
    let kit = path_kit();
    let chain = Chain::new(0x20, 2);
    let scene = behind(&kit, 0x21, 2, &chain);
    let plan = scene.payment(&chain);
    assert_eq!((plan.signer_index(), plan.first_free()), (3, 4));
    let tx = signed(&kit, &plan, chain.key(0));
    assert_eq!(tx.inputs.len(), 5);
    tx.assert_accepted(&plan.entries());

    // The account finds the first policy by its covenant ID, and each policy finds the controller
    // it names the same way. No script fixes the order: it is the library's. With the two policies
    // exchanged the library refuses the plan.
    let mut swapped = plan.clone();
    swapped.path.swap(0, 1);
    assert_eq!(
        swapped.message(&kit).unwrap_err().to_string(),
        "the account does not name the first controller of the path"
    );

    // Built by hand in that order, and signed for exactly as it stands. The policy the account
    // names is at input 2 now, and the one that names the sigscheme at input 1.
    let (mut tx, mut entries) = (tx, plan.entries());
    tx.inputs.swap(1, 2);
    tx.outputs.swap(1, 2);
    entries.swap(1, 2);
    for index in [1, 2] {
        tx.outputs[index].covenant.as_mut().unwrap().authorizing_input = index as u16;
    }
    let m = sighash(&tx, &entries, 3);
    let message = SpendMessage {
        controller_id: scene.signer.id.as_bytes(),
        account_id: scene.account.id.as_bytes(),
        guard: scene.signer.state.guard,
        previous: chain.after(0),
        sighash: m,
    };
    let signature = chain.key(0).sign(&message.bytes().unwrap());
    let sign = |tx: &mut Transaction, caller_ref: CallerRef| {
        let state = &scene.signer.state;
        put_witness_asked(
            &kit,
            tx,
            3,
            AT_ACCOUNT,
            state,
            chain.after(0),
            &signature,
            m,
            &caller_ref,
        )
    };
    // With the caller references of the first order, two of them name an input where their caller
    // no longer stands, and those two callers refuse: the policy at input 1 and the one at input 2.
    sign(&mut tx, caller_at(2, false));
    for index in [1, 2] {
        tx.assert_rejected(&entries, index);
    }
    for index in [0, 3, 4] {
        tx.run(&entries, index).unwrap();
    }
    // With each caller reference naming the input where its caller stands, every input passes.
    tx.inputs[1].signature_script[..3].copy_from_slice(caller_at(2, false).script());
    sign(&mut tx, caller_at(1, false));
    tx.assert_accepted(&entries);
}

// ---------------------------------------------------------------------------
// What the signature covers
// ---------------------------------------------------------------------------

#[test]
fn the_signature_covers_every_policy() {
    let kit = path_kit();
    let chain = Chain::new(0x30, 2);
    let scene = behind(&kit, 0x31, 1, &chain);
    let plan = scene.payment(&chain);
    let honest = signed(&kit, &plan, chain.key(0));
    let entries = plan.entries();
    honest.assert_accepted(&entries);

    // A relayer takes the signed transaction and changes the policy's successor: another script, or
    // another value with the difference added to the payment. The policy has its own rules against
    // both. The controller that signs refuses as well, and that is the point: it does not rely on a
    // script it has never seen.
    let elsewhere = Pass::open(&kit, 0x38, scene.signer.id);
    let mut renamed = honest.clone();
    renamed.outputs[1].script_public_key =
        kit.script_public_key_for_actor(PASS, Pass::state(elsewhere.id)).unwrap();
    renamed.assert_rejected(&entries, plan.signer_index());

    let mut drained = honest.clone();
    drained.outputs[1].value -= KAS;
    drained.outputs[plan.first_free()].value += KAS;
    drained.assert_rejected(&entries, plan.signer_index());

    // Another policy in the first one's place: a second fixture output that also names the
    // controller, with its own successor at output
    // 1. That policy has no objection. The signature is for the outpoint
    // and the covenant of the one it saw.
    let mut replaced = honest.clone();
    replaced.inputs[1].previous_outpoint = elsewhere.coin.outpoint;
    replaced.outputs[1].covenant = Some(CovenantBinding::new(1, elsewhere.id));
    let mut other_entries = entries.clone();
    other_entries[1] = elsewhere.coin.utxo.clone();
    replaced.run(&other_entries, 1).unwrap();
    replaced.assert_rejected(&other_entries, plan.signer_index());

    // With the output still bound to the first one's covenant, which no input carries on any more,
    // the engine refuses the transaction before any script runs.
    let mut unbound = replaced.clone();
    unbound.outputs[1].covenant = honest.outputs[1].covenant;
    assert_not_well_bound(&unbound, &other_entries);
}

#[test]
fn a_token_moves_from_behind_a_policy() {
    // The token inputs follow the coins, which follow the controller that signs, wherever the path
    // leaves it. The token's own script asks for the account among the inputs and for nothing else.
    let kit = Kit::holding(&[scripts(), pass_policy()], &[Token::reference()]).unwrap();
    let chain = Chain::new(0x40, 2);
    let scene = behind(&kit, 0x41, 1, &chain);
    let mut minter = Minter::launch(&kit, 0x48);
    let held = minter.mint(
        &kit,
        0x49,
        kaa_devkit_argent::kcc20::TokenState::held_by(scene.account.id, 500, Token::EXTENSION),
    );
    let bob = [0xb2; 32];
    let kept =
        kaa_devkit_argent::kcc20::TokenState::held_by(scene.account.id, 200, Token::EXTENSION);
    let mut plan = (spend(
        &scene.account,
        &scene.signer,
        chain.after(0),
        vec![scene.coin.clone()],
        vec![kit.change(scene.account.id, 10 * KAS - 3 * FEE - TokenOutput::SOMPI)],
    ))
    .path(scene.path());
    plan.transfers = vec![Transfer {
        inputs: vec![held],
        outputs: vec![TokenOutput::of(TokenState::key_held(&bob, 300)), TokenOutput::of(kept)],
    }];
    let tx = plan.prove(&kit, &signature(&kit, &plan, chain.key(0))).unwrap();
    // The account, the policy, the controller, the coin and the token.
    assert_eq!(tx.inputs.len(), 5);
    tx.assert_accepted(&plan.entries());

    // A token held at the address points at a coin at the account's address. The first coin stands
    // one input further back behind a policy, and the token's witness follows it there.
    let scene = behind(&kit, 0x44, 1, &chain);
    let at_address = kaa_devkit_argent::kcc20::TokenState::held_at(
        &kit,
        scene.account.id,
        500,
        Token::EXTENSION,
    )
    .unwrap();
    let held = minter.mint(&kit, 0x4a, at_address);
    let mut plan = (spend(
        &scene.account,
        &scene.signer,
        chain.after(0),
        vec![scene.coin.clone()],
        vec![kit.change(scene.account.id, 10 * KAS - 3 * FEE)],
    ))
    .path(scene.path());
    plan.transfers = vec![Transfer {
        inputs: vec![held],
        outputs: vec![TokenOutput::of(TokenState::key_held(&bob, 500))],
    }];
    assert_eq!(plan.first_free(), 3);
    let tx = plan.prove(&kit, &signature(&kit, &plan, chain.key(0))).unwrap();
    assert_eq!(tx.inputs.len(), 5);
    tx.assert_accepted(&plan.entries());
}

// ---------------------------------------------------------------------------
// What the library sees, and what only a script sees
// ---------------------------------------------------------------------------

#[test]
fn the_library_refuses_what_it_can_see_is_wrong_with_a_path() {
    let kit = path_kit();
    let chain = Chain::new(0x50, 2);
    let scene = behind(&kit, 0x51, 1, &chain);
    scene.payment(&chain).message(&kit).unwrap();
    let refusal = |plan: &Plan| plan.message(&kit).unwrap_err().to_string();

    // No path, although the account names the policy.
    let direct = scene.payment(&chain).path(vec![]);
    assert_eq!(refusal(&direct), "the account does not name this controller");

    // A path that starts with a controller the account does not name.
    let other = Pass::open(&kit, 0x58, scene.signer.id);
    let astray = scene.payment(&chain).path(vec![other.policy()]);
    assert_eq!(refusal(&astray), "the account does not name the first controller of the path");

    // The same controller twice.
    let mut twice = scene.payment(&chain);
    twice.path.push(scene.passes[0].policy());
    assert_eq!(refusal(&twice), "a controller stands in the transaction once");

    // A policy whose output is not of the covenant it claims.
    let mut forged = scene.payment(&chain);
    forged.path[0].coin = Coin::ordinary(0x59, RESERVE);
    assert_eq!(refusal(&forged), "a policy of the path does not carry its covenant ID");

    // A policy that comes back under another script than it has. Whether that is a change is the
    // policy's own to say, and the library has no objection: the signature covers the successor.
    // This fixture has no entry that changes it, so its own script refuses the transaction.
    let mut changing = scene.payment(&chain);
    changing.path[0].next_script_public_key =
        kit.script_public_key_for_actor(PASS, Pass::state(other.id)).unwrap();
    changing.path[0].changed = true;
    let message = changing.message(&kit).unwrap();
    assert!(changing.assemble(&kit, &chain.key(0).sign(&message.bytes().unwrap())).is_err());

    // A path in front of a controller the account names itself.
    let (account, signer) = open_account(&kit, 0x5a, chain.head());
    let needless =
        spend(&account, &signer, chain.after(0), vec![], vec![]).path(vec![other.policy()]);
    assert_eq!(refusal(&needless), "the account does not name the first controller of the path");
}

#[test]
fn the_library_refuses_a_policy_that_is_asked_about_a_change_and_answers_none() {
    // A policy may say that the entry its witness takes answers no caller that is changed, as the
    // spend entry of a recovery policy does. The fixture's own script passes on what every caller
    // asks, so each refusal here is the library's alone, and the same plans without the flag pass
    // in the script engine.
    let kit = path_kit();
    let chain = Chain::new(0x60, 4);
    let scene = behind(&kit, 0x61, 2, &chain);
    let unanswering = |mut plan: Plan, at: usize| {
        plan.path[at].answers_change = false;
        plan
    };
    let signed = |plan: &Plan| {
        plan.assemble(&kit, &chain.key(0).sign(&plan.message(&kit).unwrap().bytes().unwrap()))
    };
    let caller_refs = |tx: &Transaction| -> Vec<Vec<u8>> {
        (1..=3).map(|index| tx.inputs[index].signature_script[..3].to_vec()).collect()
    };

    // The account comes back as it was: nobody is asked about a change.
    for at in [0, 1] {
        unanswering(scene.payment(&chain), at).message(&kit).unwrap();
    }
    let tx = signed(&scene.payment(&chain)).unwrap();
    assert_eq!(
        caller_refs(&tx),
        [caller_at(0, false), caller_at(1, false), caller_at(2, false)]
            .map(|caller_ref| caller_ref.script().to_vec())
    );

    // The account moves to name the signing controller itself: it is changed, the first policy is
    // asked about a change, and so is the second, because the first passes the question on. Either
    // one that answers none is refused. Without the flag the scripts accept, and every caller
    // reference says so.
    let moving = scene.payment(&chain).change_controller(scene.signer.id);
    for at in [0, 1] {
        assert_eq!(
            unanswering(moving.clone(), at).message(&kit).unwrap_err().to_string(),
            format!(
                "policy {at} of the path is asked about a change, and its witness answers none"
            )
        );
    }
    let tx = signed(&moving).unwrap();
    assert_eq!(
        caller_refs(&tx),
        [caller_at(0, true), caller_at(1, true), caller_at(2, true)]
            .map(|caller_ref| caller_ref.script().to_vec())
    );

    // The same for an account that closes.
    let closing = scene.payment(&chain).close();
    assert_eq!(
        unanswering(closing, 0).message(&kit).unwrap_err().to_string(),
        "policy 0 of the path is asked about a change, and its witness answers none"
    );

    // The first policy says it is changed: the second is asked about a change, and the first is
    // not. The fixture's own script has no entry that changes it, so this plan is not run.
    let mut changed = scene.payment(&chain);
    changed.path[0].changed = true;
    unanswering(changed.clone(), 0).message(&kit).unwrap();
    assert_eq!(
        unanswering(changed, 1).message(&kit).unwrap_err().to_string(),
        "policy 1 of the path is asked about a change, and its witness answers none"
    );
}

#[test]
fn the_journal_runs_a_path_before_it_binds_a_key() {
    // What a policy names the library reads only as far as the policy says it: it does not know
    // what the policy is. A policy that says it asks for a controller the spend does not hold is
    // refused before anything is signed. One that does not say so refuses the transaction in the
    // script engine, and the journal runs the whole transaction there before it binds a one-time
    // key.
    let kit = path_kit();
    let directory = tempfile::tempdir().unwrap();
    let wallet =
        Wallet::create_with_master(&directory.path().join("path.journal"), 4, [0x6a; 32]).unwrap();
    let signer = open_ots(&kit, 0x61, wallet.head());
    let stranger = open_ots(&kit, 0x62, Chain::new(0x68, 2).head());

    // The account names a policy that names the stranger's controller. The policy says what it asks
    // for, and the library refuses: the stranger's controller is not the one that signs.
    let astray = Pass::open(&kit, 0x63, stranger.id);
    let account = kit.open_account(0x63, astray.id);
    let coin = kit.deposit(account.id, 0x63, 10 * KAS);
    let previous = wallet.previous(wallet.head(), None).unwrap();
    let said = (spend(&account, &signer, previous, vec![coin], vec![pay(10 * KAS - FEE)]))
        .path(vec![astray.policy()]);
    assert_eq!(
        said.message(&kit).unwrap_err().to_string(),
        "policy 0 of the path does not ask for the controller after it"
    );
    // A policy whose library does not say what it asks for: the library has no objection of its
    // own.
    let plan = said.clone().path(vec![Policy { asks_for: None, ..astray.policy() }]);
    let message = plan.message(&kit).unwrap();
    assert!(wallet.authorize_plan(&kit, &plan).is_err());
    assert!(!wallet.status(None).unwrap().bound);
    // Signed anyway, by a copy of the journal that runs nothing first: the assembly refuses to
    // build the transaction, because it runs what it builds. Built by hand, the policy is the one
    // input that refuses.
    let careless =
        Wallet::create_with_master(&directory.path().join("copy.journal"), 4, [0x6a; 32]).unwrap();
    let signature = careless.sign_plan(&kit, &plan).unwrap();
    assert!(careless.status(None).unwrap().bound);
    assert!(plan.assemble(&kit, &signature).is_err());
    let layout = Raw::honest(&kit, &plan.clone().path(vec![]));
    let mut inputs = vec![
        Extra {
            coin: account.coin.clone(),
            signature_script: account.state.signature_script(Keep).to_vec(),
        },
        Extra {
            coin: astray.coin.clone(),
            signature_script: astray.policy().signature_script(&caller_at(0, false)),
        },
        Extra {
            coin: signer.coin.clone(),
            signature_script: signature_script(
                &kit,
                &signer.state,
                &caller_at(1, false),
                AT_ACCOUNT,
                previous,
                &signature,
                message.sighash,
                &Ots::helper_signature(&message.sighash),
            )
            .unwrap(),
        },
    ];
    inputs.extend(layout.extras.iter().cloned());
    let (tx, entries) = raw(&inputs, &plan.unsigned(&kit).unwrap().outputs);
    assert_eq!(entries, plan.entries());
    tx.assert_rejected(&entries, 1);
    for index in [0, 2, 3] {
        tx.run(&entries, index).unwrap();
    }

    // A policy that names this controller: the journal signs.
    let leading = Pass::open(&kit, 0x64, signer.id);
    let account = kit.open_account(0x64, leading.id);
    let coin = kit.deposit(account.id, 0x64, 10 * KAS);
    let plan = (spend(&account, &signer, previous, vec![coin], vec![pay(10 * KAS - FEE)]))
        .path(vec![leading.policy()]);
    let authorized = wallet.authorize_plan(&kit, &plan).unwrap();
    authorized.transaction.assert_accepted(&plan.entries());
    assert!(wallet.status(None).unwrap().bound);
}

// ---------------------------------------------------------------------------
// The fixture
// ---------------------------------------------------------------------------

const PASS: &str = "kaa_pass_fixture::Pass";
const PASS_CONTRACT: &str = "Pass";
