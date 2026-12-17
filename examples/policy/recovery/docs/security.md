# kaa-examples-policy-recovery: security

What the recovery policy guarantees, the tests that show it, what it
assumes, and what is not verified. That an asset moves only in a
transaction that spends its account, and the account only beside the
controller it names, which receives the reference to the account, is the
framework's guarantee
([kaa-core-account](../../../../core/account/README.md)).

## What it guarantees

> A recovery policy is spent only beside one of the two outputs it
> names, and that output receives the reference to the policy. On its
> spend path it answers only a caller that is only spent, asks its spend
> controller about a spend, and comes back as it was. On its recovery
> path it answers every caller and comes back holding the two names its
> witness gives. It asks its recovery controller about a change if its
> caller is changed or it comes back holding other names, and about a
> spend otherwise. On either path it comes back as one output of its
> own script, with its value.

An account behind a recovery policy is exactly as sound as what stands
in its slots, and in the slots of every level below. A path asks only
that the output it names is among the inputs and receives the reference
to the policy. That shows the output is there and was asked, not that
its owner agreed to the transaction. So a sigscheme in a slot must
authenticate everything the transaction does with what the account
holds. A recovery policy in a slot leaves that to the controllers it
names in turn, down to the last level.

## Who holds what

| Whoever holds | Can | Cannot |
| --- | --- | --- |
| The spend controller | pay out everything the account holds | move the account, close it, change either name, change the policy's value, open the recovery path |
| The spend controller, while the policy names no recovery controller yet | all that a recovery controller can: it opens both paths | change the policy's value |
| The recovery controller, a sigscheme | replace both names, with or without the account in the transaction; with it, also move the account, close it and pay out what it holds | change the policy's value |
| The spend controller of a lower level | pay out everything the account holds, through every level above its own | move the account, close it, change a name of any level, its own included |
| The recovery controller of the last level | all that a recovery controller can, for every level of the chain in one transaction | change a policy's value |

A repair needs only the controller that decides it and the levels
between, so a spend controller that is lost or used up never has to
sign again. A repair replaces a spend controller. It does not bring
back what that spend controller already paid out.

A chain has one controller that changes things. If the recovery
controller of the last level is lost, every spend controller still
pays, and no name of the chain is ever replaced.

## The recovery controller is a master key

Nothing limits a repair: no delay, no veto, no bound on what it moves.
Whoever holds the recovery controller of the last level holds the
account. With every name left as it is, it pays out the account's
coins, and it moves the account to a controller of its choosing.

It is a master key for every recovery policy that names it, not only for
the one of the account a transaction is about. It answers one caller in
a transaction, though: its witness starts with one caller reference,
which names one input. So one signature does not pay from a first
account and repair the policy of a second account that names the same
controller for recovery. That takes a transaction of its own. Whoever
lets a key sign a repair reads all of it: which policies change, and
what each new name is the ID of.

## A replaced controller stays out until a repair names it again

Only the recovery path changes a name, and a repair installs exactly the
two names its witness gives. A spend controller that a repair replaced
opens nothing afterwards: its output stays where it is, under its own
script, with its value. A transaction signed for the state before a
repair spends an output the repair spent, so it is void once the repair
confirms. No script and no library keeps a record of past names, so a
later repair can install a replaced controller again, and a test shows
such a repair passing. That an old name does not come back rests on
whoever writes the names of a repair, and on finality.

## Races and reorganizations

- **A repair races payments signed before it.** A payment and a repair
  built against one state of the policy both spend its output, and each
  passes the script engine. Two such transactions never stand in one
  block. In parallel blocks the one ordered first confirms and the
  other is void. If a one-time key signed the loser, that key is used
  up and its sigscheme signs no more. In a spend slot, that is what the
  recovery path repairs. In a recovery slot, it leaves that path shut
  for good.
- **A reorganization can restore a previous state.** If a repair is
  reorganized away, the policy holds its previous names again, and the
  spend controller it replaced speaks for the account again. Whoever
  relies on a repair waits until it is final. A transaction a
  reorganization removes has still used up the one-time key that signed
  it.

## Names the script does not judge

No script checks a name. A name is a covenant ID, and a wrong one looks
like a right one. Only whoever opens a policy, or later its recovery
path, can write a name, so a wrong name is that holder's mistake and not
a way in for a stranger. The libraries refuse what they can see:

| A slot that names | What the script does | What the libraries do |
| --- | --- | --- |
| Zero, in the spend slot | shuts the spend path: no input counts as an input of covenant zero | refuse it |
| Zero, in the recovery slot | shuts the recovery path for good | write it only as `Recovery::Never`, and refuse it as a recovery controller |
| The spend controller, in the recovery slot | that output opens both paths | write it only as `Recovery::NotYet`, and refuse it as a recovery controller |
| An output that does not exist | shuts the path that names it | let it pass |
| The policy's own ID, in the spend slot | shuts the spend path for every account: beside the account the policy receives the reference to the account, never one to itself | refuse it |
| The policy's own ID, in the recovery slot | opens the recovery path to anybody: spent without the account, the policy receives a reference to itself | refuse it |
| The ID of the account that names the policy | shuts that path: an account is no controller, and its witness starts with no reference to the policy | refuse it when the account is in the spend |
| Two recovery policies that name each other for recovery | each answers the other, so both recovery paths open with nothing else in the transaction | let a repair install it |

The last row is reasoning: no test runs it. The ID of another account
in a slot is a wrong name too, and
[kaa-core-account](../../../../core/account/docs/controllers.md#names)
says what it does.

## Evidence

Every transaction in these tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on. That is not acceptance by a node. A
test that expects a refusal names the inputs that must refuse, and every
other input must pass.

The one exception: where the tests of every order of the inputs
(`callers.rs`) also reorder the outputs after the sigscheme has signed,
the sigscheme's input is not run. The engine and the compiler are the
[pinned versions](../../../../docs/building.md#pinned-versions).
Transactions built by hand run with no limit on script units and no
mass. For a transaction it assembles, the signing library computes
compute budgets, storage mass and the default relay fee floor by its own
arithmetic. `paths.rs`, `chain.rs` and `necessity.rs` put a fixture that
checks nothing in the slots, so what they show is the policy's own
doing. The files that sign put the one-time-signature sigscheme of
[kaa-examples-sigscheme-ots](../../../sigscheme/ots/README.md) in the
slots.

| Property | Test |
| --- | --- |
| An opening is one output that holds the policy's script with the two names stated. It is no opening of a policy with other names, nor of one that names no recovery controller, yet or ever. | `a_controller_is_opened_as_one_output_that_holds_the_two_names` |
| The spend path opens beside the spend controller and beside no other output, not even one of the same script in another lineage. | `beside_its_spend_controller_the_controller_passes_and_both_come_back_as_they_were`, `only_the_output_it_names_for_spending_opens_the_spend_path` |
| The spend controller receives the reference to the policy, as only spent. With the reference to another input, or one that says changed, the policy refuses. The recovery controller receives the reference to the policy too: as changed if the policy comes back holding other names or its caller is changed, and as only spent otherwise. | `the_spend_controller_receives_the_reference_to_the_policy`, `the_recovery_controller_receives_the_reference_to_the_policy` |
| The policy reads the reference to its caller in its own witness, and the account holds that witness to the truth: with another reference there, the policy passes and the account refuses. Spent without the account, the policy passes on its spend path with any reference to a caller that is only spent, comes back as it was, and refuses one to a caller that is changed. | `the_account_checks_the_caller_reference_its_controller_reads`, `spent_without_its_caller_the_policy_answers_whatever_its_witness_says` |
| On the spend path the account does not move, neither name changes, and the value stays. | `the_spend_path_does_not_move_the_account`, `the_spend_path_changes_neither_name`, `the_spend_path_keeps_the_controllers_value` |
| A payment passes in each of the 24 orders of its inputs, each controller receiving the reference to its caller where that one stands. | `a_payment_passes_wherever_its_inputs_stand` |
| The recovery path opens beside the recovery controller and no other, needs neither the account nor the spend controller, and installs exactly the names of its witness. A spend controller that a repair replaced opens nothing, and a later repair installs it again. | `beside_its_recovery_controller_the_controller_comes_back_holding_two_new_names`, `only_the_output_it_names_for_recovery_opens_the_recovery_path`, `a_recovery_installs_the_names_its_witness_gives` |
| On the recovery path the value stays, and the account may move and its coins leave. | `a_recovery_keeps_the_controllers_value`, `a_recovery_may_also_move_the_account_to_another_controller`, `the_recovery_path_also_spends_what_the_account_holds` |
| On either path the policy comes back as one output of its own script, at any output. | `on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`, `the_successor_stands_at_any_output_and_every_rule_follows_it` |
| A policy that names no recovery controller yet recovers beside its spend controller, which names a recovery controller through that path. One that names none ever never takes its recovery path, and its spend path works. The library writes zero and the spend controller's ID in the recovery slot only through these two names, and `Recoverable::recovery_policy` refuses a path that never opens. | `a_policy_that_names_no_recovery_controller_yet_recovers_beside_its_spend_controller`, `a_policy_that_names_no_recovery_controller_ever_cannot_take_its_recovery_path`, `the_library_names_zero_and_the_spend_controller_only_by_their_names` |
| The spend path does not let the account close: an account that closes is changed, and the spend path answers no change. The recovery path does. | `the_spend_path_does_not_let_the_account_close_and_the_recovery_path_does` |
| Names the script does not judge: zero and dead names, the policy's own ID, the account's ID, one output in both slots. The policy's own ID shuts the spend path and opens the recovery path to anybody, and the account's ID shuts the spend path. The libraries refuse zero for spending and the policy's own ID, and write zero and the spend controller in the recovery slot only by their names. A dead name and the account's ID pass `Recoverable::recovery_policy`, and the spend refuses the account's ID. | `a_recovery_that_installs_zero_closes_that_path_like_any_dead_name`, `a_spend_path_that_names_zero_opens_for_nothing`, `a_recovery_that_installs_the_controllers_own_id_closes_the_spend_path_or_opens_the_recovery_path`, `a_recovery_that_installs_the_accounts_id_closes_the_spend_path`, `one_output_in_both_slots_opens_both_paths` |
| A payment and a repair against one state both pass and spend the same outputs. | `a_payment_and_a_recovery_spend_the_same_controller_output`, `a_payment_signed_before_a_repair_is_void_after_it` |
| The spend controller of a lower level pays through the levels above it, which take their recovery paths and come back as they were. It changes nothing: with a level above coming back holding another name, or the account moved, the lower level's spend path refuses the true reference, and the level above refuses any other. Nor does it change its own level. | `the_spend_controller_of_a_lower_level_pays_through_the_levels_above_it`, `the_spend_controller_of_a_lower_level_changes_nothing_above_it` |
| The recovery controller of the last level renames all three levels in one transaction, moves the account, and pays. A lower level is repaired without the account and without the levels above it, and serves them afterwards as before. | `the_recovery_controller_of_the_last_level_changes_every_level_and_moves_the_account`, `a_lower_level_is_repaired_without_the_account` |
| A level is asked only through the level that names it: not by the spend controller of the level below without that level, not by that level beside an output it does not name, and not by a level further down in its place. | `a_level_is_asked_only_through_the_controller_that_names_it` |
| In a chain whose last level names no recovery controller, ever, every spend controller pays, and nothing replaces a name or moves the account. | `a_chain_that_ends_in_no_recovery_controller_only_spends` |
| A payment by the spend controller of the second level passes in each of the 120 orders of its inputs, with the outputs in the order of the inputs and reversed. | `the_controllers_stand_at_any_input_and_their_successors_at_any_output` |
| The same chain with the one-time-signature sigscheme in every slot: the key chain of a lower level pays, the last key chain repairs every level in one transaction and a lower level without the account, and each key chain reaches exactly what its place in the chain gives it. | `the_key_chain_of_a_lower_level_pays_through_the_levels_above_it`, `the_last_key_chain_repairs_every_level_in_one_transaction`, `what_the_key_chain_of_each_level_does_in_one_transaction` |
| In every order of the inputs of a payment, with the outputs in ten orders, the payment passes, and with the account moved the policy's spend path refuses. The same for a payment by the key chain of a lower level: it passes, and with the account moved or the first level renamed the lower level's spend path refuses. | `wherever_the_inputs_of_a_payment_stand_the_key_chain_that_spends_does_not_move_the_account`, `wherever_the_inputs_stand_the_key_chain_of_a_lower_level_pays_and_changes_nothing` |
| A payment runs the account, the policy, the sigscheme and the coin. The policy's witness is the same bytes in every payment, and the sigscheme does over 50 times the policy's script units. Without the sigscheme, or with another sigscheme, the policy refuses. | `a_payment_runs_three_scripts_and_only_one_of_them_checks_a_signature`, `without_the_controller_that_signs_the_account_is_not_spent`, `another_key_chain_does_not_open_the_spend_path` |
| The sigscheme that spends signs each forbidden transaction exactly, and the policy refuses it: a move, new names, a changed value, a second successor or none, the recovery path. Outputs stand in any of 120 orders. | `the_key_chain_that_spends_cannot_move_the_account`, `the_key_chain_that_spends_cannot_change_the_two_names_or_take_the_controllers_value`, `a_payment_passes_in_every_order_of_its_outputs_and_the_controller_stays_one_output`, `the_key_chain_that_spends_does_not_open_the_recovery_path` |
| A signature for one account is not good for another behind the same sigscheme. | `a_signature_for_one_account_is_not_good_for_another_behind_the_same_key_chain` |
| A second sigscheme, named for recovery, repairs an account whose spend controller has stopped, with its own next key, and is a master key. | `a_second_key_chain_named_for_recovery_repairs_a_stopped_account`, `the_key_chain_named_for_recovery_is_a_master_key` |
| An account that names a one-time-signature sigscheme directly moves behind a recovery policy and keeps its ID. | `an_account_that_names_a_key_chain_directly_moves_behind_a_recovery_policy` |
| The libraries refuse a policy that is not what it says, names that cannot be its two controllers, a policy that names the account of the spend, and two policies that ask for each other. | `a_policy_is_made_only_of_a_controller_that_is_what_it_says`, `a_repair_that_names_an_account_of_the_spend_is_refused`, `a_way_that_goes_round_in_a_circle_is_refused` |
| The signing journal runs the whole transaction before it binds a key, a repair like a payment, and signs no path in which a policy does not ask for the controller right after it. | `the_journal_runs_the_whole_path_before_it_binds_a_key`, `a_payment_repairs_nothing_on_the_side`, `the_journal_assembles_a_repair_like_a_payment` |
| One sigscheme answers one caller in a transaction. Named for spending by the policies of two accounts, it does not spend from both in one transaction. Named for recovery by the policy of a second account, it does not move that account in a payment of the first. | `one_key_chain_answers_one_caller_in_a_transaction`, `a_key_chain_named_for_recovery_by_a_second_controller_moves_no_second_account_in_a_payment_of_the_first` |
| A kit over both apps gives the same account, address, recovery policy and sigscheme scripts whichever app comes first, the checked-in Silverscript is current, the app holds one actor with the two entries, and the sizes are the ones quoted. | `the_two_libraries_meet_over_the_same_scripts`, `checked_in_silverscript_is_current`, `each_app_holds_one_actor_with_the_expected_entries`, `the_script_sizes_are_the_recorded_ones`, `what_the_controller_costs`, `what_a_repair_costs` |

### Each rule is necessary

These tests compile copies of the script with one rule cut or replaced.

| Property | Test |
| --- | --- |
| Without the rule that the spend controller receives the reference to the policy, a payment passes with nothing beside the policy. | `without_the_spend_rule_the_spend_path_asks_nobody` |
| Without the rule that the recovery controller receives the reference to the policy, a stranger installs two names. | `without_the_recovery_rule_anybody_replaces_both_names` |
| Without the rule that its caller is only spent, a payment beside the spend controller moves the account to another controller. | `without_the_rule_that_its_caller_is_only_spent_the_spend_path_moves_the_account` |
| Without its caller's change in the reference to it on the recovery path, the spend controller of a lower level moves the account. | `without_its_callers_change_passed_on_a_lower_spend_controller_moves_the_account` |
| Without its own change in the reference to it on the recovery path, the spend controller of a lower level replaces the names of the level above it. | `without_its_own_change_passed_on_a_lower_spend_controller_replaces_the_names` |
| Without the value rule, on either path, value leaves the policy. | `without_the_value_rules_the_controllers_value_leaves_on_either_path` |
| These are every `require` of the script. | `every_require_of_the_source_is_in_the_table` |

## Assumptions

- **The framework holds** as kaa-core-account documents it.
- **Every opening is verified**, down to the last controller of every
  level, and each funding transaction was accepted on the intended
  network.
- **Every sigscheme in a slot authenticates** everything the
  transaction does with what the account holds, at every level.
- **Whoever signs a repair knows** what each new name is the ID of.
- **The keys of whatever signs are handled** as their scheme requires. A
  signing journal is never restored from an old copy and never run
  twice.
- **The covenant rules of the pinned engine** are what consensus
  enforces, and the pinned Argent compiler translates the script as the
  checked-in Silverscript shows.

## Not verified

- Acceptance by a node, mempool and relay behavior, which of two
  conflicting transactions confirms, and behavior under reorganization.
- That no other transaction gets through. The tests are concrete
  transactions, not a proof.
- That an input that is no controller cannot pass as the controller a
  caller names, beyond the cases the tests name. An account's witness
  never starts with a caller reference
  ([kaa-core-account](../../../../core/account/docs/controllers.md#names)).
- Anything about a signature scheme. The tests take the
  one-time-signature sigscheme as it is.
- A repair without the account signed through a signing journal. The
  one such repair with a one-time-signature sigscheme is built by hand.
- Chains of more than three levels, a recovery policy in a spend slot,
  both paths shut at once, tokens, and several accounts behind one
  recovery policy.
- A ring of names, the account's ID in the recovery slot, and the ID of
  another account in a slot.
- Any independent review.
