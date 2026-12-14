# kaa-examples-policy-recovery

The recovery policy is an example
[policy](../../../README.md#two-kinds-of-controller). It names a spend
controller and a recovery controller, holds no key and checks no
signature. Payments go through the spend controller. When the spend
controller can sign no more, the recovery controller installs a new
one, and the account keeps its ID, its address and everything it
holds. The root README
[introduces it](../../../README.md#the-recovery-policy). This
crate holds its script and the library that hands it to a signing
library.

## How it works

### Two paths

The recovery policy holds two names: in its **spend slot** the covenant
ID of its spend controller, in its **recovery slot** that of its
recovery controller. It is spent only beside the output one of them
names, and it has one path for each:

| | Spend path | Recovery path |
| --- | --- | --- |
| Spent beside | the spend controller | the recovery controller |
| Comes back | as it was: both names and its value | holding the two names its witness gives, with its value |
| The input right before it | comes back with the script it had | is not looked at |
| The rest of the transaction | is not looked at | is not looked at |

The witness picks the path, so anybody can pick either. That gives
nothing away: the policy approves nothing, and the controller it is
spent beside decides. A name is a covenant ID, so an output of the same
script in another lineage opens nothing.

**The spend path holds the account.** The account asks for the
controller it names at the input right after it, so on a payment the
account stands right before the policy. The spend path requires that
the input right before the policy comes back with the script it had.
That rule is called the pin. The account's script holds the ID of the
controller it names, so the account comes back still naming the policy.
Whoever holds the spend controller pays out what the account holds, but
cannot move the account away from its recovery controller. At input 0
nothing stands before the policy, and the pin asks for nothing.

**The recovery path checks nothing else.** A transaction on it, a
[repair](../../../README.md#the-recovery-policy), may install any
two names, move the account to another controller and pay out what the
account holds. The account need not be in the transaction at all.
Whoever can open the recovery path holds the account.

**What a slot takes.** A slot can name any output. These are meant:

| In the slot | The path that names it |
| --- | --- |
| A sigscheme | opens when the sigscheme accepts the transaction |
| Another recovery policy | opens when that policy is spent, on either of its paths |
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

A recovery policy in the recovery slot is a level below. A level's
recovery path opens whenever the level below is among the inputs, and
the level below is spent only beside a controller it names. So any
level whose spend controller still signs repairs every level above it,
in one transaction. A last level that names no recovery controller,
ever, ends the chain: nothing repairs it. One that names none yet can
name another level later.

![A chain of three levels, each naming a one-time-signature sigscheme for spending and the level below for recovery, the last naming no recovery controller. Beside it, the inputs of two repairs: level 2 repairs level 1, and level 3 repairs levels 1 and 2.](docs/images/repair.svg)

The spend controller of every lower level is a key to the account. The
account stands right before the level it names, the one being repaired,
so a lower level holds no account, and a repair through it may also
move the account.

## Using it

The library knows no sigscheme. A signing library assembles every
transaction with the spend builder of
[kaa-devkit-argent](../../../devkit/argent/README.md), and this crate hands the
recovery policy to that builder as a `Policy`.

| Item | What it is |
| --- | --- |
| `Scripts` | The compiled script. `Scripts::kit` makes a `Kit` of kaa-devkit-argent that also holds the apps of the controllers in the slots. |
| `RecoverableState`, `Recovery` | The two names: `spend`, a covenant ID, and `recovery`, a recovery controller's covenant ID (`Recovery::Controller`) or none, not yet or never. `recovery_id` gives the ID the slot holds. |
| `Recoverable` | The live output of a recovery policy, a `Controller` of kaa-devkit-argent. `Recoverable::genesis` builds its opening, `Recoverable::verify_genesis` checks one, `Recoverable::successor` finds it in a transaction that spent it. |
| `Recoverable::spend_policy` | The recovery policy on its spend path, for a payment. |
| `Recoverable::recovery_policy` | The recovery policy on its recovery path, coming back holding new names, for a repair. |
| `Recoverable::unlock_spend`, `Recoverable::unlock_recovery` | The two witnesses, for a transaction built by hand. |

1. **Open.** Open the controllers it names first, since it holds their
   IDs. Then open the recovery policy and verify the opening. An account
   opened afterwards names it. An account that already exists moves
   behind it in a transaction its present controller signs, and keeps
   its ID and its address.
2. **Pay.** The spend's path is the policy that
   `Recoverable::spend_policy` makes. The builder lays out the account,
   the policy, the sigscheme that signs and the coins, in that order.
3. **Repair.** The path is the policy that
   `Recoverable::recovery_policy` makes, followed by the spend policy of
   the level below when a recovery policy stands in the recovery slot,
   one entry for each level the repair passes. The spend is marked as a
   repair with `Spend::repair(true)`: the builder signs for a policy that
   comes back changed only in a spend marked so.

```rust
// scripts, signing: the compiled scripts of this crate and of kaa-examples-sigscheme-ots
// level1, level2: two levels of a chain, each a Recoverable; the account names level 1
// next: the RecoverableState level 1 holds after the repair
let rec = scripts.kit(&framework, &[&signing.ots])?;
let payment = vec![level1.spend_policy(&rec)?];
let repair = vec![level1.recovery_policy(&rec, &next)?, level2.spend_policy(&rec)?];

// signer, previous: level 1's spend controller and its next guard, as in kaa-examples-sigscheme-ots
let spend = account.spend(signer, OtsState { guard: previous }).path(payment).coins(coins).outputs(outputs);
// A repair takes `repair` as its path, is signed by level 2's spend controller, and adds `.repair(true)`.
```

What the libraries refuse before anything is signed:

- `Recoverable::spend_policy` and `Recoverable::recovery_policy` refuse
  a recovery policy that is not the live output it claims to be:
  another covenant ID than its output carries, or other names than its
  script holds.
- `RecoverableState::check` refuses names that cannot be the two
  controllers of the policy: zero for spending, zero or the spend
  controller as a recovery controller, which have names of their own,
  and the policy's own ID. `Recoverable::genesis`,
  `Recoverable::verify_genesis` and `Recoverable::recovery_policy` run
  it. `Recoverable::recovery_policy` refuses a policy whose recovery
  path never opens.
- The spend builder refuses what
  [kaa-core-account](../../../core/account/docs/security.md#what-the-library-refuses)
  lists, among it a changed policy in a spend not marked as a repair.

The walkthrough `cargo run -p kaa-examples-policy-recovery --example chain`
opens an account that names a one-time-signature sigscheme directly,
moves it behind three levels, pays through level 1, and has level 2 and
then level 3 repair the levels above. Every key is a public demo value,
and nothing is submitted anywhere.

## What it costs

With the one-time-signature sigscheme in every spend slot, as the
walkthrough prints them:

| Transaction | Inputs | Bytes |
| --- | ---: | ---: |
| A payment by an account that names the sigscheme directly | 3 | 9,450 |
| The same payment behind a recovery policy | 4 | 9,835 |
| Level 2 repairs level 1 | 5 | 10,234 |
| Level 3 repairs levels 1 and 2 | 6 | 10,685 |

Bytes are the estimated serialized size. The recovery policy adds 385
bytes to a payment, whatever stands in its recovery slot, and each
further level adds 451 bytes to a repair. Its script is 237 bytes. It
runs 718 script units on its spend path right after the account, 632
at input 0, and 2,006 on its recovery path. Nearly all the rest is the
sigscheme that signs.

## Limits

- **No delay and no veto.** Whoever holds the recovery controller, or
  the spend controller of a lower level, holds the account
  ([who holds what](docs/security.md#who-holds-what)).
- **Nothing checks what a new name leads to** outside the spend.
  Whoever signs a repair has to know what each new name is the ID of.
- **A repair without the account is built by hand** from the two
  witnesses, and no signing journal runs it before it binds a key.
- **Nothing repairs the last level** of a chain that names no recovery
  controller, ever.
- **Only the recovery path closes the account.** The spend path keeps
  the account as it was, so a spend controller closes the account only
  while the policy names no recovery controller yet.
- **The policy's value is locked** for as long as it lives: both paths
  keep it.

[docs/security.md](docs/security.md) says what is established, what is
assumed and what is not verified.

## Layout

| Path | What it holds |
| --- | --- |
| [`contracts/policy.ag`](contracts/policy.ag) | The script. |
| [`contracts/generated/`](contracts/generated/) | The Silverscript the pinned Argent compiler writes for it, checked in. `KAA_UPDATE_GENERATED=1 cargo test -p kaa-examples-policy-recovery --test generated` rewrites it. |
| [`src/lib.rs`](src/lib.rs) | What the crate exports. |
| [`src/scripts.rs`](src/scripts.rs) | `Scripts`. |
| [`src/recoverable.rs`](src/recoverable.rs), [`src/recoverable_state.rs`](src/recoverable_state.rs) | `Recoverable` and `RecoverableState`. |
| [`src/recovery.rs`](src/recovery.rs) | `Recovery`: what the policy names in its recovery slot. |
| [`tests/paths.rs`](tests/paths.rs) | The two paths, with a fixture that checks nothing in the slots. |
| [`tests/chain.rs`](tests/chain.rs) | Chains of three levels with the fixture, and what the policy costs. |
| [`tests/necessity.rs`](tests/necessity.rs) | Each `require` of the script removed in a compiled copy. |
| [`tests/relative.rs`](tests/relative.rs) | Copies with other rules in place of the pin, and why the pin is needed. |
| [`tests/pairing.rs`](tests/pairing.rs) | The inputs of a payment and of repairs in every order. |
| [`tests/signed_paths.rs`](tests/signed_paths.rs), [`tests/signed_chain.rs`](tests/signed_chain.rs) | The two paths and a chain with the one-time-signature sigscheme in the slots, and what the libraries refuse. |
| [`tests/generated.rs`](tests/generated.rs) | The checked-in Silverscript, the entries and the script size. |
| [`tests/common/`](tests/common/), [`tests/keys/`](tests/keys/), [`tests/contracts/open.ag`](tests/contracts/open.ag) | Shared helpers, the one-time-signature key chains of the signing tests, and the fixture, which checks nothing. Never name an output of it in a real account or slot: it gives the account to anybody. |
| [`examples/chain.rs`](examples/chain.rs) | The walkthrough. |
| [`docs/policy.md`](docs/policy.md) | The script rule by rule, where the policy stands, and how it is opened. |
| [`docs/security.md`](docs/security.md) | What the policy guarantees, what it leaves to the slots, the evidence, the assumptions, and what is not verified. |
