# The recovery policy

The recovery policy is an example
[policy](../../../README.md#two-kinds-of-controller). It names a spend
controller and a recovery controller, holds no key and checks no
signature. Payments go through the spend controller. When the spend
controller can sign no more, the recovery controller installs a new
one, and the account keeps its ID, its address and everything it
holds. The root README
[introduces it](../../../README.md#the-recovery-policy). The crate
`kaa-examples-policy-recovery-contract` holds its script and the library
that hands it to a signing library ([layout](#layout)).

## How it works

### Two paths

The recovery policy holds two names: in its **spend slot** the covenant
ID of its spend controller, in its **recovery slot** that of its
recovery controller. It asks one of them, the way an account asks its
controller: that controller is among the inputs, and its witness starts
with the
[reference](../../../core/account/README.md#the-caller-reference) to the
policy. It has one path for each:

| | Spend path | Recovery path |
| --- | --- | --- |
| Asks | the spend controller | the recovery controller |
| Answers | a caller that is only spent | every caller |
| Asks about | a spend | a change, if its caller is changed or it comes back holding other names, and a spend otherwise |
| Comes back | as it was: both names | holding the two names its witness gives |
| Its value | is the spend controller's to decide | is the recovery controller's to decide |
| The rest of the transaction | is not looked at | is not looked at |

The **caller** is whatever names the policy: the account, or a recovery
policy above it. The witness picks the path, so anybody can pick either.
That gives nothing away: the policy approves nothing, and the controller
it asks decides. A name is a covenant ID, so an output of the same
script in another lineage opens nothing.

**The spend path holds the account.** The policy's witness starts with
the reference to the account that names it: the account's script
requires that. The reference says whether the account is changed, that
is, comes back naming another controller or closes, and the spend path
answers only an account that is only spent. So whoever holds the spend
controller pays out what the account holds, but cannot move the account
away from its recovery controller, nor close it, nor change the policy.

**The recovery path checks nothing else.** A transaction on it may
install any two names, move the account to another controller, close it
and pay out what the account holds. One that changes the names is a
[repair](../../../README.md#the-recovery-policy), and the account need
not be in it. Whoever the recovery controller answers about a change
holds the account.

**What a slot takes.** A slot can name any output. These are meant:

| In the slot | The path that names it |
| --- | --- |
| A sigscheme | opens when the sigscheme accepts the transaction |
| Another recovery policy | opens when that policy answers: about a spend on either of its paths, about a change on its recovery path alone |
| In the recovery slot, no recovery controller yet (`Recovery::NotYet`) | opens beside the spend controller |
| In the recovery slot, no recovery controller ever (`Recovery::Never`) | never opens |

**No recovery controller.** The two last rows need nothing of the
script, only a choice of what the recovery slot holds. Not yet, the slot
holds the spend controller's own ID, so the spend controller opens both
paths. Through the recovery path it names a recovery controller when it
has one, and until then it holds the account as fully as a recovery
controller would. Never, the slot holds zero. No input carries covenant
ID zero, not even an ordinary coin, so the recovery path never opens and
the two names never change. The library names zero and the spend
controller's ID in the recovery slot only through these two names, so
that neither is written there by accident.

An output among the inputs shows that it is there, not that its owner
agreed to the transaction. So a sigscheme in a slot must authenticate
everything the transaction does with what the account holds
([what a controller owes](../../../core/account/docs/controllers.md#what-a-controller-owes)).
A recovery policy in a slot leaves that to the controllers it names in
turn, down to the last level.

[docs/policy.md](docs/policy.md) goes through the script rule by rule.

### Chains of recovery

A recovery policy in the recovery slot is a level below. What it does
depends on what it is asked:

- **Asked about a spend**, it takes its spend path. That is the case
  when the level above takes its recovery path and comes back as it was,
  for an account that is only spent. So the spend controller of the
  level below pays from the account, and changes nothing: not the
  account, not the level above, not its own level.
- **Asked about a change**, it takes its recovery path, the one that
  answers, and asks its own recovery controller about a change in turn.
  So a change to the account or to any level is asked all the way down,
  and the recovery controller of the last level decides it.

Each level adds one more controller that spends, for when those above it
can sign no more. One controller changes things: the recovery controller
of the last level. It repairs every level in one transaction, moves the
account and closes it. A last level that names no recovery controller
yet leaves all of that to its spend controller. One that names none,
ever, makes a chain that nothing changes: its spend controllers pay, and
no name is ever replaced.

![A chain of two levels. Level 1 names a one-time-signature sigscheme for spending and level 2 for recovery, and level 2 names a second sigscheme for spending and a third for recovery. Beside it, the inputs of a payment by the spend controller of level 2 and of a repair of level 1 by the recovery controller of level 2.](docs/images/repair.svg)

A level is asked only by the level that names it, so a path leaves out
no level: the controller that signs is reached through every level
above its own. A lower level is repaired without the account and
without the levels above it. They name it by its covenant ID, which a
repair does not change.

## Using it

A signing library signs every transaction through `Spend` of
[kaa-devkit-argent](../../../devkit/argent/README.md), and this crate hands the
recovery policy to that spend as a `Policy`.

| Item | What it is |
| --- | --- |
| `RecoveryPolicy`, `Recovery` | What a recovery policy holds, the two names: `spend`, a covenant ID, and `recovery`, a recovery controller's covenant ID (`Recovery::Controller`) or none, not yet or never. `recovery_id` gives the ID the slot holds. `RecoveryPolicy` is a `Controller` of kaa-devkit-argent: `RecoveryPolicy::genesis` builds its opening, and `RecoveryPolicy::verify_genesis` checks one and gives its output, a `Live<RecoveryPolicy>`, whose `successor` (`LiveExt`) finds it in a transaction that spent it. `RecoveryPolicy::artifact` reads the compiled script the crate ships: the app a kit is built over, with the apps of the controllers in the slots. `spend_signature_script` and `recovery_signature_script` give the two signature scripts, each for the reference to the policy's caller, for a transaction built by hand. |
| `RecoveryPolicyExt::on_spend_path` | A live recovery policy on its spend path: for a payment by its spend controller. |
| `RecoveryPolicyExt::on_recovery_path` | A live recovery policy on its recovery path, coming back holding the names given: new ones for a repair, or the ones it holds, to pass a spend on to the level below. |
| `Error` | Why the library refuses the names a policy holds, or its recovery path. The kit carries it as `Error::Controller` of kaa-devkit-argent, whose `controller_ref` gives it back. |

1. **Open.** Open the controllers it names first, since it holds their
   IDs. Then open the recovery policy and verify the opening. An account
   opened afterwards names it. An account that already exists moves
   behind it in a transaction its present controller signs, and keeps
   its ID and its address.
2. **Pay.** The spend's path is the policy that
   `RecoveryPolicyExt::on_spend_path` makes. The spend lays in the
   account, the policy, the sigscheme that signs and the coins, in that
   order, and writes each controller the reference to the input before
   it.
3. **Pay with the spend controller of a lower level.** The path is one
   entry for each level down to that one:
   `RecoveryPolicyExt::on_recovery_path` with the names it holds for
   every level above, then `RecoveryPolicyExt::on_spend_path` of the
   level whose spend controller signs.
4. **Repair.** The path is `RecoveryPolicyExt::on_recovery_path` for every
   level down to the last, with new names for each level that is
   changed and the names it holds for the others. The recovery
   controller of the last level signs. The same path moves or closes
   the account.

```rust
// policy, signing: the compiled apps of this crate and of kaa-examples-sigscheme-ots-contract
// level1, level2: two levels of a chain, each a Live<RecoveryPolicy>; the account names level 1
// next: the RecoveryPolicy level 1 holds after the repair
let kit = Kit::new(&[&policy, &signing])?;
let payment = vec![level1.on_spend_path(&kit)?];
let fallback = vec![level1.on_recovery_path(&kit, &level1.state)?, level2.on_spend_path(&kit)?];
let repair = vec![level1.on_recovery_path(&kit, &next)?, level2.on_recovery_path(&kit, &level2.state)?];

// sigscheme, wallet: level 1's spend controller and its journal, as in kaa-examples-sigscheme-ots-wallet
let spend = Spend::new(&account, &sigscheme, wallet.next(&sigscheme.state)?).path(payment).coins(coins);
// `fallback` is signed by level 2's spend controller, `repair` by its recovery controller.
```

What the libraries refuse before anything is signed:

- `RecoveryPolicyExt::on_spend_path` and
  `RecoveryPolicyExt::on_recovery_path` refuse a recovery policy that is
  not the live output it claims to be: another covenant ID than its
  output carries, or other names than its script holds.
- `RecoveryPolicy::check` refuses names that cannot be the two
  controllers of the policy: zero for spending, zero or the spend
  controller as a recovery controller, which have names of their own,
  and the policy's own ID. `RecoveryPolicy::genesis`,
  `RecoveryPolicy::verify_genesis` and
  `RecoveryPolicyExt::on_recovery_path` run it.
  `RecoveryPolicyExt::on_recovery_path` refuses a policy whose recovery
  path never opens.
- The spend refuses what
  [kaa-core-account](../../../core/account/docs/security.md#what-the-library-refuses)
  lists, among it a policy on its spend path that is asked about a
  change.

The walkthrough `cargo run -p kaa-examples-policy-recovery-contract --example chain`
opens an account that names a one-time-signature sigscheme directly and
moves it behind two levels. It pays through level 1, pays with the
spend controller of level 2 once that of level 1 is lost, and has the
recovery controller of level 2 repair both levels. Every key is a public
demo value, and nothing is submitted anywhere.

## What it costs

With the one-time-signature sigscheme in every spend slot, as the
walkthrough prints them:

| Transaction | Inputs | Bytes |
| --- | ---: | ---: |
| A payment by an account that names the sigscheme directly | 3 | 2,607 |
| The same payment behind a recovery policy | 4 | 3,033 |
| The same payment by the spend controller of level 2 | 5 | 3,525 |
| The recovery controller of level 2 repairs level 1 | 5 | 3,539 |

Bytes are the estimated serialized size. The recovery policy adds 426
bytes to a payment, whatever stands in its recovery slot, and each
level between the account and the one whose controller signs adds 492.
Its script is 274 bytes. Its witness is 285 bytes on its spend path and
351 on its recovery path, which carries the two names. It runs 720
script units on its spend path and 2,311 to 2,313 on its recovery path.
Most of the rest is the sigscheme that signs.

## Limits

- **No delay and no veto.** Whoever holds the recovery controller of the
  last level holds the account, and the spend controller of every level
  spends what the account holds
  ([who holds what](docs/security.md#who-holds-what)).
- **One controller changes things.** The spend controller of a lower
  level replaces no name, its own level's included. With the recovery
  controller of the last level lost, a chain keeps its names for good.
- **Nothing checks what a new name leads to** outside the spend.
  Whoever signs a repair has to know what each new name is the ID of.
- **A repair without the account is built by hand** from the two
  witnesses, and no signing journal runs it before it binds a key.
- **Nothing repairs a chain whose last level names no recovery
  controller, ever.** No level of it is ever changed, and the account
  never moves.
- **One controller answers one caller in a transaction.** Two accounts
  behind one recovery policy, or two policies that name one sigscheme,
  never act in one transaction.
- **Only the recovery path closes the account.** The spend path answers
  no account that is changed, so a spend controller closes the account
  only while the policy names no recovery controller yet.
- **The policy never closes.** Both paths bring it back as one output
  of its script, so it holds some value for as long as it lives. How
  much is for the controller it asks to decide.

[docs/security.md](docs/security.md) says what is established, what is
assumed and what is not verified.

## Layout

The example is two crates. The policy holds no key, so no crate here
holds a secret.

| Crate | What it holds |
| --- | --- |
| [`contract/`](contract), `kaa-examples-policy-recovery-contract` | The script, what the policy holds, and the policy as a part of a spend's path. |
| [`testing/`](testing), `kaa-examples-policy-recovery-testing` | What its tests share. Test keys only. |

| Path | What it holds |
| --- | --- |
| [`contract/policy.ag`](contract/policy.ag) | The script. |
| [`contract/generated/`](contract/generated/) | What the pinned Argent compiler writes for it, checked in: the Silverscript, and `artifact.json`, the compiled app the crate ships. `KAA_UPDATE_GENERATED=1 cargo test -p kaa-examples-policy-recovery-contract --test generated` rewrites both. |
| [`contract/src/lib.rs`](contract/src/lib.rs) | What the crate exports. |
| [`contract/src/recovery_policy.rs`](contract/src/recovery_policy.rs) | `RecoveryPolicy`. |
| [`contract/src/recovery_policy_ext.rs`](contract/src/recovery_policy_ext.rs) | `RecoveryPolicyExt`. |
| [`contract/src/recovery.rs`](contract/src/recovery.rs) | `Recovery`: what the policy names in its recovery slot. |
| [`contract/src/error.rs`](contract/src/error.rs) | `Error`: the names and the path the library refuses. |
| [`contract/tests/paths.rs`](contract/tests/paths.rs) | The two paths, with an open controller of [kaa-testing](../../../testing/README.md), which checks nothing, in each slot. |
| [`contract/tests/chain.rs`](contract/tests/chain.rs) | Chains of three levels with open controllers, and what the policy costs. |
| [`contract/tests/callers.rs`](contract/tests/callers.rs) | The inputs of a payment in every order with the one-time-signature sigscheme in the slots, and one key chain named by two controllers. |
| [`contract/tests/signed_paths.rs`](contract/tests/signed_paths.rs), [`contract/tests/signed_chain.rs`](contract/tests/signed_chain.rs) | The two paths and a chain with the one-time-signature sigscheme in the slots, and what the libraries refuse. |
| [`contract/tests/generated.rs`](contract/tests/generated.rs) | The checked-in Silverscript, the entries and the script size. |
| [`contract/tests/keys/`](contract/tests/keys/) | The controllers and levels of the signing tests, over the key chains of `kaa-examples-sigscheme-ots-testing`. |
| [`contract/examples/chain.rs`](contract/examples/chain.rs) | The walkthrough. |
| [`testing/src/lib.rs`](testing/src/lib.rs) | Openings, the scene of one account behind one policy with open controllers in its slots, and transactions laid out by hand. Never name an open controller in a real account or slot: it gives the account to anybody. |
| [`docs/policy.md`](docs/policy.md) | The script rule by rule, where the policy stands, and how it is opened. |
| [`docs/security.md`](docs/security.md) | What the policy guarantees, what it leaves to the slots, the evidence, the assumptions, and what is not verified. |
