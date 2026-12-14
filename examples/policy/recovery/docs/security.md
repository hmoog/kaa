# kaa-examples-policy-recovery: security

What the recovery policy guarantees, the tests that show it, what it
assumes, and what is not verified. That an asset moves only in a
transaction that spends its account, and the account only with the
controller it names at the input right after it, is the framework's
guarantee ([kaa-core-account](../../../../core/account/README.md)).

## What it guarantees

> A recovery policy is spent only beside one of the two outputs it
> names. Beside its spend controller it comes back as it was, and the
> input right before it comes back with the script it had. Beside its
> recovery controller it comes back holding the two names its witness
> gives. On either path it comes back as one output of its own script,
> with its value.

An account behind a recovery policy is exactly as sound as what stands
in its slots, and in the slots of every level below. A path asks only
that the output it names is among the inputs. That shows the output is
there, not that its owner agreed to the transaction. So a sigscheme in a
slot must authenticate everything the transaction does with what the
account holds. A recovery policy in a slot leaves that to the
controllers it names in turn, down to the last level.

## Who holds what

| Whoever holds | Can | Cannot |
| --- | --- | --- |
| The spend controller | pay out everything the account holds | move the account, close it, change either name, change the policy's value, open the recovery path |
| The spend controller, while the policy names no recovery controller yet | all that a recovery controller can: it opens both paths | change the policy's value |
| The recovery controller | replace both names, with or without the account in the transaction; with it, also move the account, close it and pay out what it holds | change the policy's value |
| The spend controller of a lower level | repair every level above its own, move the account and pay out what it holds, in one transaction | change its own level |

A repair needs only the recovery controller, so a spend controller that
is lost or used up never has to sign again. A repair replaces a spend
controller. It does not bring back what that spend controller already
paid out.

## The recovery controller is a master key

Nothing limits a repair: no delay, no veto, no bound on what it moves.
Whoever holds the recovery controller holds the account. With both
names left as they are, it pays out the account's coins and moves the
account to a controller of its choosing. The same holds for the spend
controller of every lower level, for the levels above it.

It is a master key for every recovery policy that names it, not only for
the one of the account a transaction is about. A recovery path does not
ask which account a transaction serves. One signature can pay from a
first account and repair the policy of a second account that names the
same controller for recovery. The signing library signs that only when
the spend is marked as a repair and the caller names the second account
beside the first. The mark says that a policy comes back changed, not
which one or why. A repair that leaves both names as they are needs no
mark at all. Whoever lets a key sign a repair reads all of it: which
policies change, which accounts are named, and what each new name is
the ID of.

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
| The policy's own ID | opens that path to anybody: the policy is an input of its own covenant | refuse it |
| The account's ID, in the spend slot | opens the account to anybody: the account is an input of every payment | refuse it when the account is in the spend |
| The account's ID, in the recovery slot | opens the recovery path beside the account, to anybody | refuse it when the account is in the spend |
| Two recovery policies that name each other for recovery | each opens the other's recovery path with nothing else | let a repair install it |

## Evidence

Every transaction in these tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on. That is not acceptance by a node. A
test that expects a refusal names the inputs that must refuse, and every
other input must pass.

The one exception: where the tests of every order of the inputs
(`pairing.rs`) also reorder the outputs after the sigscheme has signed,
the sigscheme's input is not run. The engine and the compiler are the
[pinned versions](../../../../docs/building.md#pinned-versions).
Transactions built by hand run with no limit on script units and no
mass. For a transaction it assembles, the signing library computes
compute budgets, storage mass and the default relay fee floor by its own
arithmetic. `paths.rs`, `chain.rs` and `necessity.rs` put a fixture that
checks nothing in the slots, except in the test of the pin at input 0,
so what they show is the policy's own doing. The files that sign put
the one-time-signature sigscheme of
[kaa-examples-sigscheme-ots](../../../sigscheme/ots/README.md) in the slots.

| Property | Test |
| --- | --- |
| An opening is one output that holds the policy's script with the two names stated. It is no opening of a policy with other names, nor of one that names no recovery controller, yet or ever. | `a_controller_is_opened_as_one_output_that_holds_the_two_names` |
| The spend path opens beside the spend controller, also when it stands behind the coin, and beside no other output, not even one of the same script in another lineage. | `beside_its_spend_controller_the_controller_passes_and_both_come_back_as_they_were`, `only_the_output_it_names_for_spending_opens_the_spend_path`, `the_spend_path_does_not_say_where_the_spend_controller_stands` |
| On the spend path the account does not move, neither name changes, and the value stays. | `the_spend_path_does_not_move_the_account`, `the_spend_path_changes_neither_name`, `the_spend_path_keeps_the_controllers_value` |
| The recovery path opens beside the recovery controller and no other, needs neither the account nor the spend controller, and installs exactly the names of its witness. A spend controller that a repair replaced opens nothing, and a later repair installs it again. | `beside_its_recovery_controller_the_controller_comes_back_holding_two_new_names`, `only_the_output_it_names_for_recovery_opens_the_recovery_path`, `a_recovery_installs_the_names_its_witness_gives` |
| On the recovery path the value stays, and the account may move and its coins leave. | `a_recovery_keeps_the_controllers_value`, `a_recovery_may_also_move_the_account_to_another_controller`, `the_recovery_path_also_spends_what_the_account_holds` |
| On either path the policy comes back as one output of its own script, at any output. | `on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`, `the_controller_stands_at_any_input_and_its_successor_at_any_output`, `the_successor_stands_at_any_output_and_every_rule_follows_it` |
| A policy that names no recovery controller yet recovers beside its spend controller, which names a recovery controller through that path. One that names none ever never takes its recovery path, and its spend path works. The library writes zero and the spend controller's ID in the recovery slot only through these two names, and `Recoverable::recovery_policy` refuses a path that never opens. | `a_policy_that_names_no_recovery_controller_yet_recovers_beside_its_spend_controller`, `a_policy_that_names_no_recovery_controller_ever_cannot_take_its_recovery_path`, `the_library_names_zero_and_the_spend_controller_only_by_their_names` |
| The spend path does not let the account close, because the pin wants the account back. The recovery path does. | `the_spend_path_does_not_let_the_account_close_and_the_recovery_path_does` |
| Names the script does not judge: zero and dead names, the policy's own ID, the account's ID, one output in both slots. The libraries refuse zero for spending and the policy's own ID, and write zero and the spend controller in the recovery slot only by their names. A dead name and the account's ID pass `Recoverable::recovery_policy`, and the spend builder refuses the account's ID. | `a_recovery_that_installs_zero_closes_that_path_like_any_dead_name`, `a_spend_path_that_names_zero_opens_for_nothing`, `a_recovery_that_installs_the_controllers_own_id_opens_that_path_to_anybody`, `a_recovery_that_installs_the_accounts_id_opens_the_account_to_anybody`, `one_output_in_both_slots_opens_both_paths` |
| A payment and a repair against one state both pass and spend the same outputs. | `a_payment_and_a_recovery_spend_the_same_controller_output`, `a_payment_signed_before_a_repair_is_void_after_it` |
| A level is repaired by the level below. The last level repairs every level above it in one transaction beside the account, a lower level is repaired without the account, and the last level, which names no recovery controller, ever, has its recovery path refused beside its own spend controller and the level above. | `the_second_level_repairs_the_first`, `a_level_is_opened_only_by_the_controller_below_it_and_that_one_only_beside_the_output_it_names`, `the_last_level_repairs_every_level_above_it_in_one_transaction`, `a_lower_level_is_repaired_without_the_account`, `the_last_level_names_no_recovery_controller_and_nothing_repairs_it` |
| The same chain with the one-time-signature sigscheme at every level, and what each level's sigscheme reaches. | `a_recovery_controller_that_is_itself_a_recovery_policy_repairs_the_level_above`, `a_level_is_opened_only_by_the_controller_below_it_and_that_one_only_by_its_own_key_chain`, `what_the_key_chain_of_each_level_does_in_one_transaction` |
| The pin holds whatever stands right before the policy, refuses an ordinary coin there, finds the successor by its binding, and holds no account for a lower level. | `beside_a_controller_on_its_spend_path_the_input_right_before_it_comes_back_with_the_script_it_had`, `with_a_decoy_at_the_accounts_index_the_pin_holds_the_real_successor`, `a_repair_by_a_level_of_this_script_moves_the_account_in_the_same_transaction` |
| In every order of the inputs of a payment and of two repairs, the inputs that refuse are exactly those the account's rule and the pin name, and a level on its spend path that comes back changed is refused at each of four inputs. | `wherever_the_inputs_of_a_payment_stand_the_key_chain_that_spends_does_not_move_the_account`, `wherever_the_inputs_of_a_repair_by_the_second_level_stand_the_two_rules_decide`, `wherever_the_inputs_of_a_repair_by_the_third_level_stand_the_two_rules_decide`, `a_level_on_its_spend_path_keeps_itself_wherever_it_stands` |
| A payment runs the account, the policy, the sigscheme and the coin. The policy's witness is the same bytes in every payment, and the sigscheme does over 50 times the policy's script units. Without the sigscheme, or with another sigscheme, the policy refuses. | `a_payment_runs_three_scripts_and_only_one_of_them_checks_a_signature`, `without_the_controller_that_signs_the_account_is_not_spent`, `another_key_chain_does_not_open_the_spend_path` |
| The sigscheme that spends signs each forbidden transaction exactly, and the policy refuses it: a move, new names, a changed value, a second successor or none, the recovery path. Outputs stand in any of 120 orders. | `the_key_chain_that_spends_cannot_move_the_account`, `the_key_chain_that_spends_cannot_change_the_two_names_or_take_the_controllers_value`, `a_payment_passes_in_every_order_of_its_outputs_and_the_controller_stays_one_output`, `the_key_chain_that_spends_does_not_open_the_recovery_path` |
| A signature for one account is not good for another behind the same sigscheme. | `a_signature_for_one_account_is_not_good_for_another_behind_the_same_key_chain` |
| A second sigscheme, named for recovery, repairs an account whose spend controller has stopped, with its own next key, and is a master key. | `a_second_key_chain_named_for_recovery_repairs_a_stopped_account`, `the_key_chain_named_for_recovery_is_a_master_key` |
| An account that names a one-time-signature sigscheme directly moves behind a recovery policy and keeps its ID. | `an_account_that_names_a_key_chain_directly_moves_behind_a_recovery_policy` |
| The libraries refuse a policy that is not what it says, names that cannot be its two controllers, a policy that names an account of the spend, and two policies that ask for each other. | `a_policy_is_made_only_of_a_controller_that_is_what_it_says`, `a_repair_that_names_an_account_of_the_spend_is_refused`, `a_way_that_goes_round_in_a_circle_is_refused` |
| The signing journal runs the whole transaction before it binds a key, signs a changed policy only in a spend marked as a repair, and a policy of another account only when the caller names that account. | `the_journal_runs_the_whole_path_before_it_binds_a_key`, `a_payment_repairs_nothing_on_the_side`, `the_journal_assembles_a_repair_like_a_payment` |
| The signing library signs for several accounts only when the caller names each. Built by hand, one signature already spends from two accounts, and moves a second account in a payment of the first. | `one_key_chain_named_by_two_controllers_spends_from_both_accounts_in_one_transaction`, `a_key_chain_named_for_recovery_by_a_second_controller_moves_the_second_account_in_a_payment_of_the_first`, `a_further_account_is_signed_for_only_as_the_spend_names_it` |
| The two libraries build the same scripts, the checked-in Silverscript is current, the app holds one actor with the two entries, and the sizes are the ones quoted. | `the_two_libraries_meet_over_the_same_scripts`, `checked_in_silverscript_is_current`, `each_app_holds_one_actor_with_the_expected_entries`, `the_script_sizes_are_the_recorded_ones`, `what_the_controller_costs`, `what_a_repair_costs` |

### Each rule is necessary

These tests compile copies of the scripts with one rule cut or replaced.

| Property | Test |
| --- | --- |
| Without the spend rule, a payment passes with nothing beside the policy. | `without_the_spend_rule_the_spend_path_asks_for_nobody` |
| Without the recovery rule, a stranger installs two names and pays. | `without_the_recovery_rule_anybody_replaces_both_names` |
| Without the pin, a payment moves the account to another controller. | `without_the_pin_the_spend_path_moves_the_account` |
| Without the value rule, on either path, value leaves the policy. | `without_the_value_rules_the_controllers_value_leaves_on_either_path` |
| These are every `require` of the script. The pin asks nothing at input 0, and that is what lets a lower level stand there in a repair. | `every_require_of_the_source_is_in_the_table`, `with_input_0_refused_a_repair_through_a_lower_level_needs_one_more_input` |
| With a pin at input 0 in place of the shipped pin, the key that spends moves the account, the shipped account and one that asks for its controller anywhere alike. With a pin at an index the witness gives, it moves an account that asks anywhere. The shipped scripts refuse each of these moves. An account that asks anywhere also lets one signature move two accounts, is open to anybody when it names its own ID, and is frozen when it names zero. | `with_a_pin_at_input_0_the_key_chain_that_spends_moves_an_account_away_from_its_recovery_controller`, `an_index_of_the_account_in_the_witness_of_the_spend_path_does_not_close_it`, `with_the_shipped_account_the_rule_about_input_0_does_not_hold_an_account_behind_a_coin`, `the_shipped_scripts_refuse_each_of_these_moves`, `where_the_account_asks_anywhere_one_signature_moves_two_accounts_that_name_the_same_controller`, `where_the_account_asks_anywhere_an_account_that_names_its_own_id_is_open_to_anybody`, `where_the_account_asks_anywhere_an_account_that_comes_to_name_zero_is_frozen` |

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
- That the account's rule is needed beside the shipped pin. No copy
  runs an account that asks for its controller anywhere beside it.
- Anything about a signature scheme. The tests take the
  one-time-signature sigscheme as it is.
- A repair without the account signed through a signing journal. The
  one such repair with a one-time-signature sigscheme is built by hand.
- Chains of more than three levels, a recovery policy in a spend slot,
  both paths shut at once, tokens, and several accounts behind one
  recovery policy.
- A ring of names, and the account's ID in the recovery slot.
- Any independent review.
