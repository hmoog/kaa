# Security properties

What the recovery policy establishes, what its script leaves
open, and what is not established. Each claim names the test that shows
it, or says that it is reasoned and not tested.

Every transaction in the tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on (`kaspa-txscript` 2.2.0). That is not
acceptance by a node. Nothing was submitted to any network. No node's
mempool policy, no relay and no reorganization is exercised. Fees and
mass are computed only where the signing library of the last two test
files does it. See [Not established](#not-established).

The framework's own properties are established in
[kaa-account](../../account/docs/security.md): a coin leaves only
beside its account, and the account is spent only beside the controller
it names. This document is about what a recovery policy does with
the power that gives it.

A test is named with its file. The six files are
[`tests/paths.rs`](../tests/paths.rs),
[`tests/chain.rs`](../tests/chain.rs),
[`tests/necessity.rs`](../tests/necessity.rs),
[`tests/generated.rs`](../tests/generated.rs),
[`tests/signed_paths.rs`](../tests/signed_paths.rs) and
[`tests/signed_chain.rs`](../tests/signed_chain.rs). Two test names
stand in both `chain.rs` and `signed_chain.rs`, so the file is always
given. [controller.md](controller.md) explains each rule of the script.

## What the tests are

The library of this package holds no signature scheme and knows no
sigscheme.

In `paths.rs`, `chain.rs` and `generated.rs`, and in every test of
`necessity.rs` but one, wherever a slot names a live output, that
output is one of three things: the fixture of
[`tests/contracts/open.ag`](../tests/contracts/open.ag), which checks
nothing, a closed policy of
[kaa-policy-closed](../../policy-closed/README.md), or a recovery
policy. Anybody can build
every transaction in them. So what those tests establish is what the
recovery policy's script enforces by itself. They establish
nothing about who may spend an account. That is decided by whatever
stands in the slots.

`signed_paths.rs` and `signed_chain.rs` put a real signature scheme in
the slots: the
one-time-signature sigscheme of
[kaa-sigscheme-ots](../../sigscheme-ots/README.md), which
this crate takes as a dev-dependency. A **key chain** below is a chain
of one-time keys together with the controller that holds its guard. It
is a sigscheme: it names nobody and is spent by one signature of its
next key over the whole transaction. What those two files establish is
what the two scripts enforce together, in the transactions they run.
`pairing.rs` and `relative.rs` use the fixture or a key chain test by
test, and so does the test of `necessity.rs` about the condition around
the rule for the input before the controller. `relative.rs` also runs
copies of the scripts of a design that was not shipped.
The scheme itself is taken as it is.
[Its own `docs/security.md`](../../sigscheme-ots/docs/security.md)
says what is and is not established about it.

A test that expects a refusal names the inputs whose scripts must
refuse. Every other input must pass. A transaction that fails for
another reason, or at another input, fails the test
(`assert_refused_by` in [`tests/common/mod.rs`](../tests/common/mod.rs)).

## The claim

> A recovery policy is spent only in a transaction that also
> spends one of the two outputs it names.
>
> Beside the output it names for spending, it comes back as it was, and
> the input right before it, if there is one, authorizes an output, and
> the first it authorizes holds the script that input had.
>
> Beside the output it names for recovery, it comes back holding the two
> names its witness gives.
>
> On either path it comes back as exactly one output of its own script,
> with the value it had, bound to the input it was spent at, at any
> output.

Three things limit the claim.

It is a claim about one script. An account behind a recovery
policy is exactly as sound as what stands in the two slots, and in
the slots of every level below. Being among the inputs shows that an
output is there, not that its owner agreed to the transaction. So
whatever stands in a slot must itself authenticate everything the
transaction does.

It rests on openings that no script checks. An account names a
controller by ID, and a recovery policy names two more IDs.
Nothing on chain says what a named ID is the ID of. See
[Assumptions](#assumptions).

It was tested, not proven. The tests run concrete transactions. That no
other transaction gets through is not shown by any of them.

## Properties established

### One recovery policy

All in `paths.rs`.

- An opening is accepted only as exactly one output that holds the
  controller's script with the two names stated. The same transaction is
  no opening of a controller with other names, and no opening of a
  closed policy. An opening of a closed policy is no opening of a
  controller. Shown by
  `a_controller_is_opened_as_one_output_that_holds_the_two_names`.
- The spend path opens beside the output named for spending. The account
  and the controller come back with the script, the value and the
  lineage they had. The controller's witness is the bytes the library
  hands out for its state, and holds no secret. Shown by
  `beside_its_spend_controller_the_controller_passes_and_both_come_back_as_they_were`.
- The spend path is refused without the spend controller, beside another
  output of the same script, beside an output with the same script and
  value in another lineage, and beside only the recovery controller.
  Shown by `only_the_output_it_names_for_spending_opens_the_spend_path`.
- On the spend path the account does not come back naming another
  controller. The account's own script would allow it. The recovery
  policy refuses. Shown by
  `the_spend_path_does_not_move_the_account`.
- On the spend path neither name changes. Shown by
  `the_spend_path_changes_neither_name`.
- On the spend path the controller's value changes in neither direction.
  Shown by `the_spend_path_keeps_the_controllers_value`.
- The spend controller may stand at any input. Shown by
  `the_spend_path_does_not_say_where_the_spend_controller_stands`.
- The recovery path opens beside the output named for recovery and
  replaces both names. Neither the account nor the spend controller is
  in the transaction. The names that were replaced open nothing
  afterwards, and the new ones do. Shown by
  `beside_its_recovery_controller_the_controller_comes_back_holding_two_new_names`.
- The recovery path is refused without the recovery controller, beside
  another output of the same script, beside an output with the same
  script and value in another lineage, and beside only the spend
  controller. Shown by
  `only_the_output_it_names_for_recovery_opens_the_recovery_path`.
- A repair installs exactly the two names of its witness. A successor
  that keeps the old names or holds other names is refused. Shown by
  `a_recovery_installs_the_names_its_witness_gives`.
- A repair may install zero, or a name that no output carries, in
  either slot or in both. A path that names it then takes nothing: not
  the output it named before, not another output, not an ordinary coin.
  The library makes no policy that installs zero, or one name in both
  slots; the repairs are built past it. Shown by
  `a_recovery_that_installs_zero_closes_that_path_like_any_dead_name`.
- A path that names zero opens beside nothing: not alone, not beside a
  fixture output, not beside an ordinary coin. The library opens no such
  controller and takes no opening of one, so the test opens it past the
  library. The other path still works. Shown by
  `a_path_that_names_zero_opens_for_nothing`.
- On the recovery path the controller's value changes in neither
  direction. Shown by `a_recovery_keeps_the_controllers_value`.
- On either path the controller cannot be burned, split or turned into
  another script. Shown by
  `on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`.
- With a closed policy in the recovery slot the recovery path is
  closed, and the spend path works. Shown by
  `a_controller_that_names_the_placeholder_for_recovery_cannot_take_its_recovery_path`.
- With a closed policy in the spend slot the spend path is closed, and
  the recovery path installs a spend controller that works. Shown by
  `a_controller_that_names_the_placeholder_for_spending_cannot_take_its_spend_path`.

The closed policy itself is established in its own package: its opening
is checked like any other, and its script refuses the only witness it
has, with its successor in place and without
(`the_closed_policy_is_one_output_and_refuses_to_be_spent` in
kaa-policy-closed). That it refuses every witness is an argument from
its source, made there.

Five more tests of `paths.rs` show what the script does not refuse. They
are in [What the script leaves open](#what-the-script-leaves-open) and
in [Races and history](#races-and-history).

### Chains of recoveries

All in `chain.rs`. Three levels are chained, and the last names a
closed policy for recovery. The spend controller of each level is the
fixture.

- The second level repairs the first. Two controllers of this script
  stand in one transaction: the first on its recovery path, the second
  on its spend path. The fresh spend controller then pays, and the one
  that was replaced opens nothing. Shown by
  `the_second_level_repairs_the_first`.
- A level's recovery path asks for the controller of the level below,
  not for that level's spend controller, and not for a controller
  further down. The controller of the level below passes only beside an
  output it names. Shown by
  `a_level_is_opened_only_by_the_controller_below_it_and_that_one_only_beside_the_output_it_names`.
- The third level repairs the second and the first in one transaction.
  Both work afterwards with their fresh spend controllers. Shown by
  `the_last_level_repairs_every_level_above_it_in_one_transaction`.
- A lower level is repaired in a transaction that holds neither the
  account nor the first level's controller. The repaired level serves
  the level above it as before. Shown by
  `a_lower_level_is_repaired_without_the_account`.
- The last level names a closed policy, and nothing else in the chain
  opens its recovery path. Shown by
  `the_last_level_names_the_placeholder_and_nothing_repairs_it`.
- A controller stands at any input, and its successor at any output: in
  four orders of the inputs of a repair, every order of its outputs
  passes. Shown by
  `the_controller_stands_at_any_input_and_its_successor_at_any_output`.
- Beside a controller on its spend path, the input right before it comes
  back with the script it had, whatever stands there: its first
  authorized output holds that script. An ordinary coin there authorizes
  no output and is refused, even with its change paid to the script it
  had. At input 0 the controller asks for nothing of the kind. Shown by
  `beside_a_controller_on_its_spend_path_the_input_right_before_it_comes_back_with_the_script_it_had`.
- A repair through a lower level of this script moves the account and
  pays out the coin at the account's address in the same transaction. The level below
  never stands right after the account, which stands right before the
  level that is repaired. Shown by
  `a_repair_by_a_level_of_this_script_moves_the_account_in_the_same_transaction`.

### With a real signature scheme in the slots

All in `signed_paths.rs`, except the chain, which is in
`signed_chain.rs`. Every slot that is not a recovery policy or a
closed policy holds a key chain. The recovery policy hands
itself out as a `Policy`, and the signing library assembles the
transaction: see
[controller.md](controller.md#used-from-a-signing-library). A
transaction that must be refused is built by hand, input for input what
the signing library would build. Where a key chain is said to sign
one, its signature is over exactly that transaction, so the refusal is
not for want of a good signature.

The spend path, with one key chain named for spending and a second for
recovery:

- A payment has four inputs: the account, the recovery policy on
  its spend path, the controller that signs at input 2, and a coin.
  Every input passes. The recovery policy's witness is the bytes
  the library hands out for its state, the same for every payment, and
  holds no secret. It comes back with the script and the value it had,
  and the account still names it. The controller that signs runs more
  than 50 times the script units of the recovery policy. Shown
  by
  `a_payment_runs_three_scripts_and_only_one_of_them_checks_a_signature`.
- A transaction of the account, the recovery policy and a
  coin, with nobody who signs, is refused by the recovery
  policy. The account and the coin pass. Shown by
  `without_the_controller_that_signs_the_account_is_not_spent`.
- A key chain that the recovery policy does not name does not
  open the spend path. A stranger's key chain signs a payment of the
  account's coin to themselves. Their own controller passes, and the
  recovery policy refuses. The signing library refuses to sign
  it in the first place: the policy on the spend path says that it asks
  for the spend controller, which is not in the plan. With a policy that
  does not say so, the library's check passes and it still assembles nothing,
  because it runs every script. Shown by
  `another_key_chain_does_not_open_the_spend_path`.
- The key chain that spends signs a transaction in which the account
  comes back naming another controller. The account's script allows
  that, and the signature covers it. The recovery policy
  refuses, and every other input passes. The signing library refuses
  to sign it in the first place: the policy on the spend path says that
  it holds the input before it, and the account there does not come back
  with its script. Shown by `the_key_chain_that_spends_cannot_move_the_account`
  and, through the journal, by
  `the_journal_runs_the_whole_path_before_it_binds_a_key`.
- The key chain that spends signs a payment in which the recovery
  policy comes back with another spend name, another recovery name
  or both, as an ordinary script, or as an output at the account's
  receive address. It signs one that takes 1 KAS out of the
  controller's value, and one that puts 1 KAS in. The recovery
  policy refuses each, and every other input passes. Shown by
  `the_key_chain_that_spends_cannot_change_the_two_names_or_take_the_controllers_value`.
- A payment of five outputs passes in each of their 120 orders: the
  signing library builds each order, the key chain signs it, every input
  passes, and the library finds each successor where it stands. The key
  chain that spends signs two payments in which the recovery policy
  does not come back as one output: the payee's output is a second
  output of the recovery policy's lineage, or the recovery policy's
  successor leaves its lineage. The recovery policy refuses each. Shown
  by
  `a_payment_passes_in_every_order_of_its_outputs_and_the_controller_stays_one_output`.
- The key chain that spends signs a complete transaction in which the
  recovery policy takes its recovery path and comes back with
  another spend name. The recovery policy refuses: that path
  asks for the output named for recovery. Shown by
  `the_key_chain_that_spends_does_not_open_the_recovery_path`.
- Two accounts, each behind a recovery policy of its own, name
  one key chain for spending. A signature for a payment of the first is
  presented beside the second account and its controller. The
  controller that signs refuses, and every other input passes: the
  signed message names the account, and the engine's signing hash in
  it covers the outpoints of the account and of its recovery
  policy. The owner can sign the second
  payment, and it passes. Shown by
  `a_signature_for_one_account_is_not_good_for_another_behind_the_same_key_chain`.

The recovery path:

- The key chain named for recovery signs a repair in which the
  recovery policy comes back naming a fresh key chain for
  spending. Every input passes. The account keeps its ID, and the fresh
  key chain pays from it. The key chain that was replaced signs a
  payment once more: its own controller passes, and the recovery
  policy refuses. Shown by
  `a_second_key_chain_named_for_recovery_repairs_a_stopped_account`.
- The key chain named for recovery leaves both names as they are and
  pays the coin at the account's address to an ordinary address. It also moves the
  account to a controller of its choosing. Both pass. On the spend path
  the recovery policy refuses it. Shown by
  `the_key_chain_named_for_recovery_is_a_master_key`.
- A signed payment and a signed repair each pass, and both spend the
  same output of the account and the same output of the recovery
  policy. Shown by
  `a_payment_signed_before_a_repair_is_void_after_it`. What follows
  from that is in [Races and history](#races-and-history).

An account that names a key chain directly:

- The key chain signs the account over to a recovery policy that
  names the same key chain for spending and a second one for recovery.
  No policy is in that transaction, and it has three inputs. The account
  keeps its ID. Afterwards the signing library refuses a payment by the
  key chain alone. Behind the recovery policy the key chain pays
  with four inputs, the recovery policy refuses a transaction
  that moves the account back out, and the second key chain repairs the
  account. Shown by
  `an_account_that_names_a_key_chain_directly_moves_behind_a_recoverable_controller`.

A chain of three levels with a key chain in every spend slot, all in
`signed_chain.rs`. The last level names a closed policy for recovery.

- The second level repairs the first. Five inputs: the second level's
  controller on its spend path at input 0, the account, the first
  level's controller on its recovery path, the controller of the second
  level's key chain at input 3, and a coin. One signature covers all of it. The fresh key
  chain then pays, and the first level still names the second for
  recovery. Shown by
  `a_recovery_controller_that_is_itself_a_controller_repairs_the_level_above`.
- The second level's key chain signs a repair without the second
  level's controller among the inputs. The first level's controller
  refuses. The second level's controller beside the third level's key
  chain refuses, while the first level's controller passes. Shown by
  `a_level_is_opened_only_by_the_controller_below_it_and_that_one_only_by_its_own_key_chain`.
- The third level repairs the second and the first in one transaction
  of six inputs, under one signature of its key chain at input 4. The
  third level's controller stands at input 0 and the account at input
  1. Both
  fresh key chains work afterwards: the first pays, and the second
  repairs the first level once more. Shown by
  `the_last_level_repairs_every_level_above_it_in_one_transaction`.
- The third level repairs the second in a transaction that holds
  neither the account nor the first level's controller. The third
  level's controller stands at input 0 and comes back as it was, the
  second level's takes its recovery path at input 1, the third level's
  key chain signs at input 2, and an ordinary coin pays the fee. Both
  recovery policies pass before anything is signed. The signed
  message names the covenant ID of the input the witness points at,
  input 0 here, the third level's controller. This transaction is built by hand. Shown by
  `a_lower_level_is_repaired_without_the_account`.

- What the key chain of each level does in one transaction, if a thief
  holds it. The first level's pays out the coin at the account's address, and its
  controller refuses a move of the account and a repair of itself. The
  second level's repairs the first and moves the account, and its
  signature does not reach the second level. The third level's repairs
  both above it and moves the account, and does not reach the third
  level. Shown by
  `what_the_key_chain_of_each_level_does_in_one_transaction`.

The sixth test of that file, `what_a_repair_costs`, prints sizes. See
[controller.md](controller.md#what-it-costs).

### Where the account stands

All in `pairing.rs`, except where named. The account stands at any
input and asks for its controller at the input right after it. These
tests lay the inputs out in every order, each with its outputs in each
rotation forwards and backwards (twice as many orders as outputs), and
run every input but, where the outputs are not in the order the key
chain signed, the key chain. In each layout the inputs that refuse are
exactly the ones the two rules name: the account refuses unless the
controller it names stands right after it, and a controller on its
spend path refuses unless it stands at input 0 or right after a
covenant input whose first authorized output holds the script it had.

- A payment behind one recovery policy, with a key chain, a coin at the
  account's address and a coin of whoever pays the fee: 120 orders of
  the inputs, each in 10 orders of the outputs. 24 orders of the inputs
  pass in all 10 with the account as it was, and no layout with the
  account moved by the key chain that spends. Shown by
  `wherever_the_inputs_of_a_payment_stand_the_key_chain_that_spends_does_not_move_the_account`.
- A repair of the first level by the second, with the key chain of the
  second level: 120 orders of the inputs, each in 10 orders of the
  outputs. 6 orders of the inputs pass, in all 10, the same with the
  account kept and with the account moved. The second level passes only
  at input 0. Shown by
  `wherever_the_inputs_of_a_repair_by_the_second_level_stand_the_two_rules_decide`.
- A repair of both levels above by the third: 720 orders of the inputs,
  each in 12 orders of the outputs. 24 pass, in all 12, the same with
  the account kept and moved. Shown by
  `wherever_the_inputs_of_a_repair_by_the_third_level_stand_the_two_rules_decide`.
- A level on its spend path keeps itself, its names and its value at
  whatever input it stands. Shown by
  `a_level_on_its_spend_path_keeps_itself_wherever_it_stands`.
- Two accounts behind controllers of their own that name one key chain
  for spending pay in one transaction under one signature of that key
  chain. Each controller holds its own account in place: the second
  account moved under that signature is refused by its controller. The
  signing library builds this transaction only when the caller names
  both accounts. Asked to pay from the first account through both
  controllers, it refuses the second controller as a policy on no
  account's way to the key chain, and the second account handed over as
  a policy as an account the plan does not name. With the second account
  named beside the first (`Spend::beside`), it lays the inputs out as
  above, every input passes, and both coins leave. Shown by
  `one_key_chain_named_by_two_controllers_spends_from_both_accounts_in_one_transaction`.
- A key chain that the first account's controller names for spending
  and the second account's names for recovery moves the second account
  in a payment of the first, under one signature. The signing library
  refuses the same two layouts unless the caller names the second
  account, with the controller it names afterwards, and then builds the
  transaction: every input passes and the second account moves. Shown
  by
  `a_key_chain_named_for_recovery_by_a_second_controller_moves_the_second_account_in_a_payment_of_the_first`.
- What the signing library asks of a further account: it stands in the
  plan once and is not the plan's own account, it names a policy of the
  path, no other account of the plan names that policy, no account of the
  plan comes back naming another, and its coins are its own. Shown by
  `a_further_account_is_signed_for_only_as_the_spend_names_it`.

An earlier version of the spend path compared the output with the index
of the input right before the controller. There a coin whose change
came back at that output passed, and twice as many orders passed in the
two repairs: 12 and 48. The spend path now reads the first output that
input authorizes, and a coin authorizes none.

The design that this one replaced, and what was wrong with it, is in
`relative.rs`. Its copies let the account ask for its controller
anywhere among the inputs, and the spend path hold input 0:

- The key chain that spends puts a coin or the recovery policy
  at input 0 and moves the account to a controller of its choosing.
  Every input passes. Shown by
  `in_the_rejected_design_the_key_chain_that_spends_moves_an_account_away_from_its_recovery_controller`.
- An index of the account in the witness of the spend path does not
  close it: the key chain writes that witness. Shown by
  `an_index_of_the_account_in_the_witness_of_the_spend_path_does_not_close_it`.
- The shipped scripts refuse each of these moves, and the libraries
  refuse each layout before anything is signed: kaa-account's
  `Account::check_paired` where the account is not followed by its controller,
  and `Policy::check_laid_in` of the policy on the spend path where the controller
  stands right after an account that moves. The shipped account beside
  the spend path that held input 0 is moved behind a coin. Shown by
  `the_shipped_scripts_refuse_each_of_these_moves` and
  `with_the_shipped_account_the_rule_about_input_0_does_not_hold_an_account_behind_a_coin`.
- Also shown for the rejected design: one signature moves two accounts
  that name the same controller, an account that names its own ID is
  open to anybody, and one that comes to name zero is frozen. Shown by
  `in_the_rejected_design_one_signature_moves_two_accounts_that_name_the_same_controller`,
  `an_account_that_names_its_own_id_is_open_to_anybody_in_the_rejected_design`
  and
  `an_account_that_comes_to_name_zero_is_frozen_in_the_rejected_design`.

### What the libraries check

Mostly in `signed_paths.rs`; the opening and the scripts' side of each
name are in `paths.rs`. These are checks of two libraries, not rules of
a script. The scripts carry no rule against a wrong name (see
[kaa-account's guide](../../account/docs/types.md#a-wrong-name-is-not-caught)).
The libraries refuse every mistake they can detect from what they are
handed.
A transaction built without them meets the scripts alone. A **plan**
below is what the signing library is asked to sign: a `Spend` of
kaa-account, which holds the account, the path of policies, further
accounts the caller names, the controller that signs, the coins and
the outputs.

- **This library makes a policy only of a controller that is what it
  says.** `Recoverable::spend_policy` and `Recoverable::recovery_policy`
  refuse a controller with another covenant ID than its output carries,
  and one with other names than its script holds. Shown by
  `a_policy_is_made_only_of_a_controller_that_is_what_it_says`.
- **This library writes no names that cannot be two controllers of
  the controller.** `RecoverableState::check` refuses a zero name, one
  output in both slots, and the controller's own ID in either slot.
  `Recoverable::genesis` refuses to build such an opening,
  `Recoverable::verify_genesis` refuses to take one, and
  `recovery_policy` refuses to make a repair that installs such names.
  Shown by `a_policy_is_made_only_of_a_controller_that_is_what_it_says`,
  `a_path_that_names_zero_opens_for_nothing`,
  `one_output_in_both_slots_opens_both_paths`,
  `a_recovery_that_installs_zero_closes_that_path_like_any_dead_name`
  and
  `a_recovery_that_installs_the_controllers_own_id_opens_that_path_to_anybody`.
  Each of those tests then builds the transaction past the library and
  shows what the script does with it. The controller's own ID at an
  opening is refused in code and not shown by a test: the covenant ID
  derives from the opening's outputs, which hold the names, so no test
  can write it among them. See
  [No script judges a name](#no-script-judges-a-name),
  [The controller's own covenant ID in a slot](#the-controllers-own-covenant-id-in-a-slot)
  and
  [The account's covenant ID in the spend slot](#the-accounts-covenant-id-in-the-spend-slot).
- **The signing library refuses a policy that names an account of the
  plan.** The policies of this library say which names their successor
  holds (`Policy::names`). The spend builder refuses a policy that comes
  back changed naming an account of the plan: the path that names it
  would ask for nothing but the account. Shown by
  `a_repair_that_names_an_account_of_the_spend_is_refused`, which also
  shows that every script passes that transaction when it is signed
  past the library.
- **The signing library follows each policy to what it asks for.** The
  policies of this library say which controller their path asks for among
  the inputs (`Policy::asks_for`). The spend builder refuses a policy that
  asks for a controller the plan does not hold
  (`another_key_chain_does_not_open_the_spend_path`), a policy that no
  account of the plan leads through to the controller that signs
  (`a_payment_repairs_nothing_on_the_side`), and two policies that ask for
  each other (`a_way_that_goes_round_in_a_circle_is_refused`).
- **The signing journal runs the whole path before it binds a key.**
  The signing library refuses, with a reason, an account that does not
  name the first policy of the path, or the controller that signs when
  there is no path, a payment that would move the account, a repair
  that is not this key chain's to sign, asked for as a repair, and a
  payment behind a recovery policy that names another key chain
  for spending: the last two ask for a controller the plan does not
  hold. What only a script can see, the journal refuses when it runs
  the assembled transaction: the last two again, with policies that do not
  say what they ask for. The signing library's own check passes for
  those. In each case the key stays free. The honest payment binds the
  key. Shown by `the_journal_runs_the_whole_path_before_it_binds_a_key`.
  That test asserts the refusal and the free key. Which script refuses
  such a transaction is shown by the tests of the spend path above.
- **A payment repairs nothing on the side.** A policy's script passes
  wherever the output it names is among the inputs, whether or not the
  account leads to that policy. Running the transaction does not show the
  difference. In the test one key chain is named for spending by the
  controller of a first account, and for recovery by the controller of
  a second account. A plan pays from the first account. Its path holds
  the first controller on its spend path and, as a further policy, the
  second controller on its recovery path, coming back naming a
  stranger's key chain for spending. Every script of that transaction
  passes. The signing library reads that a policy comes back under
  another script than it has (`Policy::changed` of kaa-account), and it
  refuses such a policy unless the plan is marked as a repair. Marked as
  a repair, it still refuses the plan: the second controller is on no
  way from an account of the plan to the controller that signs. In both
  cases the key stays free. So a journal that is asked for a payment
  changes no controller but its own, and one that is asked for a repair
  changes no controller of an account the caller did not name. Shown
  by `a_payment_repairs_nothing_on_the_side`.
- **One signature covers several accounts only when the caller names
  each.** The spend builder signs only a plan in which every account
  among the inputs is one the caller named: the plan's own account, or
  a further one (`Spend::beside`). See
  [Where the account stands](#where-the-account-stands) for the two
  layouts of `pairing.rs` and
  `a_further_account_is_signed_for_only_as_the_spend_names_it`.
- **The journal assembles a repair like a payment.** A repair with the
  account in it is the same assembly with the recovery policy on
  its recovery path, marked as a repair. The journal of the key chain
  named for recovery runs the repair, with its mass limits and the
  default relay fee floor, and binds its key only then. The repaired
  controller names the fresh key chain. Asked for the same repair
  without the mark, the journal refuses and binds no key. Shown by
  `the_journal_assembles_a_repair_like_a_payment`.
- **The two libraries meet over the same scripts.** Each takes a kit of
  its own over the same apps. The account's script and the address script are
  the same bytes through either kit. The recovery policy's
  script is the same bytes without the signing scheme in the kit, and
  beside a signing script compiled from an edited copy. Shown by
  `the_two_libraries_meet_over_the_same_scripts`.

What these checks do not cover:

- **Which policies a repair changes.** Marked as a repair, a plan is
  signed with any policy that changes on the way from an account the
  caller named to the controller that signs. The last part of
  `a_payment_repairs_nothing_on_the_side` shows it: the same plan, said
  to be a repair and with the second account named, is signed, every
  input passes, and the second account then stands behind the
  stranger's key chain. Whoever lets a key sign a repair has to read
  the plan step by step: which policies change, which accounts are named,
  and what each new name is the ID of. See
  [Whoever can open the recovery path holds the account](#whoever-can-open-the-recovery-path-holds-the-account).
- **A recovery path that changes no name.** The mark is about what a
  controller holds afterwards, not about the path it takes. A
  recovery policy on its recovery path with both names left as
  they are is no changed policy. In
  `the_key_chain_named_for_recovery_is_a_master_key` the key chain
  named for recovery pays out the coin at the account's address and moves the account
  that way. No policy changes in those two plans, so the test helper does
  not mark them as repairs, and the signing library signs them. The
  account's move is in the plan, as the controller the account names
  next.
- A repair without the account is not assembled by the signing library,
  which starts a transaction at an account. No journal runs such a
  repair before it binds a key.
- Neither library looks at what a new name leads to outside the plan:
  a name that no output carries, or a ring of names. The ID of the
  account passes `recovery_policy`, which does not know the account, and
  the spend builder refuses it only when that account is in the plan.
- A policy that does not say what it asks for and names is taken as it is
  given. The policies of this library always say it.
- The journal's own limits stand. Never restore an old copy of a
  journal and never run two. A transaction that never confirms uses up
  its key. See
  [kaa-sigscheme-ots's `docs/wallet.md`](../../sigscheme-ots/docs/wallet.md).

### Each rule is necessary

All in `necessity.rs`. Each case compiles a copy of the contract without
one `require` and lays out one transaction twice. The shipped script
must refuse it at the controller's input and at no other. The copy must
accept every input of it. A copy's generated Silverscript must be the
shipped one without the one line the rule compiles to. Each item below
names the rule that is removed and what then gets through.

- **`spend.co_spent()` in `spend`.** A payment with nothing beside the
  controller. The coin leaves to whoever built the transaction. Shown
  by `without_the_spend_rule_the_spend_path_asks_for_nobody`.
- **`recovery.co_spent()` in `recover`.** A repair with nothing beside
  the controller. A stranger installs two names and then pays. Shown by
  `without_the_recovery_rule_anybody_replaces_both_names`.
- **`tx.outputs[OpAuthOutputIdx(this.activeInputIndex - 1,
  0)].scriptPubKey == tx.inputs[this.activeInputIndex - 1].scriptPubKey`
  in `spend`.** A payment in which the account comes back naming another
  controller.
  The recovery controller has no say any more. The copy keeps the
  condition around the rule, with nothing in it. Shown by
  `without_the_pin_the_spend_path_moves_the_account`.
- **`next.value == self.value` in `spend`.** A payment that takes 1 KAS
  out of the controller. Shown by
  `without_the_value_rules_the_controllers_value_leaves_on_either_path`.
- **`next.value == self.value` in `recover`.** A repair that does the
  same. Shown by
  `without_the_value_rules_the_controllers_value_leaves_on_either_path`.

`every_require_of_the_source_is_in_the_table` counts the `require`s of
the source against these five cases. A rule added to the source fails
there until it has a case.

Two more tests of `necessity.rs` say what the rule about the input
before the controller rests on:

- **The condition around it.** At input 0 the rule asks for nothing. A
  copy that refuses input 0 instead (`require(this.activeInputIndex >
  0);`) is 236 bytes, one less, and moves no account. But no order of
  the four inputs of a repair of the first level by the second passes
  it, where the shipped script passes two, both with the second level at
  input 0. The copy needs one more input right before the second level:
  a covenant input whose first authorized output holds the script it
  had, such as the fixture. A coin of whoever pays the fee does not
  serve, since it authorizes no output. Shown by
  `with_input_0_refused_a_repair_through_a_lower_level_needs_one_more_input`.
- **Where the account's successor stands.** The rule reads the
  account's successor by its binding. An output outside every covenant
  that holds the account's script as it was, at output 0 and four other
  places, does not meet it while the account leaves to another
  controller further back: the controller refuses wherever the two
  stand. With the account kept, the transaction passes and the library
  finds the real successor. Shown by
  `with_a_decoy_at_the_accounts_index_the_pin_holds_the_real_successor`.
- **Where its own successor stands.** No rule of the source says it.
  With the successors of the controller and of an input beside it in
  each other's places, a spend and a recovery pass, and every other rule
  follows the successor there: another name, a lower value, an account
  that moves and a missing named controller are refused. Shown by
  `the_successor_stands_at_any_output_and_every_rule_follows_it`.

The rules the compiler writes for `emits next` are not in the source and
cannot be removed this way. They are shown by
`on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`
and `a_recovery_installs_the_names_its_witness_gives` in `paths.rs`.

### The scripts are what the documents say

All in `generated.rs`. These tests run no transaction.

- The checked-in Silverscript of the script is byte for byte what the
  pinned compiler writes, and nothing else lives beside it. Shown by
  `checked_in_silverscript_is_current`.
- The app holds one actor. It has one entry for each path, the spend
  entry takes no argument, and the source imports nothing. Shown by
  `each_app_holds_one_actor_with_the_expected_entries`.
- The script is 237 bytes. Shown by
  `the_script_sizes_are_the_recorded_ones`.

## What the script leaves open

### Whoever can open the recovery path holds the account

The recovery path checks that the recovery controller is among the
inputs, and its own successor: one output, bound to its input, with
its value. It does not look at the rest of the transaction. So a repair may
also do the following.

- **Pay out what the account holds.** Beside the recovery controller,
  with both names left as they were, the coin at the account's address leaves to
  whoever built the transaction
  (`the_recovery_path_also_spends_what_the_account_holds` in
  `paths.rs`).
- **Move the account.** Beside the recovery controller the account comes
  back naming any controller. It is then spent beside that controller
  with no recovery policy in the transaction, and the controller
  it left no longer speaks for it
  (`a_recovery_may_also_move_the_account_to_another_controller` in
  `paths.rs`).
- **Install any spend controller**, which then pays
  (`beside_its_recovery_controller_the_controller_comes_back_holding_two_new_names`
  in `paths.rs`).

A recovery controller is a master key, not a limited one. It does
everything the spend controller does, and more. The script has no delay,
no veto and no limit for a repair, and none is designed here.

A real signature in the recovery slot does not change that. A key chain
named for recovery leaves both names as they are and pays the account's
coin to an ordinary address, and it moves the account to a controller
of its choosing. Its signature covers each of those transactions, and
every input passes (`the_key_chain_named_for_recovery_is_a_master_key`
in `signed_paths.rs`). Whoever holds the key chain in the recovery slot
holds the account.

It is a master key for every controller that names it for recovery,
and it can use that in a transaction of another account. A recovery
path asks for the output it names among the inputs and does not ask
which account the transaction is about. In
`a_payment_repairs_nothing_on_the_side` in
`signed_paths.rs` one key chain is named for spending by the controller
of a first account and for recovery by the controller of a second. One
transaction pays from the first account and, in the same signature,
repairs the second account's controller so that it names a stranger's
key chain for spending. Every input passes. The signing library signs
that transaction only when its plan is marked as a repair, and refuses
it as a payment. The mark is the whole of that check:
[What the libraries check](#what-the-libraries-check) says what it does
not cover.

Whatever stands in the recovery slot must therefore authenticate the
whole repair itself: the two names, the account's successor if the
account is in the transaction, and every other input and output.

### The spend path returns the input before it as it was, and no more

The spend path requires that the input right before the controller
comes back with the script it had. An account that names the
controller stands there: the account asks for its controller at the
input right after its own. And an account's script holds the ID of its
controller. The controller itself comes back with
its script and its value. So the key that spends cannot move the
account, cannot replace either name and cannot take the controller's
value (`the_spend_path_does_not_move_the_account`,
`the_spend_path_changes_neither_name` and
`the_spend_path_keeps_the_controllers_value` in `paths.rs`).

The fixture in the spend slot agrees to every transaction. So these
refusals do not depend on what a spend controller would sign. The
account's own script allows the move, the fixture allows it, and the
recovery policy refuses. Without the rule the account leaves
(`without_the_pin_the_spend_path_moves_the_account` in `necessity.rs`).
A key chain in the spend slot fares no better. Its key signs the move,
the new names or the smaller value exactly, and the recovery
policy refuses
(`the_key_chain_that_spends_cannot_move_the_account` and
`the_key_chain_that_spends_cannot_change_the_two_names_or_take_the_controllers_value`
in `signed_paths.rs`).

This protection exists only behind a recovery policy. An account
that names a key chain directly has no recovery policy in its
transactions, and nothing holds its successor. Its key chain decides
everything the account does, including which controller the account
names next:
`an_account_that_names_a_key_chain_directly_moves_behind_a_recoverable_controller`
in `signed_paths.rs` uses exactly that to sign such an account over to
a recovery policy. Until then the account has no recovery path,
and a stopped key chain is the end of it. That last point follows from
the account's own rule. It is the subject of
[kaa-sigscheme-ots](../../sigscheme-ots/docs/security.md),
and no test here shows it.

The rule does not limit what leaves the account. The key that spends
pays out every coin: that is what the spend path is for. A repair
replaces a spend controller. It does not bring back what that spend
controller already paid out.

The rule holds for whatever stands right before the controller
(`beside_a_controller_on_its_spend_path_the_input_right_before_it_comes_back_with_the_script_it_had`
in `chain.rs`), and only for that input. In every order of the inputs
of a payment the account stands right before the controller that it
names, or refuses, and so the controller holds it in place
(`wherever_the_inputs_of_a_payment_stand_the_key_chain_that_spends_does_not_move_the_account`
in `pairing.rs`).

In a chain the rule holds no account for a lower level. A lower level
agrees through its spend path, and the account stands right before the
level it names, which is the level that is repaired. So a repair through
a lower level of this script moves the account in the same transaction
(`a_repair_by_a_level_of_this_script_moves_the_account_in_the_same_transaction`
in `chain.rs`). The key chain of the second level, and of the third,
repairs every level above its own and moves the account under one
signature
(`what_the_key_chain_of_each_level_does_in_one_transaction` in
`signed_chain.rs`).

The rule this replaces held input 0, and with it an account at input 0
behind which a lower level stood. A repair through a lower level then
moved the account only in a second transaction: in the first the lower
level installed an output of another script as the upper level's
recovery controller, and in the second that output moved the account.
That was a delay of one transaction, not a limit, and no document here
claimed more. With the account free to stand at any
input, that rule held a coin or a controller in front of the account,
and the key chain that spends moved the account away from its recovery
controller
(`in_the_rejected_design_the_key_chain_that_spends_moves_an_account_away_from_its_recovery_controller`
in `relative.rs`;
`with_the_shipped_account_the_rule_about_input_0_does_not_hold_an_account_behind_a_coin`
runs the shipped account beside that rule). See
[kaa-account's open questions](../../account/docs/open-questions.md#2-several-accounts-in-one-transaction).

### No script judges a name

No script here checks that a name is right. A name is a covenant ID,
every 32 bytes are one, and a wrong name looks like a right one. The
ways to get one wrong have no end: the controller's own ID, the
account's ID, a ring of names, an output that was never opened, zero.
A list of wrong names would never be complete, so the script holds
none. A wrong name is the mistake of whoever already holds the
authority to write it: whoever opens the controller, and later whoever
opens its recovery path. They catch it by verifying the opening behind
each name before they write it. See
[kaa-account's guide for type authors](../../account/docs/types.md#a-wrong-name-is-not-caught).

The libraries are held to another rule: they refuse every mistake they
can detect from what they are handed. This library refuses a zero name,
one output in both slots and the controller's own ID wherever it builds
or verifies names (`RecoverableState::check`), and the spend builder of
kaa-account refuses a policy that comes back naming an account of the
plan. What a name leads to outside the plan, no library can see. Each
section below says what the script does with a wrong name, and what
the libraries refuse of it.

In the scripts, zero is handled in one kind of place only: where a
script reads the covenant ID of one input it picks. A coin with no covenant binding
reads as zero there, the binding is optional, and it is easy to forget.
The account reads the covenant ID of the input right after it and never
comes to name zero (`an_account_never_comes_to_name_zero` in
kaa-account). This script reads the covenant ID of no input it picks. It asks for each name at any
input, and no input counts as an input of covenant zero. So zero is a
dead name here like any other: a path that names it never opens, and
it does not open to anybody
(`a_path_that_names_zero_opens_for_nothing` in `paths.rs`).

### The controller's own covenant ID in a slot

A path asks for an input of the covenant it names. `co_spent()` counts
the inputs of the transaction that carry that covenant ID, and the
controller is itself an input of its own covenant. So a controller that
holds its own ID in a slot has that path open with nothing beside it.

`a_recovery_that_installs_the_controllers_own_id_opens_that_path_to_anybody`
in `paths.rs` shows both cases:

- **Its own ID in the spend slot.** Anybody pays out what the account
  holds, with no spend controller in the transaction.
- **Its own ID in the recovery slot.** Anybody installs two names of
  their own, and what they name then pays.

Only whoever opens the recovery path can install such a name. It is a
mistake of whoever writes the names of a repair, not a way in for a
stranger. An opening cannot make the same mistake by the same means: the
covenant ID is derived from the opening output, which holds the names.
That last point is reasoned from how the ID is derived, not tested.
`Recoverable::genesis` and `Recoverable::verify_genesis` refuse the
controller's own ID all the same; no test can produce one.

The script does not refuse it, and the library does.
`Recoverable::recovery_policy`, which hands the controller out as a `Policy`
on its recovery path, refuses to make the policy of such a repair, in
either slot (`a_policy_is_made_only_of_a_controller_that_is_what_it_says`
in `signed_paths.rs`, and the test above, which asserts the refusal and
then builds the repair past the library). The controller that holds
its own ID passes the library's check of a live output in the test
above: reading what is on chain is not refused.

An account that names itself is frozen, not open: the account asks for
its controller at the input right after its own, and no transaction has
one output twice
([kaa-account](../../account/docs/security.md)). A recovery
policy asks for its two outputs at any input, so the same mistake
opens it.

No rule of the script refuses it, and none is to be added: see
[No script judges a name](#no-script-judges-a-name). The library's
refusal of the controller's own ID does not refuse the account's ID,
which is the next section, and it does not refuse the same mistake one
policy removed. Two recovery policies that name each other for recovery
each find the other among the inputs. A transaction that spends both on
their recovery paths needs nothing else. The same holds for any ring of
names among recovery policies. This follows from the rules of the
script, and no test in this package runs it. A ring cannot be seen from
inside one script. Whoever writes the names of a repair has to know what
each name leads to.

### The account's covenant ID in the spend slot

The same mistake with another name. A path asks for an input of the
covenant it names, and the account is an input of every payment. So a
controller that holds its account's ID as the spend name has its spend
path open beside the account alone.

`a_recovery_that_installs_the_accounts_id_opens_the_account_to_anybody`
in `paths.rs` runs it. A repair installs the account's ID as the spend
name and passes. The account still names the controller. Then a
payment of three inputs passes: the account, the controller and the
coin, and nobody who decides. Anybody pays from then on.

The script does not refuse it. `Recoverable::recovery_policy` does not
know which account the controller serves, and the test gets the policy
of that repair from it. The spend builder of kaa-account knows the
accounts of a plan, and refuses to sign a policy that comes back naming
one of them (`a_repair_that_names_an_account_of_the_spend_is_refused`
in `signed_paths.rs`). A repair without the account, or one that names
an account outside the plan, passes the libraries.

As with the controller's own ID, only whoever opens the recovery path
can install such a name. It is a mistake of whoever writes the names of
a repair, or the choice of whoever holds the recovery path. It is not a
way in for a stranger.

The test installs the account's ID as the spend name. By the same rule
the account's ID as the recovery name would open the recovery path
beside the account, to anybody. That is reasoned, and no test runs it.

This is one more case of a rule that holds throughout: no script
looks at what a name leads to, and a library sees only the names of
its plan. Whoever signs a repair has to know what each new name is the
ID of.

### Zero, and other names that no output carries

No input counts as an input of covenant zero, so a path that names zero
opens beside nothing, an ordinary coin included
(`a_path_that_names_zero_opens_for_nothing` in `paths.rs`, with a
controller opened past the library). The script accepts a repair that
installs zero, or any other 32 bytes. A name that no output carries
closes its path as zero does.
`a_recovery_that_installs_zero_closes_that_path_like_any_dead_name` in
`paths.rs` installs zero, and such a name, in the spend slot, in the
recovery slot and in both. Each repair passes, and afterwards a path
that names it does not open.

The library refuses zero: `Recoverable::genesis` builds no opening that
names it, `Recoverable::verify_genesis` takes none, and
`recovery_policy` makes no repair that installs it. Both tests assert
those refusals. A name that no output carries is a nonzero name like
any other to the library, and passes it.

Such a name closes a path for good wherever nothing can replace it, and
only the recovery path replaces names:

- In the spend slot it closes the spend path until a repair installs
  another name
  (`a_controller_that_names_the_placeholder_for_spending_cannot_take_its_spend_path`
  in `paths.rs` repairs a spend path that a closed policy closed).
- In the recovery slot it closes the recovery path for good. The two
  names stay what they are.
- In both slots it leaves a controller that nothing spends again. An
  account is spent only beside its controller, so everything the account
  holds stays where it is.

The script cannot check what a name leads to. The names stand in the
script of the controller's successor, so a recovery controller that
authenticates every output has authenticated them. Whoever writes them
vouches for them.

### One output in both slots

The script does not ask that the two names differ. A controller can be
opened with one output in both slots, and a repair can install one.
That output then opens both paths: what speaks for payments also
replaces the names and moves the account
(`one_output_in_both_slots_opens_both_paths` in `paths.rs`). The
library asks it: `Recoverable::genesis`, `Recoverable::verify_genesis`
and `Recoverable::recovery_policy` each refuse one output in both slots
(the same test, and
`a_policy_is_made_only_of_a_controller_that_is_what_it_says` in
`signed_paths.rs`). The test builds the opening and the repair past
the library.

### Where the successor stands

An earlier version required on each path that the successor stand at the
output with the index the controller is spent at. That rule is removed:
the successor is the one output bound to the controller's input, and the
library and a reader find it by that binding.
`the_successor_stands_at_any_output_and_every_rule_follows_it` in
`necessity.rs` puts the successor at another output than the
controller's index. A spend and a recovery pass there, and the library
finds the successor where it stands. No transaction was found in which
anybody gains by the place.

What was tried with the successor at another output:

| Path of the copy | Attempt | Result |
| --- | --- | --- |
| Spend | The misplaced successor holds another name. | refused by the controller |
| Spend | The misplaced successor holds less value. | refused by the controller |
| Spend | The account comes back naming another controller. | refused by the controller |
| Spend | An output the controller does not name stands in for the spend controller. | refused by the controller |
| Recovery | The misplaced successor holds other names than the witness gives. | refused by the controller |
| Recovery | The misplaced successor holds less value. | refused by the controller |
| Recovery | An output the controller does not name stands in for the recovery controller. | refused by the controller |

That is a list of attempts, not a proof.

### In a chain, every level is a key to the levels above it

The recovery path of a level opens when the controller of the level
below is among the inputs, on either of that controller's paths. So:

- The spend controller of the second level repairs the first
  (`the_second_level_repairs_the_first` in `chain.rs`), and in the same
  transaction pays out what the account holds and moves the account
  (`a_repair_by_a_level_of_this_script_moves_the_account_in_the_same_transaction`
  in `chain.rs`).
- The spend controller of the third level repairs the second and the
  first in one transaction
  (`the_last_level_repairs_every_level_above_it_in_one_transaction` in
  `chain.rs`).

Every spend controller in a chain is therefore a key to the account, and
a lower one does everything a higher one does. A chain of three levels
has three such keys. What a level adds is a remedy for the levels above
it. It is not a limit on anything.

`signed_chain.rs` runs the two repairs with a key chain in every spend
slot. The second level's key chain repairs the first level
(`a_recovery_controller_that_is_itself_a_controller_repairs_the_level_above`),
and the third level's key chain repairs the second and the first in one
transaction
(`the_last_level_repairs_every_level_above_it_in_one_transaction`). So
the key chain of every lower level is a master key for the account, as
the key chain named for recovery is. In one transaction each lower
level's key chain repairs every level above its own, pays out the
account's coin and moves the account, and reaches no level of its own
or below
(`what_the_key_chain_of_each_level_does_in_one_transaction`). A second
transaction adds nothing to that: what a key chain reaches depends on
the controllers that name it, and it changes none at its own level or
below. That last point is reasoned from the rules of the script.

Where a lower level may stand in a repair is run in every order of the
inputs, each with the outputs in each rotation forwards and backwards
(`wherever_the_inputs_of_a_repair_by_the_second_level_stand_the_two_rules_decide`
and
`wherever_the_inputs_of_a_repair_by_the_third_level_stand_the_two_rules_decide`
in `pairing.rs`). Each order that passes with the account as it was also
passes with the account moved.

## Races and history

`a_payment_and_a_recovery_spend_the_same_controller_output` in
`paths.rs` builds a payment and a repair against one state of the
controller. Each passes the script engine, and both spend the
controller's one output. An output is spent once, so at most one of the
two can confirm. That last step is the rule of the UTXO set. No test
here exercises it.

`a_payment_signed_before_a_repair_is_void_after_it` in
`signed_paths.rs` does the same with real signatures. A payment signed
by the key chain named for spending and a repair signed by the key
chain named for recovery each pass, and both spend the same output of
the account and the same output of the recovery policy. The test
asserts that and no more. Which of the two confirms, no script run
shows.

What follows is reasoned from that rule, and not tested unless a test is
named:

- **A payment signed before a repair is void after it.** It names an
  output that the repair spent. The test in `paths.rs` builds the same
  payment against the output the repair leaves, and the controller
  refuses it: the spend controller of the payment is no longer named.
  With a key chain in the spend slot the void payment has also used up
  a key. A one-time key signs one message, and the controller of that
  key chain still waits for the key that signed. So that key chain
  stops, whether the repair replaced it or not.
- **A repair built before a payment is void after it** in the same way.
  Every payment spends the controller's output and creates another.
  Whether the authorization of such a repair serves again depends on
  what the recovery controller signs. For a key chain it does not: its
  signature covers the outputs the transaction spends. So the void
  repair has used up the next key of the chain that repairs, and that
  chain stops there as the spending one does. A key chain named for
  recovery that has stopped is itself repaired only by a level below
  it, if there is one. No recovery scheme other than a key chain is
  designed here.
- **A reorganization can restore an earlier state of the controller, and
  with it the earlier names.** A spend controller that a repair replaced
  speaks for the account again if the repair is reorganized away.
  Whoever relies on a repair waits until it is final. An input that
  disappears in a reorganization takes a signed transaction with it,
  and the one-time key that signed is used up.
- **A transaction in the same block as a repair that was built against
  the earlier state competes with it like any double spend.** Both spend
  the controller's one output.

None of this is exercised on a node. What a transaction that never
confirms costs a key chain, and what its journal can and cannot
prevent, is in
[kaa-sigscheme-ots's `docs/wallet.md`](../../sigscheme-ots/docs/wallet.md)
and [`docs/security.md`](../../sigscheme-ots/docs/security.md).

## A spend controller that was replaced

A repair that replaces the spend controller does not spend it.
`beside_its_recovery_controller_the_controller_comes_back_holding_two_new_names`
in `paths.rs` checks that the replaced spend controller is not among the
inputs of the repair. Its output stays where it is, with its value,
under its own script. It no longer opens the spend path: a payment
beside it is refused by the recovery policy (the same test, and
`the_second_level_repairs_the_first` in `chain.rs`).

With a key chain the same holds. The controller of the key chain that
was replaced is not among the inputs of the repair. Afterwards its own
script still accepts its key, and the recovery policy no longer
names it
(`a_second_key_chain_named_for_recovery_repairs_a_stopped_account` in
`signed_paths.rs`).

Nothing in this package reclaims that output or its value. What can
still be done with it is the matter of its own script.

It is not gone either. A later repair can name it again, because the
recovery path installs whatever names its witness gives. The same test
ends with a repair that installs the first spend controller once more.

The outputs of this package's script keep what they hold. The script
has no entry that lets its value leave. A recovery policy keeps its
value on both paths and cannot be burned
(`the_spend_path_keeps_the_controllers_value`,
`a_recovery_keeps_the_controllers_value` and
`on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`
in `paths.rs`). A closed policy never moves
(`the_closed_policy_is_one_output_and_refuses_to_be_spent` in
kaa-policy-closed). So what such an output holds, 2 KAS each in the
tests, stays in it for good, whether an account still leads to it or
not.

## Assumptions

- **The framework holds** as documented in
  [kaa-account](../../account/docs/security.md).
- **Every opening was verified, down to the last.** The account's, the
  recovery policy's, and the opening of each output it names:
  `Recoverable::verify_genesis` for a recovery policy,
  `Closed::verify_genesis` of kaa-policy-closed for a closed policy, and
  the check of its own type for anything else. For a key chain of the
  tests that is `Ots::verify_genesis` of kaa-sigscheme-ots. For a chain
  that is every level. Each check also needs the funding transaction to
  have been accepted on the intended network, which the caller
  establishes. An opening shows the first state of a lineage. The two
  names move on with every repair.
- **Whatever stands in a slot authenticates everything the transaction
  does**, the successors of the account and of the recovery
  policy included. Nothing in this package checks that. For the
  one-time-signature sigscheme in the last two test files it is the
  claim of
  [kaa-sigscheme-ots](../../sigscheme-ots/docs/security.md),
  with the assumptions made there.
- **The keys of whatever signs are handled as their scheme requires.**
  A one-time key signs one message. The signing journal of
  kaa-sigscheme-ots enforces that within limits of its own: never
  restore an old copy of a journal, and never run two. See
  [its `docs/wallet.md`](../../sigscheme-ots/docs/wallet.md).
- **The covenant rules of the pinned engine** are what consensus
  enforces: one covenant ID per lineage, and `OpCovInputCount`,
  `OpAuthOutputCount` and `OpAuthOutputIdx` as the engine implements
  them.
- **The pinned Argent compiler** translates the contracts as the
  checked-in Silverscript shows.

## Not established

- **Acceptance by a node.** No node, no mempool and no relay is
  exercised. The tests run every input with no limit on script units. A
  transaction built by hand commits no compute budget, and no mass is
  computed for it. That is every transaction the tests build by hand,
  the refused ones among them. The signing library commits the compute
  budget it measured for each input, and the storage mass, of a
  transaction it assembles. Its journal runs a transaction under those
  budgets and checks the mass limits and the default relay fee floor
  before it binds a key, in the three journal tests of
  `signed_paths.rs` and in the example. That is the library's own
  arithmetic with mainnet parameters. It is not a node's verdict.
- **Any signature scheme.** None lives here, and none was reviewed
  here. The last two test files take the one-time-signature sigscheme
  of kaa-sigscheme-ots as it is.
  [Its `docs/security.md`](../../sigscheme-ots/docs/security.md)
  says what is not verified about it.
- **The composition beyond the transactions the tests run.**
  `signed_paths.rs` and `signed_chain.rs` run concrete transactions
  with one signature scheme. Another scheme in a slot is not tested.
- **Any recovery scheme but a second key chain.** A repair has no
  delay, no veto and no limit, and none is designed here.
- **That no other transaction gets through.** The tests are concrete
  transactions.
- **That the place of the successor guards nothing.** See
  [Where the successor stands](#where-the-successor-stands).
- **That only one of a payment and a repair confirms.** See above.
- **A repair without the account, run before a key is bound.** The
  signing library starts a transaction at an account. The one such
  repair with a real key chain is built by hand and signed with a key
  held in memory.
- **That an account which names a key chain directly cannot be
  repaired.** Reasoned from the account's rule. No test here.
- **A ring of names** among recovery policies. Reasoned, not run.
- **The account's ID as the recovery name.** Reasoned, not run. The
  test installs it as the spend name.
- **Any check of which policies a repair changes.** The signing library
  has none beyond the mark that a plan is a repair and the rule that
  every changed policy stands on the way from an account the caller named
  to the controller that signs.
- **Chains of more than three levels.** The script holds no bound on
  their number.
- **A recovery policy in a spend slot.** The tests put one into
  a recovery slot only.
- **Tokens.** The library can assemble a kit that knows token programs.
  No test here moves a token. kaa-sigscheme-ots moves one from
  behind a policy in its
  [`tests/path.rs`](../../sigscheme-ots/tests/path.rs). That
  policy is a fixture, not a recovery policy.
- **Several accounts that name one recovery policy.** The script
  does not know which account it serves. No test here opens two accounts
  behind one controller. By the account's rule they never act in one
  transaction: each needs the controller right after itself. That is
  shown for the one-time-signature sigscheme in kaa-sigscheme-ots
  (`two_accounts_that_name_one_controller_never_act_in_one_transaction`),
  and reasoned for this script. In
  `a_signature_for_one_account_is_not_good_for_another_behind_the_same_key_chain`
  each of the two accounts has a recovery policy of its own.
- **Behavior under reorganization**, and two transactions of one
  controller in the same block.
- **Any independent review.** Nobody but the authors has read this code.
- **The Argent compiler and the Silverscript toolchain** themselves.

## No claim of post-quantum security

No claim of post-quantum security is made here, and none follows from
anything here.

The script of this package verifies no signature, and neither does the
closed policy, as the checked-in Silverscript of each shows. That is not
a security property of an account. An account behind a recovery policy
is spent by whatever stands in its slots, and by every level below. A
statement about any signature scheme would be a statement about those
controllers, about the framework's two scripts and about every other way
the account's holdings can move. None of that was reviewed here.

The last two test files and the example put one-time signatures in the
slots. That changes nothing in this section. No claim of post-quantum
security is made for that scheme, for its composition with a
recovery policy, or for an account behind either.

## What a recovery policy does not protect against

- **A flawed or open controller in a slot.** An output anybody can spend
  in either slot gives the account to anybody. The fixture of the tests
  is such an output.
- **Whoever can open the recovery path.** It holds the account outright.
- **Whoever can open the spend path**, for everything the account holds
  at that time.
- **A mistake in the names of a repair.** Zero, a name that no output
  carries, the controller's own ID, the account's ID, a ring of names,
  or one output in both slots. The script accepts each. The libraries
  refuse zero, one output in both slots, the controller's own ID, and
  the account's ID when that account is in the plan. A name that no
  output carries, a ring of names, and an account's ID outside the plan
  pass them. See [No script judges a name](#no-script-judges-a-name).
- **A repair that is signed without being read.** A plan marked as a
  repair is signed with every policy that changes on the way from an
  account the caller named, the controller of another account
  included, if that controller names the same key chain for recovery
  and the caller names that account.
- **A key chain that stops at the last level.** Nothing repairs the last
  level.
- **A one-time key spent on a transaction that never confirms.** A
  payment and a repair that race each other are such a case.
- **An account that names a sigscheme directly.** No recovery
  policy is in its transactions. It has no recovery path until its
  sigscheme signs it over to a recovery policy.
- **A relying party that does not verify every opening.**
- **Its own bugs.** This is research code.
