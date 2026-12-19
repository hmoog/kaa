//! The sigscheme behind policies it does not know.
//!
//! The one-time-signature sigscheme names no controller. An account names it directly in the other
//! tests of this crate. Here policies stand between the account and it. The account names the first
//! of them, each names the next, and the last names the sigscheme. None of them checks a signature.
//!
//! This crate ships no policy. A [`Spend`] takes them as a path of [`PolicyCall`]s: for each one
//! its output, the script that spends it and the script of its successor, made by whoever wrote it.
//! The tests use the fixture in `tests/contracts/pass.ag`, which names one controller and asks it
//! what its own caller asks. A real one is kaa-examples-policy-recovery-contract, and the tests of
//! the two together are in that crate.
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

use std::{collections::BTreeMap, path::Path, sync::OnceLock};

use argent_runtime::{Artifact, ArtifactValue, InputSigScript, state};
use kaa_core_account::{Account, AccountOperation::Keep, CallerRef};
use kaa_core_devkit::{
    Coin, Controller, Error as DevkitError, Live, Policy, PolicyCall,
    kcc20::{Token, TokenOutput, TokenState, Transfer},
};
use kaa_examples_sigscheme_ots_contract::Ots;
use kaa_examples_sigscheme_ots_testing::*;
use kaa_examples_sigscheme_ots_wallet::Journal;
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

/// What the fixture holds: the controller it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pass {
    named: Hash,
}

/// One way through the fixture as its author describes it to the library. The fixture's script has
/// one entry: it asks the controller it names, passes on what every caller asks, a change included,
/// and comes back as it is. An author may say otherwise, and the library takes its word.
#[derive(Clone, Copy, Debug)]
struct PassCall {
    /// What the fixture is said to hold afterwards.
    next: Pass,
    /// The controller it is said to ask.
    asks: Hash,
    /// Whether its entry is said to answer a caller that is changed.
    answers_change: bool,
}

impl Pass {
    /// Fund a fixture output that names `named` and return it verified.
    fn open(tag: u8, named: Hash) -> Live<Self> {
        let state = Self { named };
        let funding = Coin::funding(tag, 5, RESERVE + FEE);
        let tx = state.genesis(&funding, InputSigScript::ordinary(), RESERVE, &[]).unwrap();
        state.verify_genesis(&tx).unwrap()
    }

    /// The way through the fixture as it is: it asks the controller it names, answers a change and
    /// comes back as it is.
    fn honest(&self) -> PassCall {
        PassCall { next: *self, asks: self.named, answers_change: true }
    }
}

impl Controller for Pass {
    fn values(&self) -> BTreeMap<String, ArtifactValue> {
        state! { named: self.named.as_bytes() }
    }

    fn app() -> kaa_core_devkit::Result<&'static Artifact> {
        Ok(pass_policy())
    }

    const ACTOR: &'static str = PASS;
    const ARTIFACT: &'static str = "";
}

impl Policy for Pass {
    fn entry(_call: &PassCall) -> &'static str {
        "pass"
    }

    fn arguments(&self, _call: &PassCall) -> kaa_core_devkit::Result<Vec<ArtifactValue>> {
        Ok(vec![])
    }

    fn next_state(&self, call: &PassCall) -> Self {
        call.next
    }

    fn asks(&self, call: &PassCall) -> kaa_core_devkit::Result<Hash> {
        Ok(call.asks)
    }

    fn answers_change(call: &PassCall) -> bool {
        call.answers_change
    }

    fn names(&self) -> Vec<Hash> {
        vec![self.named]
    }

    type Call = PassCall;
}

/// The fixture as a policy: what its author hands to the library of whatever signs.
trait PassTestExt {
    /// The fixture on a path, as it is ([`Pass::honest`]).
    fn policy(&self) -> PolicyCall;
}

impl PassTestExt for Live<Pass> {
    fn policy(&self) -> PolicyCall {
        self.call(self.state.honest()).unwrap()
    }
}

/// An account behind `depth` fixture controllers, the last of which names a one-time-signature
/// sigscheme on `chain`, with one coin of 10 KAS.
struct Behind {
    account: Live<Account>,
    passes: Vec<Live<Pass>>,
    sigscheme: Live<Ots>,
    coin: Coin,
}

fn behind(tag: u8, depth: u8, chain: &Chain) -> Behind {
    let sigscheme = open_ots(tag, chain.head());
    let mut named = sigscheme.id;
    let mut passes = Vec::new();
    for level in 0..depth {
        let pass = Pass::open(tag + level, named);
        named = pass.id;
        passes.insert(0, pass);
    }
    let account = fund_account(tag, named);
    let coin = deposit(account.id, tag, 10 * KAS);
    Behind { account, passes, sigscheme, coin }
}

impl Behind {
    fn path(&self) -> Vec<PolicyCall> {
        self.passes.iter().map(PassTestExt::policy).collect()
    }

    /// The whole coin paid out, less the fee.
    fn payment(&self, chain: &Chain) -> Plan {
        (spend(
            &self.account,
            &self.sigscheme,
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
    let chain = Chain::new(0x10, 3);
    let scene = behind(0x11, 1, &chain);
    let plan = scene.payment(&chain);
    // One policy: the controller that signs moves one place back, and so does everything behind it.
    assert_eq!((plan.sigscheme_index(), plan.first_free()), (2, 3));
    let tx = signed(&plan, chain.key(0));
    let entries = plan.entries();
    assert_eq!(entries.len(), 4);
    tx.assert_accepted(&entries);

    // In the builder's order each comes back at the output with the index of its input.
    let (account, sigscheme) = plan.successors(&tx).unwrap();
    assert_eq!(account.state, scene.account.state);
    assert_eq!(sigscheme.coin.outpoint.index, 2);
    assert_eq!(sigscheme.state.public_key, chain.after(0));
    sigscheme.check().unwrap();
    let policy = &plan.path[0];
    let again = scene.passes[0].successor(&scene.passes[0].state, &tx).unwrap();
    assert_eq!(again.coin, policy.successor(&tx).unwrap());
    assert_eq!(again.coin.utxo, policy.coin().utxo);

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
        .path(vec![again.policy()])
        .sigscheme(sigscheme)
        .next_state(Ots { public_key: chain.after(1) })
        .coins(vec![])
        .outputs(vec![]);
    // Nothing pays a fee here, so only the scripts are asked.
    (signed(&next, chain.key(1))).assert_accepted(&next.entries());
}

#[test]
fn the_controller_signs_from_behind_two_policies() {
    let chain = Chain::new(0x20, 2);
    let scene = behind(0x21, 2, &chain);
    let plan = scene.payment(&chain);
    assert_eq!((plan.sigscheme_index(), plan.first_free()), (3, 4));
    let tx = signed(&plan, chain.key(0));
    assert_eq!(tx.inputs.len(), 5);
    tx.assert_accepted(&plan.entries());

    // The account finds the first policy by its covenant ID, and each policy finds the controller
    // it names the same way. No script fixes the order: it is the library's. With the two policies
    // exchanged the library refuses the plan.
    let mut swapped = plan.clone();
    swapped.path.swap(0, 1);
    assert_refused!(
        swapped.message(),
        DevkitError::NotNamed(id) if id == swapped.path[0].id()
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
    let signature = chain.key(0).sign(&sighash(&tx, &entries, 3));
    let sign = |tx: &mut Transaction, caller_ref: CallerRef| {
        let state = &scene.sigscheme.state;
        put_witness_asked(tx, 3, state, chain.after(0), &signature, &caller_ref)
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
    let chain = Chain::new(0x30, 2);
    let scene = behind(0x31, 1, &chain);
    let plan = scene.payment(&chain);
    let honest = signed(&plan, chain.key(0));
    let entries = plan.entries();
    honest.assert_accepted(&entries);

    // A relayer takes the signed transaction and changes the policy's successor: another script, or
    // another value with the difference added to the payment. The policy has its own rules against
    // both. The controller that signs refuses as well, and that is the point: it does not rely on a
    // script it has never seen.
    let elsewhere = Pass::open(0x38, scene.sigscheme.id);
    let mut renamed = honest.clone();
    renamed.outputs[1].script_public_key =
        Pass { named: elsewhere.id }.script_public_key().unwrap();
    renamed.assert_rejected(&entries, plan.sigscheme_index());

    let mut drained = honest.clone();
    drained.outputs[1].value -= KAS;
    drained.outputs[plan.first_free()].value += KAS;
    drained.assert_rejected(&entries, plan.sigscheme_index());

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
    replaced.assert_rejected(&other_entries, plan.sigscheme_index());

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
    let chain = Chain::new(0x40, 2);
    let scene = behind(0x41, 1, &chain);
    let mut minter = Minter::launch(0x48);
    let held = minter.mint(
        0x49,
        kaa_core_devkit::kcc20::TokenState::held_by(scene.account.id, 500, Token::EXTENSION),
    );
    let bob = [0xb2; 32];
    let kept = kaa_core_devkit::kcc20::TokenState::held_by(scene.account.id, 200, Token::EXTENSION);
    let mut plan = (spend(
        &scene.account,
        &scene.sigscheme,
        chain.after(0),
        vec![scene.coin.clone()],
        vec![change_at(scene.account.id, 10 * KAS - 3 * FEE - TokenOutput::SOMPI)],
    ))
    .path(scene.path());
    plan.transfers = vec![Transfer {
        token: Token::reference(),
        inputs: vec![held],
        outputs: vec![TokenOutput::of(TokenState::key_held(&bob, 300)), TokenOutput::of(kept)],
    }];
    let tx = plan.assemble_relayable(&signature(&plan, chain.key(0))).unwrap();
    // The account, the policy, the controller, the coin and the token.
    assert_eq!(tx.inputs.len(), 5);
    tx.assert_accepted(&plan.entries());

    // A token held at the address points at a coin at the account's address. The first coin stands
    // one input further back behind a policy, and the token's witness follows it there.
    let scene = behind(0x44, 1, &chain);
    let at_address =
        kaa_core_devkit::kcc20::TokenState::held_at(scene.account.id, 500, Token::EXTENSION)
            .unwrap();
    let held = minter.mint(0x4a, at_address);
    let mut plan = (spend(
        &scene.account,
        &scene.sigscheme,
        chain.after(0),
        vec![scene.coin.clone()],
        vec![change_at(scene.account.id, 10 * KAS - 3 * FEE)],
    ))
    .path(scene.path());
    plan.transfers = vec![Transfer {
        token: Token::reference(),
        inputs: vec![held],
        outputs: vec![TokenOutput::of(TokenState::key_held(&bob, 500))],
    }];
    assert_eq!(plan.first_free(), 3);
    let tx = plan.assemble_relayable(&signature(&plan, chain.key(0))).unwrap();
    assert_eq!(tx.inputs.len(), 5);
    tx.assert_accepted(&plan.entries());
}

// ---------------------------------------------------------------------------
// What the library sees, and what only a script sees
// ---------------------------------------------------------------------------

#[test]
fn the_library_refuses_what_it_can_see_is_wrong_with_a_path() {
    let chain = Chain::new(0x50, 2);
    let scene = behind(0x51, 1, &chain);
    scene.payment(&chain).message().unwrap();

    // No path, although the account names the policy.
    let direct = scene.payment(&chain).path(vec![]);
    assert_refused!(direct.message(), DevkitError::NotNamed(id) if id == scene.sigscheme.id);

    // A path that starts with a controller the account does not name.
    let other = Pass::open(0x58, scene.sigscheme.id);
    let astray = scene.payment(&chain).path(vec![other.policy()]);
    assert_refused!(astray.message(), DevkitError::NotNamed(id) if id == other.id);

    // The same controller twice.
    let mut twice = scene.payment(&chain);
    twice.path.push(scene.passes[0].policy());
    assert_refused!(
        twice.message(),
        DevkitError::ControllerTwice(id) if id == scene.passes[0].id
    );

    // A policy whose output is not of the covenant it claims.
    let forged = Live { coin: Coin::ordinary(0x59, RESERVE), ..scene.passes[0].clone() };
    assert_refused!(
        forged.call(forged.state.honest()),
        DevkitError::WrongCovenant(id) if id == scene.passes[0].id
    );

    // A policy that comes back under another script than it has is changed, and the library has no
    // objection: the signature covers the successor. This fixture has no entry that changes it, so
    // its own script refuses the transaction.
    let renaming = PassCall { next: Pass { named: other.id }, ..scene.passes[0].state.honest() };
    let mut changing = scene.payment(&chain);
    changing.path[0] = scene.passes[0].call(renaming).unwrap();
    assert!(changing.path[0].changed());
    let message = changing.message().unwrap();
    assert!(changing.assemble(&chain.key(0).sign(&message.sighash)).is_err());

    // A path in front of a controller the account names itself.
    let (account, sigscheme) = open_account(0x5a, chain.head());
    let needless =
        spend(&account, &sigscheme, chain.after(0), vec![], vec![]).path(vec![other.policy()]);
    assert_refused!(needless.message(), DevkitError::NotNamed(id) if id == other.id);
}

#[test]
fn the_library_refuses_a_policy_that_is_asked_about_a_change_and_answers_none() {
    // A policy may say that the entry its witness takes answers no caller that is changed, as the
    // spend entry of a recovery policy does. The fixture's own script passes on what every caller
    // asks, so each refusal here is the library's alone, and the same plans without the flag pass
    // in the script engine.
    let chain = Chain::new(0x60, 4);
    let scene = behind(0x61, 2, &chain);
    let unanswering = |mut plan: Plan, at: usize| {
        let pass = &scene.passes[at];
        plan.path[at] =
            pass.call(PassCall { answers_change: false, ..pass.state.honest() }).unwrap();
        plan
    };
    let signed = |plan: &Plan| plan.assemble(&chain.key(0).sign(&plan.message().unwrap().sighash));
    let caller_refs = |tx: &Transaction| -> Vec<Vec<u8>> {
        (1..=3).map(|index| tx.inputs[index].signature_script[..3].to_vec()).collect()
    };

    // The account comes back as it was: nobody is asked about a change.
    for at in [0, 1] {
        unanswering(scene.payment(&chain), at).message().unwrap();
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
    let moving = scene.payment(&chain).change_controller(scene.sigscheme.id);
    for at in [0, 1] {
        assert_refused!(
            unanswering(moving.clone(), at).message(),
            DevkitError::PolicyAnswersNoChange(policy) if policy == at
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
    assert_refused!(unanswering(closing, 0).message(), DevkitError::PolicyAnswersNoChange(0));

    // The first policy is changed: the second is asked about a change, and the first is not. The
    // fixture's own script has no entry that changes it, so this plan is not run.
    let first = &scene.passes[0];
    let next = Pass { named: Hash::from_bytes([0x6f; 32]) };
    let renaming = PassCall { next, ..first.state.honest() };
    let mut changed = scene.payment(&chain);
    changed.path[0] = first.call(PassCall { answers_change: false, ..renaming }).unwrap();
    changed.message().unwrap();
    changed.path[0] = first.call(renaming).unwrap();
    assert_refused!(unanswering(changed, 1).message(), DevkitError::PolicyAnswersNoChange(1));
}

#[test]
fn the_journal_runs_a_path_before_it_binds_a_key() {
    // What a policy names the library reads only as far as the policy says it: it does not know
    // what the policy is. A policy that says it asks for a controller the spend does not hold is
    // refused before anything is signed. One whose author says otherwise than its script does
    // refuses the transaction in the script engine, and the journal runs the whole transaction
    // there before it binds a one-time key.
    let directory = tempfile::tempdir().unwrap();
    let journal =
        Journal::create_with_master(&directory.path().join("path.journal"), 4, [0x6a; 32]).unwrap();
    let sigscheme = open_ots(0x61, journal.head());
    let stranger = open_ots(0x62, Chain::new(0x68, 2).head());

    // The account names a policy that names the stranger's controller. The policy says what it asks
    // for, and the library refuses: the stranger's controller is not the one that signs.
    let astray = Pass::open(0x63, stranger.id);
    let account = fund_account(0x63, astray.id);
    let coin = deposit(account.id, 0x63, 10 * KAS);
    let next_public_key = journal.next_public_key(journal.head(), None).unwrap();
    let said =
        (spend(&account, &sigscheme, next_public_key, vec![coin], vec![pay(10 * KAS - FEE)]))
            .path(vec![astray.policy()]);
    assert_refused!(said.message(), DevkitError::PolicyAsksElsewhere(0));
    // A policy whose author says it asks for the controller that signs, which its script does not:
    // the library takes the author's word and has no objection of its own.
    let claimed = PassCall { asks: sigscheme.id, ..astray.state.honest() };
    let plan = said.clone().path(vec![astray.call(claimed).unwrap()]);
    plan.message().unwrap();
    assert!(journal.authorize(&plan).is_err());
    assert!(!journal.status(None).unwrap().bound);
    // Signed anyway, by a copy of the journal that runs nothing first: the assembly refuses to
    // build the transaction, because it runs what it builds. Built by hand, the policy is the one
    // input that refuses.
    let careless =
        Journal::create_with_master(&directory.path().join("copy.journal"), 4, [0x6a; 32]).unwrap();
    let signature = careless.sign(&plan).unwrap();
    assert!(careless.status(None).unwrap().bound);
    assert!(plan.assemble(&signature).is_err());
    let layout = Raw::honest(&plan.clone().path(vec![]));
    let mut inputs = vec![
        Input {
            coin: account.coin.clone(),
            signature_script: account.state.signature_script(Keep).to_vec(),
        },
        Input {
            coin: astray.coin.clone(),
            signature_script: astray.policy().signature_script(&caller_at(0, false)),
        },
        Input {
            coin: sigscheme.coin.clone(),
            signature_script: signature_script(
                &sigscheme.state,
                &caller_at(1, false),
                next_public_key,
                &signature,
            )
            .unwrap(),
        },
    ];
    inputs.extend(layout.extras.iter().cloned());
    let (tx, entries) = raw(&inputs, &plan.unsigned().unwrap().outputs);
    assert_eq!(entries, plan.entries());
    tx.assert_rejected(&entries, 1);
    for index in [0, 2, 3] {
        tx.run(&entries, index).unwrap();
    }

    // A policy that names this controller: the journal signs.
    let leading = Pass::open(0x64, sigscheme.id);
    let account = fund_account(0x64, leading.id);
    let coin = deposit(account.id, 0x64, 10 * KAS);
    let plan =
        (spend(&account, &sigscheme, next_public_key, vec![coin], vec![pay(10 * KAS - FEE)]))
            .path(vec![leading.policy()]);
    let authorized = journal.authorize(&plan).unwrap();
    authorized.transaction.assert_accepted(&plan.entries());
    assert!(journal.status(None).unwrap().bound);
}

// ---------------------------------------------------------------------------
// The fixture
// ---------------------------------------------------------------------------

const PASS: &str = "kaa_pass_fixture::Pass";
