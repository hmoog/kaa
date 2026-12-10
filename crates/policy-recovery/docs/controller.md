# The recovery policy and the placeholder

This document describes the two scripts of this package rule by rule:
what each rule means, what it is for and which test shows it. It also
says what the compiler adds, where a recovery policy stands in a
transaction, in which order outputs are opened, how recovery
policies nest, and how the library of whatever signs uses one. What
the rules add up to, and what they leave open, is in
[security.md](security.md).

Every test named here runs transactions in Rusty Kaspa's script engine
with covenant rules on. That is local execution, not acceptance by a
node. Nothing was submitted to any network.

A test is named with its file. Four files put a fixture that checks
nothing in the slots:
[`tests/paths.rs`](../tests/paths.rs),
[`tests/chain.rs`](../tests/chain.rs),
[`tests/necessity.rs`](../tests/necessity.rs) and
[`tests/generated.rs`](../tests/generated.rs). Two put a real signature
scheme there:
[`tests/signed_paths.rs`](../tests/signed_paths.rs) and
[`tests/signed_chain.rs`](../tests/signed_chain.rs). The contracts are
the same in all six.

## Terms

| Term | Meaning |
| --- | --- |
| **Account**, **address** | The framework's terms. An account is a small output that names one other output by covenant ID and is spent only beside it. A coin at the account's address is spent only beside its account. See [kaa-account](../../account/docs/account.md). |
| **Type** | A script. |
| **Controller** | The live output of a type. An account names one controller. A recovery policy names two. |
| **Recovery policy** | The script of [`contracts/policy.ag`](../contracts/policy.ag), and an output of it. |
| **Name** | A covenant ID that a recovery policy holds. It holds two. |
| **Spend controller**, **recovery controller** | The two slots of a recovery policy: whatever output it names for its spend path and for its recovery path. They are not scripts of this package. |
| **Sigscheme** | A controller that checks a signature and names no other controller. It decides by itself. See [kaa-account's guide](../../account/docs/types.md#controllers-sigschemes-and-policies). |
| **Policy** | A controller that names other controllers and checks no signature. It holds no key and asks for the output it names among the inputs. A policy that wants a signature names a sigscheme. A recovery policy is one on its spend path and on its recovery path. |
| **Path** | What stands between the account and the sigscheme that signs, in the order of the inputs. Not to be confused with the spend path and the recovery path, which are the two entries of this script. |
| **Placeholder** | The script of [`contracts/closed.ag`](../contracts/closed.ag), and an output of it. It refuses every transaction. A policy that names nothing. |
| **Level** | One recovery policy in a chain of recoveries. |
| **Repair** | A transaction that takes a recovery path. |
| **Fixture** | [`tests/contracts/open.ag`](../tests/contracts/open.ag), a controller that checks nothing. It stands in the slots in `paths.rs` and `chain.rs`, in all tests of `necessity.rs` but one, and in some of `pairing.rs` and `relative.rs`, and nowhere else. |
| **Key chain** | In the test files that sign: a chain of one-time keys and the one-time-signature sigscheme of [kaa-sigscheme-ots](../../sigscheme-ots/README.md) that holds its guard. A sigscheme. |

## The recovery policy

Source: [`contracts/policy.ag`](../contracts/policy.ag), 237
bytes compiled (`the_script_sizes_are_the_recorded_ones` in
`generated.rs`). The Silverscript the compiler makes of it is checked in
as
[`contracts/generated/policy/Policy.sil`](../contracts/generated/policy/Policy.sil).

![A coin is spent only beside its account, the account only beside its recovery policy, and that controller only beside the spend controller or the recovery controller it names. On the spend path the account and the controller come back as they were. On the recovery path the controller comes back holding two new names.](images/paths.svg)

The controller holds two covenant IDs, `spend` and `recovery`, and no
key. It has two entries, one for each path. Each entry asks for one of
the two named outputs among the inputs of the transaction.

The witness picks the entry, so anybody can pick either. That gives
nothing away, because this script authorizes nothing. A path opens only
beside the output named for it, and that output decides. The source
imports nothing, and each of its two paths holds one rule that asks for
a named output (`each_app_holds_one_actor_with_the_expected_entries` in
`generated.rs`).

The source holds five `require`s, three in `spend` and two in `recover`.
`every_require_of_the_source_is_in_the_table` in `necessity.rs` counts
them against the cases of that file. Each case compiles a copy of the
contract without one rule and lays out one transaction twice. The
shipped script must refuse it at the controller's input and at no other,
and the copy must accept every input of it. Below, "removed in" names
that case.

### The spend path

The entry `spend()` takes no argument. Its three `require`s, in the order
of the source:

1. **The spend controller is among the inputs.**

   ```
   require(spend.co_spent());
   ```

   At least one input of the transaction carries the covenant ID held as
   `spend`. The input may stand anywhere. This is the whole condition of
   the path: the controller follows that output and no other.

   Shown by
   `beside_its_spend_controller_the_controller_passes_and_both_come_back_as_they_were`,
   `only_the_output_it_names_for_spending_opens_the_spend_path` and
   `the_spend_path_does_not_say_where_the_spend_controller_stands` in
   `paths.rs`. Removed in
   `without_the_spend_rule_the_spend_path_asks_for_nobody` in
   `necessity.rs`.

2. **The input right before the controller comes back with the script
   it had.**

   ```
   if (this.activeInputIndex > 0) {
       require(tx.outputs[OpAuthOutputIdx(this.activeInputIndex - 1, 0)].scriptPubKey == tx.inputs[this.activeInputIndex - 1].scriptPubKey);
   }
   ```

   An account that names this controller stands right before it: the
   account asks for its controller at the input right after its own. Its
   successor is the first output that input authorizes, the one output
   bound to it under the account ID, wherever it stands. An account's
   script holds the ID of its controller, so the account comes back
   naming this controller. Whatever speaks on the spend path cannot take
   the account away from the recovery controller. At input 0 nothing
   stands before the controller, and no account that names it can be in
   the transaction. There the rule asks for nothing.

   An input before the controller that authorizes no output is refused:
   `OpAuthOutputIdx` fails past the outputs an input authorizes, and an
   input outside every covenant authorizes none
   (`the_engine_finds_for_an_input_only_the_outputs_bound_to_it_under_its_own_covenant_id`
   in kaa-account). So the controller never stands right behind an
   ordinary coin on its spend path, even with the coin's change paid to
   the script it had
   (`beside_a_controller_on_its_spend_path_the_input_right_before_it_comes_back_with_the_script_it_had`
   in `chain.rs`). An earlier version compared the output with the index
   of that input, and there such a coin passed. The rule could have let
   an input that authorizes nothing pass instead. It refuses it: an
   account always authorizes its successor, so letting such an input
   pass would only widen what may stand before the controller, and the
   stricter rule costs no layout the library builds. The library lays
   no policy that holds the input before it behind an input outside
   every covenant
   (`a_policy_that_holds_the_input_before_it_is_refused_behind_an_input_that_changes`
   in kaa-account).

   Shown by `the_spend_path_does_not_move_the_account` in `paths.rs`,
   `beside_a_controller_on_its_spend_path_the_input_right_before_it_comes_back_with_the_script_it_had`
   in `chain.rs`, and in every order of the inputs of a payment by
   `wherever_the_inputs_of_a_payment_stand_the_key_chain_that_spends_does_not_move_the_account`
   in `pairing.rs`. Removed in
   `without_the_pin_the_spend_path_moves_the_account` in `necessity.rs`.

   The rule reads the account's successor by its binding, so an output
   that holds the account's script at the account's index, or anywhere
   else, is no help to a thief. With such a decoy at output 0, or at
   four other places, and the account's real successor elsewhere naming
   another controller, the controller refuses. With the real successor
   naming this controller, the transaction passes
   (`with_a_decoy_at_the_accounts_index_the_pin_holds_the_real_successor`
   in `necessity.rs`).

   The condition is there for repairs. A copy that refuses input 0
   instead is 1 byte smaller and refuses no move of an account. But a
   level on its spend path then needs an input in front of it whose first
   authorized output holds the script it had: a repair of the first level
   by the second has no order of its four inputs that the copy accepts.
   A coin of whoever pays the fee does not help it, since a coin
   authorizes no output; a covenant input that comes back as it was does
   (`with_input_0_refused_a_repair_through_a_lower_level_needs_one_more_input`
   in `necessity.rs`).

3. **The successor holds the value the controller held.**

   ```
   require(next.value == self.value);
   ```

   A spend takes nothing out of the controller and puts nothing in.

   Shown by `the_spend_path_keeps_the_controllers_value` in `paths.rs`.
   Removed in
   `without_the_value_rules_the_controllers_value_leaves_on_either_path`
   in `necessity.rs`.

The entry ends with `become next <- self`. For that line the compiler
writes that the controller comes back as exactly one output that holds
its script byte for byte, and so the same two names. Whatever speaks on
the spend path cannot name its own successor and cannot be rid of the
recovery controller (`the_spend_path_changes_neither_name` and
`on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`
in `paths.rs`).

The controller names a covenant ID and not a script. A second output
with the same script and the same value in another lineage does not open
the path (`only_the_output_it_names_for_spending_opens_the_spend_path`
in `paths.rs`).

The entry takes no argument, so its witness can carry no signature and
nothing about the transaction
(`each_app_holds_one_actor_with_the_expected_entries` in
`generated.rs`). The witness of a payment is the bytes the library hands
out for the controller's state
(`beside_its_spend_controller_the_controller_passes_and_both_come_back_as_they_were`
in `paths.rs`). It holds no secret, and anybody can write it.

The path looks at nothing else. Which coins leave, where they go and
what the fee is are for the spend controller to authenticate.

### The recovery path

The entry `recover(next_spend, next_recovery)` takes the two names the
controller holds afterwards. Its two `require`s, in the order of the
source:

1. **The recovery controller is among the inputs.**

   ```
   require(recovery.co_spent());
   ```

   At least one input of the transaction carries the covenant ID held as
   `recovery`. This is the whole condition of the path.

   Shown by
   `beside_its_recovery_controller_the_controller_comes_back_holding_two_new_names`
   and `only_the_output_it_names_for_recovery_opens_the_recovery_path`
   in `paths.rs`. Removed in
   `without_the_recovery_rule_anybody_replaces_both_names` in
   `necessity.rs`.

2. **The successor holds the value the controller held.**

   ```
   require(next.value == self.value);
   ```

   A repair takes nothing out of the controller and puts nothing in.

   Shown by `a_recovery_keeps_the_controllers_value` in `paths.rs`.
   Removed in
   `without_the_value_rules_the_controllers_value_leaves_on_either_path`
   in `necessity.rs`.

The entry ends with `become next <- Policy(updated)`. For that line
the compiler writes that the controller comes back as exactly one output
that holds its script with the two names of the witness. Witness and
output must agree: a successor that keeps the old names, or holds other
names than the witness gives, is refused
(`a_recovery_installs_the_names_its_witness_gives` and
`on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`
in `paths.rs`).

What the path does not look at matters as much as what it checks:

- **The account.** A repair may also move the account to
  another controller
  (`a_recovery_may_also_move_the_account_to_another_controller` in
  `paths.rs`).
- **The rest of the transaction.** A repair may also pay out what the
  account holds (`the_recovery_path_also_spends_what_the_account_holds`
  in `paths.rs`).
- **What the two names are.** The path installs any two names. Zero, or
  a name that no output carries, closes the path that names it: no
  input counts as an input of covenant zero
  (`a_recovery_that_installs_zero_closes_that_path_like_any_dead_name`
  and `a_path_that_names_zero_opens_for_nothing` in `paths.rs`).
  [security.md](security.md) lists what else that lets through. The
  library refuses to make a policy that installs zero, one output in both
  slots, or the controller's own ID; those tests build the repair past
  it.
- **The account and the spend controller.** Neither has to be in the
  transaction. A repair that replaces the spend controller spends the
  controller and the recovery controller, and a coin pays the fee
  (`beside_its_recovery_controller_the_controller_comes_back_holding_two_new_names`
  in `paths.rs`).

### What the compiler writes for `emits next`

Both entries are declared `emits next: Policy`. For that
declaration the compiler writes rules that are no `require` of the
source. They stand in
[`contracts/generated/policy/Policy.sil`](../contracts/generated/policy/Policy.sil).

- **One successor.** In both entries:

  ```
  require(OpAuthOutputCount(this.activeInputIndex) == 1);
  int gen__next_output_idx = OpAuthOutputIdx(this.activeInputIndex, 0);
  ```

  The controller's input authorizes exactly one output of its covenant.
  No successor is refused, and so are two. `next` is that one output,
  wherever it stands, and the source adds no rule about its place: the
  library and a reader of a transaction find the successor by its
  binding. A spend and a recovery pass with the successor at another
  output than the controller's index, and every other rule follows it
  there (`the_successor_stands_at_any_output_and_every_rule_follows_it`
  in `necessity.rs`). The controller stands at any input and its
  successor at any output
  (`the_controller_stands_at_any_input_and_its_successor_at_any_output`
  in `chain.rs`).

- **The same script**, for `become next <- self` in `spend`:

  ```
  require(tx.outputs[gen__next_output_idx].scriptPubKey == tx.inputs[this.activeInputIndex].scriptPubKey);
  ```

  The successor holds the controller's own script, with the state it
  had.

- **The script with the new state**, for
  `become next <- Policy(updated)` in `recover`:

  ```
  validateOutputState(gen__next_output_idx, updated);
  ```

  The successor holds the controller's script with the two names of the
  witness.

`on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`
in `paths.rs` breaks the succession in three ways on each path: no
successor, two successors, and a successor that holds the fixture's
script under the controller's covenant ID. The controller refuses each.

These rules are what makes the controller's covenant ID mean one output
of this script for as long as the lineage lives. The account names that
ID. An output of another script under it would speak for the account.
The app holds one actor, so the compiler has no other script to put into
the lineage (`each_app_holds_one_actor_with_the_expected_entries` in
`generated.rs`).

`tests/necessity.rs` cannot remove these rules, because they are not in
the source. The value rule is in the source, and the compiler insists on
it: an entry that says nothing about `next.value` does not compile. The
copies of `necessity.rs` therefore say `unrestricted(next.value);` in
its place
(`without_the_value_rules_the_controllers_value_leaves_on_either_path`
in `necessity.rs`).

`checked_in_silverscript_is_current` in `generated.rs` fails if the
checked-in Silverscript is not byte for byte what the pinned compiler
writes.

## The placeholder

Source: [`contracts/closed.ag`](../contracts/closed.ag), 109 bytes
compiled. Generated:
[`contracts/generated/closed/Policy.sil`](../contracts/generated/closed/Policy.sil).

The placeholder holds a 32-byte tag that tells one placeholder from
another. Its one entry, `never()`, requires that the tag equals its own
bitwise complement. No 32 bytes do. So no witness spends an output of
this script. That is an argument from the source. A test can show a
refused transaction, not that every transaction is refused.

`the_placeholder_is_one_output_and_refuses_to_be_spent` in `paths.rs`
shows two refusals. In the first the placeholder comes back as it was
and every rule the compiler writes for a successor is met. In the second
it leaves alone to an ordinary output. The placeholder's own script
refuses both.

A recovery policy that names a placeholder has that path closed.
Beside the placeholder the controller's own script passes and the
placeholder refuses. Without it the controller refuses.

- **In the recovery slot.** No repair. Nothing replaces the two names,
  and no repair moves the account. The spend path works as before
  (`a_controller_that_names_the_placeholder_for_recovery_cannot_take_its_recovery_path`
  in `paths.rs`).
- **In the spend slot.** No payment, until a repair installs a spend
  controller
  (`a_controller_that_names_the_placeholder_for_spending_cannot_take_its_spend_path`
  in `paths.rs`).
- **In the recovery slot of the last level.** The chain of recoveries
  ends there
  (`the_last_level_names_the_placeholder_and_nothing_repairs_it` in
  `chain.rs`).

A name that no output carries closes a path as well. The placeholder is
there so that a closed path can be verified: "this path is closed" means
that the opening of the output named for it passed
`Closed::verify_genesis` in [`src/lib.rs`](../src/lib.rs).

What a placeholder holds stays in it for good. In the tests that is 2
KAS for each.

## Where a controller stands

### Beside an account

The account's own script asks for its controller at the input right
after its own ([kaa-account](../../account/docs/account.md)). The
recovery policy's script fixes no input index. No script of this
workspace fixes an output index: each successor is the one output bound
to its input under that input's covenant ID, wherever it stands. So
beside its account the controller stands right after the account. In the
layouts of the tests the account is input 0, so the controller is input
1. The library calls that index `BESIDE_ACCOUNT`.

A payment as the tests with the fixture lay it out (`payment` in
[`tests/common/mod.rs`](../tests/common/mod.rs)). The tests put each
successor at the output with the index of its input; any other order of
the outputs passes as well:

| Index | Input | Output | What fixes the place |
| --- | --- | --- | --- |
| 0 | the account | the account as it was | the account's script for the input, nothing for the output |
| 1 | the recovery policy, on its spend path | the controller as it was | the account's script for the input, nothing for the output |
| 2 | the spend controller | whatever its script returns | nothing in this package |
| 3 | a coin | a payment | nothing in this package |

`the_spend_path_does_not_say_where_the_spend_controller_stands` in
`paths.rs` puts the spend controller last, behind the coin. A
controller that cares where it stands fixes its own place.

The one-time-signature sigscheme of kaa-sigscheme-ots fixes no
input index either, and no output index. The spend builder of
kaa-account, which its library uses, lays out the account, the policies,
the controller that signs and then the coins, and the outputs in the
order the caller gives (`Spend::output_order`). So behind one
recovery policy it stands at input 2, where the table has the
spend controller
(`a_payment_runs_three_scripts_and_only_one_of_them_checks_a_signature`
in `signed_paths.rs`).
[Used from a signing library](#used-from-a-signing-library) has those
layouts.

A repair beside the account has the recovery controller where the spend
controller stood, and the recovery policy on its recovery path
(`a_recovery_may_also_move_the_account_to_another_controller` and
`the_recovery_path_also_spends_what_the_account_holds` in `paths.rs`).

### Without an account

A repair needs no account. As the tests with the fixture lay it out
(`Scene::recovery` in [`tests/common/mod.rs`](../tests/common/mod.rs)):

| Index | Input | Output |
| --- | --- | --- |
| 0 | a coin of whoever builds the transaction, which pays the fee | its change |
| 1 | the recovery policy, on its recovery path | the controller, holding the two new names |
| 2 | the recovery controller | whatever its script returns |

No script fixes these places.
`the_controller_stands_at_any_input_and_its_successor_at_any_output`
in `chain.rs` runs one repair with its four inputs in four orders. The
controller on its spend path stands at each of the four inputs, and the
controller on its recovery path at inputs 1, 2 and 3. In each, every
one of the 24 orders of the outputs passes.

### What a spend path asks of the input before it

The rule about the input right before the controller holds for whatever
stands there, not only for an account. So whenever a recovery
policy takes its spend path at input i above 0, input i - 1 authorizes
an output, and the first it authorizes holds the script of input i - 1.
`beside_a_controller_on_its_spend_path_the_input_right_before_it_comes_back_with_the_script_it_had`
in `chain.rs` shows four cases:

- A controller that is repaired stands right before the level on its
  spend path. Its script changes with its names, and the level, on its
  spend path, refuses: at input 1, and behind a coin at input 2. A
  repair that installs the names the controller already holds leaves
  the script as it was, and passes.
- The level on its spend path stands at input 0, right before the
  controller that is repaired. Nothing stands before it, and the repair
  passes.
- An ordinary coin stands right before the level, with its change paid
  to the script it had. The coin belongs to no covenant and authorizes
  no output, and the level on its spend path refuses.
- The level's spend controller stands right before it instead, with its
  successor at another output than its index. The repair passes.

So in a repair through a lower level, the lower level stands at input 0
or right after an input that comes back as it was. It never stands
right after the account, which stands right before the level that is
repaired. Every order of the inputs of a repair by the second level,
and of a repair by the third, is run in `pairing.rs`
(`wherever_the_inputs_of_a_repair_by_the_second_level_stand_the_two_rules_decide`,
`wherever_the_inputs_of_a_repair_by_the_third_level_stand_the_two_rules_decide`):
an order passes exactly when the account stands right before the level
it names, and every level on its spend path stands at input 0 or right
after a covenant input whose first authorized output holds the script
it had. Each order of the inputs runs with its outputs in each rotation,
forwards and backwards.

The rule compares scripts. It does not compare values. The value of an
account is kept by the account's own script.

## Opening

A controller is opened by one funding transaction that creates exactly
one output: its script holding its state, bound to a new covenant ID.
The ID is derived from the funding outpoint and that output. The library
builds the transaction with `Recoverable::genesis` and `Closed::genesis`.

A recovery policy holds the covenant IDs of the two outputs it
names. So **a controller is opened after the outputs it names**: their
IDs do not exist before. An account holds the ID of its controller and
is opened after it. For the chain of three levels in `chain.rs` the
order is:

1. The placeholder.
2. The third level's spend controller, then the third level's
   controller, which names that spend controller and the placeholder.
3. The second level's spend controller, then the second level's
   controller, which names that spend controller and the third level's
   controller.
4. The first level's spend controller, then the first level's
   controller, which names that spend controller and the second level's
   controller.
5. The account, which names the first level's controller.

A controller does not name the account it serves. So an account that
already exists can move behind a recovery policy that is opened
later. The controller it names signs it over, and the account keeps its
ID
(`an_account_that_names_a_key_chain_directly_moves_behind_a_recoverable_controller`
in `signed_paths.rs`).

Whoever relies on a controller checks its opening.
`Recoverable::verify_genesis` accepts a funding transaction only if:

1. the transaction binds exactly one output;
2. that output holds the controller's script with the two names stated;
3. its covenant ID is the one derived for a lineage that starts with
   this output alone;
4. the two names can be two controllers of it: neither is zero, they
   differ, and neither is the covenant ID of 3 (`RecoverableState::check`).

`Recoverable::genesis` refuses to build an opening whose names fail the
fourth point. The script holds any names, so the tests open controllers
that name zero and one output in both slots past the library, and show
that both functions refuse them
(`a_path_that_names_zero_opens_for_nothing` and
`one_output_in_both_slots_opens_both_paths` in `paths.rs`). The
controller's own ID is refused in code and not shown by a test: the
covenant ID derives from the opening's outputs, which hold the names,
so no test can write it among them.
`a_controller_is_opened_as_one_output_that_holds_the_two_names` in
`paths.rs` runs the check. The same transaction is no opening of a
controller with the two names swapped, and no opening of a placeholder.
`Closed::verify_genesis` checks the first three points for a placeholder
(`the_placeholder_is_one_output_and_refuses_to_be_spent` in `paths.rs`).

The check says what a lineage started as. Every later output of the
lineage holds the same script, because each entry returns one successor
of itself. The two names move on with every repair, so the present names
are those of the latest repair. What a name leads to is a separate
question, answered by the check of that output's own opening. Nothing on
chain checks what a named ID is the ID of. The caller must also
establish that each funding transaction was accepted on the intended
network. Nothing here does that.

## How controllers nest

A slot takes any output. Three kinds are meant.

![A recovery policy has a spend slot and a recovery slot. Either slot takes a sigscheme, which verifies a signature, the placeholder, a policy that names nothing, or another recovery policy.](images/slots.svg)

When the output in a recovery slot is another recovery policy,
that controller has a spend controller and a recovery controller of its
own. Each such controller is a level, and the levels form a chain of
recoveries. The tests chain three and let the last name the placeholder.

![An account names the controller of the first level. Each level names a spend controller and, for recovery, the controller of the level below. The last level names the placeholder. Beside it, the inputs of the two repairs: the second level repairs the first, and the third level repairs the second and the first.](images/chain.svg)

What makes this work is in the rules above:

- **A path asks for an input of the named covenant and for nothing
  more.** The recovery path of a level is open whenever the controller
  of the level below is among the inputs. That controller is spent only
  beside one of the two outputs it names. So the level below agrees
  through one of its own paths.
- **No input index is fixed, and no output index.** Two or three
  controllers of this script stand in one transaction, each with its
  successor bound to its own input, wherever it stands.
- **A level names the level below by covenant ID.** A repair does not
  change the ID of the controller it repairs. So a level that was
  repaired serves the level above it as before
  (`a_lower_level_is_repaired_without_the_account` in `chain.rs`).

The three repairs `chain.rs` runs, as it lays them out. C1, C2 and C3
are the controllers of the three levels, and S2 and S3 the spend
controllers of the second and the third.

| Input | Repair 1: the second level repairs the first | Repair 2: the third level repairs the second and the first | Repair 3: the third level repairs the second, without the account |
| --- | --- | --- | --- |
| 0 | the account | the account | C3 on its spend path |
| 1 | C1 on its recovery path | C1 on its recovery path | C2 on its recovery path |
| 2 | S2 | C2 on its recovery path | S3 |
| 3 | C2 on its spend path | S3 | a coin that pays the fee |
| 4 | a coin at the account's address, which pays the fee | C3 on its spend path | |
| 5 | | a coin at the account's address, which pays the fee | |
| Size | 5 inputs, 1647 bytes | 6 inputs, 2098 bytes | 4 inputs, 1319 bytes |

The level on its spend path holds the input right before it. In each
repair that is its spend controller, which comes back as it was, or
nothing at all.

The tests, all in `chain.rs`:

- Repair 1 is `the_second_level_repairs_the_first`.
- Repair 2 is
  `the_last_level_repairs_every_level_above_it_in_one_transaction`.
- Repair 3 is `a_lower_level_is_repaired_without_the_account`.

What comes back for an input is the output bound to it; the tests put
it at the output of the same index. A controller on its recovery path
comes back naming a fresh spend controller. The account and a
controller on its spend path come back as they were.

In repair 2 the third level opens the recovery path of the second, and
that puts the second level's controller among the inputs. The first
level's recovery path asks for nothing more. So one transaction repairs
every level above the one that agrees through its spend path.

Further results in `chain.rs`:

- The first level's recovery path asks for the second level's
  controller. The second level's spend controller without that
  controller does not open it. Nor does the whole third level in the
  second's place. The second level's controller beside an output it does
  not name refuses, while the first level's controller passes in that
  transaction, because the second is among the inputs
  (`a_level_is_opened_only_by_the_controller_below_it_and_that_one_only_beside_the_output_it_names`).
- The last level names the placeholder. Beside the placeholder the last
  level's controller passes and the placeholder refuses. Beside its own
  spend controller and the whole second level, the last level's
  controller refuses
  (`the_last_level_names_the_placeholder_and_nothing_repairs_it`).
- A lower level agrees through its spend path, and that path holds only
  the input right before it. The account stands right before the level
  that is repaired, so the level below never stands right after the
  account. A repair through a lower level moves the account in the same
  transaction, and pays out what the account holds. In the one layout in
  which the level below would hold the account, right after it, the
  account refuses: it asks for the first level there
  (`a_repair_by_a_level_of_this_script_moves_the_account_in_the_same_transaction`).

Every spend controller in `chain.rs` is the fixture, which checks
nothing. `signed_chain.rs` chains three levels with a key chain in every
spend slot. Its repairs are in
[Used from a signing library](#used-from-a-signing-library).

What is not tested here:

- The tests put a recovery policy into a recovery slot only.
  Nothing in the script tells the two slots apart in what they take, but
  a recovery policy in a spend slot is not tested.
- No test chains more than three levels, and the script holds no bound
  on their number.

## Used from a signing library

The recovery policy checks no signature. So the script that
spends it is complete before anything is signed, and the library hands
the controller out as a
[`Policy`](../../account/src/framework.rs) of kaa-account: its
covenant ID, its output, the complete signature script that spends it,
the script of its successor, the controller its path asks for among the
inputs (`Policy::asks_for`) and the two names its successor holds
(`Policy::names`). The spend builder of kaa-account, which the library of
whatever signs uses, lays the policy out beside the account and the
controller that signs, and that controller signs the whole transaction,
the policy's input and its successor included. That library does not
depend on this one, and this one knows no sigscheme. The words are
those of
[kaa-account's guide](../../account/docs/types.md#controllers-sigschemes-and-policies).

### The two policy constructors

| Constructor | The policy it makes | Its successor |
| --- | --- | --- |
| `Recoverable::spend_policy(kit)` | The controller on its spend path. The witness is the one `Recoverable::unlock_spend` builds, and holds nothing. The policy says that it holds the input before it (`Policy::holds_input_before`), so the signing library refuses a layout in which that input changes. It asks for the spend controller. | The script the controller holds now: both names as they are. |
| `Recoverable::recovery_policy(kit, next)` | The controller on its recovery path. The witness is the one `Recoverable::unlock_recovery` builds, and gives the two names of `next`. It asks for the recovery controller. | The script with the two names of `next`. |

Both are in [`src/lib.rs`](../src/lib.rs). A policy keeps the controller's
value: the signing library returns a policy as the output bound to the
input it is spent at, with the value its output held, wherever the
caller's order of the outputs puts it.

What each checks before it makes a policy:

- **Both: the controller is the live output it claims to be.** Its
  output carries the covenant ID stated, and holds the controller's
  script with the two names stated. Both constructors refuse a
  controller with another ID than its output carries, and one with
  other names than its script holds. The signing library takes a policy
  as it is given, so a wrong policy would otherwise surface only when a
  script runs.
- **`recovery_policy`: new names that can be two controllers of it.** It
  refuses a repair that installs zero in either slot, one output in
  both slots, or the controller's own ID in either slot
  (`RecoverableState::check`), though the script accepts each of them.
  The controller's own ID opens the path that names it to anybody
  (`a_recovery_that_installs_the_controllers_own_id_opens_that_path_to_anybody`
  in `paths.rs`). Zero closes it
  (`a_recovery_that_installs_zero_closes_that_path_like_any_dead_name`
  in `paths.rs`). One output in both slots opens both paths
  (`one_output_in_both_slots_opens_both_paths` in `paths.rs`). Each of
  these tests asserts the refusal and then builds the repair past the
  library.

`a_policy_is_made_only_of_a_controller_that_is_what_it_says` in
`signed_paths.rs` shows both points: the two refusals of a controller
that is not what it says, for both constructors, and the refusals of a
repair that installs the controller's own ID, zero in either slot, or
one output in both slots.

Neither constructor looks at what a name leads to. A name that no
output carries, and a ring of names, pass both. So does the covenant ID
of the account the controller serves, which this library does not
know. `recovery_policy` makes a policy that installs it as the spend name,
and after that repair anybody pays from the account with no further
controller in the transaction
(`a_recovery_that_installs_the_accounts_id_opens_the_account_to_anybody`
in `paths.rs`). The spend builder knows the accounts of a spend, and
refuses to sign a policy that comes back naming one of them
(`a_repair_that_names_an_account_of_the_spend_is_refused` in
`signed_paths.rs`). See
[security.md](security.md#the-accounts-covenant-id-in-the-spend-slot).

### What the signing library reads of a policy

The signing library does not know a policy's type. The spend builder of
kaa-account checks what it can see before it signs: the account names
the first policy of the path, or the controller that signs when the path
is empty, every policy carries its covenant ID, no controller stands
twice in the transaction, and no policy comes back changed unless the
plan is marked as a repair. It also follows each policy to the controller
the policy says it asks for (`Policy::asks_for`). It refuses a policy that
asks for a controller the spend does not hold, a policy that no account
of the spend leads through to the controller that signs, and two policies
that ask for each other
(`a_way_that_goes_round_in_a_circle_is_refused` in `signed_paths.rs`).
What a policy does not say of itself only the policy's own script says.
That script refuses a transaction without the output it names.

So a signer whose key signs once runs the whole transaction before it
binds a key. The journal of kaa-sigscheme-ots does.
`the_journal_runs_the_whole_path_before_it_binds_a_key` in
`signed_paths.rs` asks one journal for seven transactions it must not
sign:

| Asked to sign | Refused | The key |
| --- | --- | --- |
| A payment with no path, for an account that names a recovery policy | by the signing library's check, with a reason | stays free |
| A payment with a path that starts at a controller the account does not name | by the signing library's check, with a reason | stays free |
| A payment in which the account comes back naming another controller | by the signing library's check, with a reason: the policy on its spend path holds the input before it, where the account stands | stays free |
| A repair, marked as a repair, by the key chain named for spending | by the signing library's check, with a reason: the policy asks for a controller this spend does not hold | stays free |
| A payment of another account, behind a recovery policy that names another key chain for spending | by the signing library's check, with the same reason | stays free |
| The last two again, with policies that do not say what they ask for | when the journal runs the assembled transaction. The signing library's check passes. | stays free |

The honest payment then binds the key and comes back executed.

For the last rows the test asserts that the journal refuses and that
the key stays free. Which script refuses is shown without a journal:
the recovery policy, at its own input, while every other input
passes (`the_key_chain_that_spends_cannot_move_the_account`,
`the_key_chain_that_spends_does_not_open_the_recovery_path` and
`another_key_chain_does_not_open_the_spend_path` in `signed_paths.rs`).
The last of these also shows the signing library's refusal of a policy
that asks for a key chain the spend does not hold, and, for the same
policy without what it asks for, that the library's check passes and the
library still does not assemble the transaction, because it runs every
script when it assembles.

Signing without running, which that library also offers, binds a key to
a transaction that may never confirm. A one-time key that signed such a
transaction is used up. See
[kaa-sigscheme-ots's `docs/wallet.md`](../../sigscheme-ots/docs/wallet.md).

### A policy that changes is signed for only in a repair

Running the whole transaction does not show that the account leads to
every policy in it. A policy's script passes wherever the output it names
is among the inputs, whether or not the account leads to that policy. A
recovery policy on its recovery path asks for the output it
names for recovery and for nothing else.

A **plan** below is what the signing library is asked to sign: a
`Spend` of kaa-account, which holds the account, the path of policies,
further accounts the caller names, the controller that signs, the
coins and the outputs.

`a_payment_repairs_nothing_on_the_side` in `signed_paths.rs` builds the
case. One key chain is named for spending by the controller of a first
account, and for recovery by the controller of a second account. A plan
pays from the first account. Its path holds the first controller on its
spend path and, as a further policy, the second controller on its
recovery path, coming back naming a stranger's key chain for spending.
Every script of that transaction passes: the key chain that signs is
the second controller's recovery controller.

The signing library reads two things of a policy here. Whether it comes
back under another script than it has (`Policy::changed` of kaa-account):
a recovery policy on its spend path comes back as it was, and on
its recovery path it comes back holding the two names of its witness,
which is another script whenever a name is new. And the controller it
asks for (`Policy::asks_for`), which leads from an account to the
controller that signs, or not. So a plan has a field `repair`, and the
library's check refuses a policy that comes back changed unless that
field says that the plan is a repair. It refuses as well a policy that no
account of the plan leads through to the controller that signs. The
second controller is such a policy until the plan names the second
account beside the first (`Spend::beside`).

| Asked of the journal | Result |
| --- | --- |
| The plan above, as a payment | Refused by the signing library's check, with a reason: a policy comes back changed. The key stays free. |
| The same plan, marked as a repair | Refused by the signing library's check, with a reason: the second controller is on no account's way to the controller that signs. The key stays free. |
| The same plan, marked as a repair, with the second account named | Signed. The second account stands right before its controller. Every input passes. The second account still names its controller, and that controller names the stranger's key chain for spending. |

So a journal that is asked for a payment changes no controller but its
own, and one that is asked for a repair changes no controller of an
account the caller did not name. The account changes only as the plan
says.

**The limit.** With `repair` set and the accounts named, the library
signs for any policy that changes on the way from a named account to the
controller that signs. It does not ask whether the caller meant to
repair a level below the account's controller or the controller of a
second account it named. Whoever lets a key sign a repair has to read
the plan step by step: which policies change, which accounts are named,
and what each new name is the ID of. A key chain named for recovery is
a master key for every controller that names it, and its signature can
change one of them in a transaction of another account once the caller
names that account.

The mark is about what a controller holds afterwards, not about the
path it takes. A recovery policy on its recovery path with both
names left as they are is no changed policy, and a plan with such a policy
needs no mark. The key chain named for recovery pays out the account's
coin that way, and moves the account
(`the_key_chain_named_for_recovery_is_a_master_key` in
`signed_paths.rs`: no policy changes in its plans, so the test helper
does not mark them, and the signing library signs them). The move is in
the plan, as the controller the account names next.

### A payment, a repair and a move are one assembly

The signing library takes the account, a list of policies, its own
controller, the coins at the account's address and the outputs. What the transaction
is follows from the policies:

| Policies between the account and the controller that signs | The transaction |
| --- | --- |
| None. The account names the controller that signs. | A payment of an account without a recovery policy. That controller may also point the account at another controller. |
| A level on its spend path | A payment. The account does not move, and neither name changes. |
| A level on its recovery path | A repair by the sigscheme named for recovery. |
| A level on its recovery path, then the level below on its spend path | A repair by the level below. |
| Two levels on their recovery paths, then the third on its spend path | A repair of both by the third level. |

In the last three a policy changes, so the plan has to be marked as a
repair.

The transactions `signed_paths.rs` and `signed_chain.rs` assemble this
way, as the signing library lays them out. K1, K2 and K3 are the
controllers of the key chains of the three levels.

| Input | A payment behind one level | Level 2 repairs level 1 | Level 3 repairs levels 1 and 2 |
| --- | --- | --- | --- |
| 0 | the account | level 2 on its spend path | level 3 on its spend path |
| 1 | level 1 on its spend path | the account | the account |
| 2 | K1, which signs | level 1 on its recovery path | level 1 on its recovery path |
| 3 | a coin | K2, which signs | level 2 on its recovery path |
| 4 | | a coin | K3, which signs |
| 5 | | | a coin |
| Size | 4 inputs, 5 outputs, 9,929 bytes | 5 inputs, 5 outputs, 10,328 bytes | 6 inputs, 6 outputs, 10,779 bytes |

The tests, in order:
`a_payment_runs_three_scripts_and_only_one_of_them_checks_a_signature`
in `signed_paths.rs`,
`a_recovery_controller_that_is_itself_a_controller_repairs_the_level_above`
and `the_last_level_repairs_every_level_above_it_in_one_transaction` in
`signed_chain.rs`. The sizes are those `what_a_repair_costs` in
`signed_chain.rs` prints for the same three layouts. Its payment has a
payee and change, and each repair returns the coin to the account's
address. One signature covers every input and every output of each, and
only the input before the coin checks one.

In the two repairs the level that agrees stands at input 0, in front of
the account: the signing library puts every policy after the first that
comes back as it was there, from input 0 on, when a policy of the path
changes. In the fixture's table above that level stands right after its
spend controller. Either is what its spend path asks: the input right
before it comes back as it was, or there is none. The account asks for
its controller at the input right after it, and every successor is the
output bound to its input (`Spend::account_index` and
`Spend::policy_indexes` of kaa-account give the inputs, and
`Spend::output_index` where each successor stands).

Two more results of the same assembly:

- **A repair is run before a key is bound**, like a payment. The
  journal of the key chain named for recovery assembles the repair,
  runs it, checks its mass and the default relay fee floor, and only
  then binds a key. Asked for the same repair without the mark, it
  refuses and binds no key
  (`the_journal_assembles_a_repair_like_a_payment` in
  `signed_paths.rs`).
- **An account that names a key chain directly moves behind a
  recovery policy**, signed over by that key chain with no policy
  in the transaction. The account keeps its ID. Afterwards the key
  chain pays with the controller as a policy on its spend path, and
  cannot move the account back out
  (`an_account_that_names_a_key_chain_directly_moves_behind_a_recoverable_controller`
  in `signed_paths.rs`).

One repair is not assembled this way. The signing library starts a
transaction at an account, so a repair of a lower level without the
account is built by hand, from `Recoverable::unlock_spend` and
`Recoverable::unlock_recovery`, and signed with a key held in memory
(`a_lower_level_is_repaired_without_the_account` in `signed_chain.rs`).
The signed message names the covenant ID of the input the witness
points at. In that repair the witness points at input 0, the controller
of the third level. No journal runs
such a repair before it binds a key.

## What it costs

`what_the_controller_costs` in `chain.rs` prints these with
`--nocapture` and fails if one of the byte counts changes.

| What | Bytes |
| --- | ---: |
| Script of the recovery policy | 237 |
| Script of the placeholder | 109 |
| Witness of the recovery policy on its spend path | 244 |
| Witness of the recovery policy on its recovery path | 310 |
| A payment of one coin through the controller, 4 inputs | 1195 |
| The same payment by an account that names the fixture directly, 3 inputs | 810 |

The controller adds 385 bytes to a payment: one input and one output.
One more level adds 451 bytes to a repair. Transaction bytes are the
estimated serialized size. Every spend controller and every recovery
controller in these transactions is the fixture, whose witness is 76
bytes, so the totals say nothing about an account behind a controller
that verifies a signature.

The same run prints the script units of each input: 718 for the
controller on its spend path at input 1, 721 at input 3, 632 at input
0, where it reads no input before it, and 2006 on its recovery path.
No assertion pins these two numbers. No mass is given, because a
transaction built by hand in these tests commits no compute budget.

### With a key chain in the slots

`what_a_repair_costs` in `signed_chain.rs` prints the same kinds of
transaction with a key chain at every level, and a payment of an
account that names a key chain directly for comparison. It prints them
with `--nocapture`. It asserts the byte counts of the right-hand
columns. The script units differ from one signature to the next and are
not asserted.

| Transaction | With the fixture | With a key chain | Script units of each input with a key chain, in order |
| --- | --- | --- | --- |
| A payment of one coin by an account that names its controller directly | 3 inputs, 3 outputs, 810 bytes | 3 inputs, 4 outputs, 9,544 bytes | `[1545, 376462, 192]` |
| The same payment behind one recovery policy | 4 inputs, 4 outputs, 1195 bytes | 4 inputs, 5 outputs, 9,929 bytes | `[1545, 718, 376483, 192]` |
| The second level repairs the first, beside the account | 5 inputs, 5 outputs, 1647 bytes | 5 inputs, 5 outputs, 10,328 bytes | `[632, 1557, 2006, 376670, 192]` |
| The third level repairs the second and the first, beside the account | 6 inputs, 6 outputs, 2098 bytes | 6 inputs, 6 outputs, 10,779 bytes | `[632, 1557, 2006, 2006, 376553, 192]` |

The payments with a key chain have a payee and change. The fixture's
pay the whole coin out and have one output fewer.

One level adds 385 bytes to a payment in both columns. With a key chain
it is the same level: one input, one output and a script that checks no
signature. It runs 718 script units on its spend path at input 1, 632
at input 0, and 2006 on its recovery path. In the repairs the signing
library puts the account at input 1, where it runs 1557 units, against
1545 at input 0. Nearly all the rest of a transaction is the
controller that signs: its script is 6,533 bytes, and it runs between
376462 and 376670 units in these four transactions. That number changes
with the signature. The walkthrough prints other units for the same
layouts, and the same byte counts.

`cargo run --example chain` prints the same four transactions with
their fee and their relay fee floor. The
[README](../README.md#what-a-level-and-a-repair-cost) has that table.
Where the bytes of the controller that signs go is in
[kaa-sigscheme-ots's `docs/measurements.md`](../../sigscheme-ots/docs/measurements.md).
