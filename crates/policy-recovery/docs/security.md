# Security

What a recovery policy guarantees, what it leaves to whoever holds its
slots, and what is not established. The framework's own guarantees, that
a coin moves only beside its account and the account only beside the
controller it names, are in [kaa-account](../../account/README.md). Every
claim below is shown by a test in the [evidence](#evidence) table unless
it says otherwise.

## The claim

> A recovery policy is spent only beside one of the two outputs it
> names. Beside its spend controller it comes back as it was, and the
> input right before it comes back with the script it had. Beside its
> recovery controller it comes back holding the two names its witness
> gives. On either path it comes back as one output of its own script,
> with its value.

An account behind a recovery policy is exactly as sound as what stands
in its slots, and in the slots of every level below. A path asks only
that the output it names is among the inputs. That shows the output is
there, not that its owner agreed to the transaction, so whatever stands
in a slot must authenticate the whole transaction itself.

## Who holds what

| Whoever holds | Can | Cannot |
| --- | --- | --- |
| The spend controller | pay out everything the account holds | move the account, change either name, change the policy's value, open the recovery path |
| The recovery controller | replace both names, move the account and pay out what it holds, with or without the account in the transaction | change the policy's value |
| The spend controller of a lower level | repair every level above its own, move the account and pay out what it holds, in one transaction | change its own level or any level below |

A repair replaces a spend controller. It does not bring back what that
spend controller already paid out.

## A key chain named for recovery is a master key

Nothing limits a repair: no delay, no veto, no bound on what it moves.
Whoever holds the controller in the recovery slot holds the account.
With both names left as they are, it pays out the account's coins and
moves the account to a controller of its choosing. The same holds for
the spend controller of every lower level, for the levels above it.

It is a master key for every recovery policy that names it, not only for
the one of the account a transaction is about. A recovery path does not
ask which account a transaction serves. One signature can pay from a
first account and repair the policy of a second account that names the
same key chain for recovery. The signing library signs that only when
the spend is marked as a repair and the caller names the second account
beside the first. The mark says that a policy comes back changed, not
which one or why. A repair that leaves both names as they are needs no
mark at all. Whoever lets a key sign a repair reads all of it:
which policies change, which accounts are named, and what each new name
is the ID of.

## Recovery does not depend on reused one-time keys

A repair needs only the recovery controller among the inputs. The spend
controller it replaces is not in the transaction, so a lost or used-up
spend key never has to sign again. The key chain named for recovery
signs the repair with its own next key, and the repair installs a fresh
key chain for spending, which then pays with its own first key.

## Old names come back only if a repair writes them

What the code shows:

- Only the recovery path changes a name. The spend path returns both
  names as they were.
- A repair installs exactly the two names its witness gives.
- A spend controller that a repair replaced opens nothing afterwards.
  Its output stays where it is, under its own script, with its value.
- A transaction signed for the state before a repair spends an output
  the repair spent. Once the repair confirms, that transaction is void.
  This is the rule of the UTXO set and is not run here.

What it does not show: that an old name stays out. Nothing refuses one.
No script and no library keeps a record of the names a policy held, and
a later repair can install a replaced controller again, since the
recovery path installs whatever names its witness gives. No test runs
that. That an old name does not come back rests on whoever writes the
names of a repair, and on finality (below).

## Races and reorganizations

- **Revocation does not reach transactions in the same block.** A
  repair revokes the spend controller only once it is ordered. A
  payment that spends the policy's output as it stood before the repair,
  in the same block or in a parallel one, competes with the repair as a
  double spend. If the payment is ordered first, it confirms and the repair is
  void.
- **A reorganization can restore a previous state.** If a repair is
  reorganized away, the policy holds its previous names again, and the
  spend controller it replaced speaks for the account again. Whoever
  relies on a repair waits until it is final. A transaction a
  reorganization removes has still used up the one-time key that signed
  it.
- **A repair can race payments signed before it.** A payment and a
  repair built against one state of the policy each pass, and both spend
  the policy's one output. At most one of them confirms. Whichever
  loses is void, and the one-time key that signed it is used up, so
  that key chain stops. A stopped spend key chain is what the recovery
  path repairs. A key chain that stands in a recovery slot itself and
  stops leaves that recovery path closed for good. In a chain every key
  chain stands in a spend slot, and the level below, if there is one,
  repairs it.

None of this is run on a node. It follows from the rule that an output
is spent once.

## Names the script does not judge

No script checks a name. A name is a covenant ID, and a wrong one looks
like a right one. Only whoever opens a policy, or later its recovery
path, can write a name, so a wrong name is that holder's mistake and not
a way in for a stranger. The libraries refuse what they can see:

| A slot that names | What the script does | What the libraries do |
| --- | --- | --- |
| Zero | closes the path that names it: no input counts as an input of covenant zero | refuse it |
| An output that does not exist | closes the path that names it | let it pass |
| The policy's own ID | opens that path to anybody: the policy is an input of its own covenant | refuse it |
| One output in both slots | that output opens both paths | refuse it |
| The account's ID, in the spend slot | opens the account to anybody: the account is an input of every payment | refuse it when the account is in the spend |
| The account's ID, in the recovery slot | opens the recovery path beside the account, to anybody (reasoned, not run) | refuse it when the account is in the spend |
| Two recovery policies that name each other for recovery | each opens the other's recovery path with nothing else (reasoned, not run) | let a repair install it |

## Why the pin holds the input right before

Two rules keep an account beside its recovery policy: the account asks
for its controller at the input right after it, and the spend path holds
the input right before the policy. Copies with other rules show that
both are needed. With an account that asks for its controller anywhere
and a pin at input 0, the key that spends puts something else at input
0 and moves the account away from its recovery controller. A pin at an
index the witness gives does not help, because the key that spends
writes the witness. The shipped account beside a pin at input 0 is moved
too, behind a coin at input 0. The shipped scripts refuse each of these
moves, and the libraries refuse each layout before anything is signed.

Each `require` of the script is needed as well. A compiled copy without
it accepts a transaction the shipped script refuses at the policy's
input and nowhere else:

| Without | What gets through |
| --- | --- |
| The spend controller among the inputs | a payment with nothing beside the policy |
| The recovery controller among the inputs | a stranger installs two names and pays |
| The pin | a payment that moves the account to another controller |
| The value, on either path | a transaction that takes value out of the policy |

## Evidence

Every test runs transactions in Rusty Kaspa's script engine with
covenant rules on. A test that expects a refusal names the inputs that
refuse, and every other input must pass. `paths.rs`, `chain.rs` and
`necessity.rs` put a fixture that checks nothing in the slots, so what
they show is the policy's own doing. The files that sign put the
one-time-signature sigscheme of
[kaa-sigscheme-ots](../../sigscheme-ots/README.md) in the slots.

| Property | Test |
| --- | --- |
| An opening is one output that holds the policy's script with the two names stated. It is no opening of a policy with other names, nor of a closed policy. | `a_controller_is_opened_as_one_output_that_holds_the_two_names` |
| The spend path opens beside the spend controller, wherever it stands, and beside no other output, not even one of the same script in another lineage. | `beside_its_spend_controller_the_controller_passes_and_both_come_back_as_they_were`, `only_the_output_it_names_for_spending_opens_the_spend_path`, `the_spend_path_does_not_say_where_the_spend_controller_stands` |
| On the spend path the account does not move, neither name changes, and the value stays. | `the_spend_path_does_not_move_the_account`, `the_spend_path_changes_neither_name`, `the_spend_path_keeps_the_controllers_value` |
| The recovery path opens beside the recovery controller and no other, needs neither the account nor the spend controller, and installs exactly the names of its witness. A spend controller that a repair replaced opens nothing. | `beside_its_recovery_controller_the_controller_comes_back_holding_two_new_names`, `only_the_output_it_names_for_recovery_opens_the_recovery_path`, `a_recovery_installs_the_names_its_witness_gives` |
| On the recovery path the value stays, and the account may move and its coins leave. | `a_recovery_keeps_the_controllers_value`, `a_recovery_may_also_move_the_account_to_another_controller`, `the_recovery_path_also_spends_what_the_account_holds` |
| On either path the policy comes back as one output of its own script, at any output. | `on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`, `the_controller_stands_at_any_input_and_its_successor_at_any_output`, `the_successor_stands_at_any_output_and_every_rule_follows_it` |
| A slot that names the closed policy is closed, and the other path works. | `a_policy_that_names_the_closed_policy_for_recovery_cannot_take_its_recovery_path`, `a_policy_that_names_the_closed_policy_for_spending_cannot_take_its_spend_path` |
| Names the script does not judge: zero and dead names, the policy's own ID, the account's ID, one output in both slots. The libraries' refusals come first in each. | `a_recovery_that_installs_zero_closes_that_path_like_any_dead_name`, `a_path_that_names_zero_opens_for_nothing`, `a_recovery_that_installs_the_controllers_own_id_opens_that_path_to_anybody`, `a_recovery_that_installs_the_accounts_id_opens_the_account_to_anybody`, `one_output_in_both_slots_opens_both_paths` |
| A payment and a repair against one state both pass and spend the same outputs. | `a_payment_and_a_recovery_spend_the_same_controller_output`, `a_payment_signed_before_a_repair_is_void_after_it` |
| A level is repaired by the level below, the lowest repairs every level above it in one transaction, with or without the account, and nothing repairs the last level. | `the_second_level_repairs_the_first`, `a_level_is_opened_only_by_the_controller_below_it_and_that_one_only_beside_the_output_it_names`, `the_last_level_repairs_every_level_above_it_in_one_transaction`, `a_lower_level_is_repaired_without_the_account`, `the_last_level_names_the_closed_policy_and_nothing_repairs_it` |
| The same chain with a key chain at every level, and what each level's key chain reaches. | `a_recovery_controller_that_is_itself_a_recovery_policy_repairs_the_level_above`, `a_level_is_opened_only_by_the_controller_below_it_and_that_one_only_by_its_own_key_chain`, `what_the_key_chain_of_each_level_does_in_one_transaction` |
| The pin holds whatever stands right before the policy, refuses an ordinary coin there, finds the successor by its binding, and holds no account for a lower level. | `beside_a_controller_on_its_spend_path_the_input_right_before_it_comes_back_with_the_script_it_had`, `with_a_decoy_at_the_accounts_index_the_pin_holds_the_real_successor`, `a_repair_by_a_level_of_this_script_moves_the_account_in_the_same_transaction` |
| In every order of the inputs of a payment and of two repairs, the inputs that refuse are exactly those the account's rule and the pin name. | `wherever_the_inputs_of_a_payment_stand_the_key_chain_that_spends_does_not_move_the_account`, `wherever_the_inputs_of_a_repair_by_the_second_level_stand_the_two_rules_decide`, `wherever_the_inputs_of_a_repair_by_the_third_level_stand_the_two_rules_decide`, `a_level_on_its_spend_path_keeps_itself_wherever_it_stands` |
| Each `require` is needed, and the condition around the pin is what lets a lower level stand at input 0. | `every_require_of_the_source_is_in_the_table`, `without_the_spend_rule_the_spend_path_asks_for_nobody`, `without_the_recovery_rule_anybody_replaces_both_names`, `without_the_pin_the_spend_path_moves_the_account`, `without_the_value_rules_the_controllers_value_leaves_on_either_path`, `with_input_0_refused_a_repair_through_a_lower_level_needs_one_more_input` |
| Without the pin, or with an account that asks for its controller anywhere, the key that spends moves the account. The shipped scripts refuse it. | `with_a_pin_at_input_0_the_key_chain_that_spends_moves_an_account_away_from_its_recovery_controller`, `an_index_of_the_account_in_the_witness_of_the_spend_path_does_not_close_it`, `with_the_shipped_account_the_rule_about_input_0_does_not_hold_an_account_behind_a_coin`, `the_shipped_scripts_refuse_each_of_these_moves`, `where_the_account_asks_anywhere_one_signature_moves_two_accounts_that_name_the_same_controller`, `where_the_account_asks_anywhere_an_account_that_names_its_own_id_is_open_to_anybody`, `where_the_account_asks_anywhere_an_account_that_comes_to_name_zero_is_frozen` |
| A payment runs three scripts, and only the sigscheme checks a signature. Without it, or with another key chain, the policy refuses. | `a_payment_runs_three_scripts_and_only_one_of_them_checks_a_signature`, `without_the_controller_that_signs_the_account_is_not_spent`, `another_key_chain_does_not_open_the_spend_path` |
| The key chain that spends signs each forbidden transaction exactly, and the policy refuses it: a move, new names, a changed value, a second successor or none, the recovery path. Outputs stand in any of 120 orders. | `the_key_chain_that_spends_cannot_move_the_account`, `the_key_chain_that_spends_cannot_change_the_two_names_or_take_the_controllers_value`, `a_payment_passes_in_every_order_of_its_outputs_and_the_controller_stays_one_output`, `the_key_chain_that_spends_does_not_open_the_recovery_path` |
| A signature for one account is not good for another behind the same key chain. | `a_signature_for_one_account_is_not_good_for_another_behind_the_same_key_chain` |
| A second key chain repairs a stopped account with its own next key, and is a master key. | `a_second_key_chain_named_for_recovery_repairs_a_stopped_account`, `the_key_chain_named_for_recovery_is_a_master_key` |
| An account that names a key chain directly moves behind a recovery policy and keeps its ID. | `an_account_that_names_a_key_chain_directly_moves_behind_a_recovery_policy` |
| The libraries refuse a policy that is not what it says, names that cannot be its two controllers, a policy that names an account of the spend, and two policies that ask for each other. | `a_policy_is_made_only_of_a_controller_that_is_what_it_says`, `a_repair_that_names_an_account_of_the_spend_is_refused`, `a_way_that_goes_round_in_a_circle_is_refused` |
| The signing journal runs the whole transaction before it binds a key, signs a changed policy only in a spend marked as a repair, and a policy of another account only when the caller names that account. | `the_journal_runs_the_whole_path_before_it_binds_a_key`, `a_payment_repairs_nothing_on_the_side`, `the_journal_assembles_a_repair_like_a_payment` |
| One signature covers several accounts only when the caller names each. | `one_key_chain_named_by_two_controllers_spends_from_both_accounts_in_one_transaction`, `a_key_chain_named_for_recovery_by_a_second_controller_moves_the_second_account_in_a_payment_of_the_first`, `a_further_account_is_signed_for_only_as_the_spend_names_it` |
| The two libraries build the same scripts, the checked-in Silverscript is current, the app holds one actor with the two entries, and the sizes are the ones quoted. | `the_two_libraries_meet_over_the_same_scripts`, `checked_in_silverscript_is_current`, `each_app_holds_one_actor_with_the_expected_entries`, `the_script_sizes_are_the_recorded_ones`, `what_the_controller_costs`, `what_a_repair_costs` |

## Established, assumed, not established

**Established**, for the transactions the tests build: what the claim
and the evidence say, by local execution in Rusty Kaspa's script engine
with covenant rules on, at the [pinned versions](../../../docs/building.md#pinned-versions).
That is not acceptance by a node. Transactions built by hand run with no
limit on script units and no mass. For a transaction it assembles, the
signing library computes compute budgets, storage mass and the default
relay fee floor by its own arithmetic.

**Assumed:**

- The framework holds as kaa-account documents it.
- Every opening is verified, down to the last controller of every
  level, and each funding transaction was accepted on the intended
  network.
- Whatever stands in a slot authenticates the whole transaction.
- The keys of whatever signs are handled as their scheme requires. A
  signing journal is never restored from an old copy and never run
  twice.
- The covenant rules of the pinned engine are what consensus enforces,
  and the pinned Argent compiler translates the script as the
  checked-in Silverscript shows.

**Not established:**

- Acceptance by a node, mempool and relay behaviour, and behaviour under
  reorganization.
- That no other transaction gets through. The tests are concrete
  transactions, not a proof. That the place of a successor guards
  nothing is a list of attempts.
- Anything about a signature scheme. The tests take the
  one-time-signature sigscheme as it is.
- A repair without the account signed through a signing journal. The
  one such repair with a key chain is built by hand.
- Chains of more than three levels, a recovery policy in a spend slot,
  both slots closed at once, tokens, and several accounts behind one
  recovery policy.
- A ring of names, and the account's ID in the recovery slot.
- Any independent review.

No claim of post-quantum security is made for the recovery policy, for
its composition with any sigscheme, or for an account behind it.
