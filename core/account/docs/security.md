# kaa-core-account: security

What the framework guarantees, the tests that show it, what it assumes,
and what is not verified.

## What it guarantees

That an asset moves only in a transaction that spends its account, and
the account only with the controller it names at the input right after
it, is the framework's guarantee ([kaa-core-account](../README.md)). So an
account whose opening was checked is exactly as sound as the controller
it names ([the controller decides](../../../README.md#the-controller-decides)).

The framework protects an account from everybody except its controller.
With the controller, every coin and every token of the account may
leave, and the account may come to name any controller. Under an open
controller, which checks nothing, the tests show anybody moving the
account's coins and tokens anywhere.

## Evidence

Every transaction in these tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on. That is not acceptance by a node. A
test that expects a refusal names the input that must refuse.

Every controller in this crate's tests is an open controller, so each
refusal there is the account's, the address's or the token's own. Rows
that name another crate use that crate's controllers.

### What the scripts establish

| Property | Test |
| --- | --- |
| An account opens as exactly one output of the account script, naming the expected controller, under the covenant ID consensus derives for it. Every other opening is refused by `AccountCoin::verify_genesis`. | `genesis_creates_one_verified_account`, `genesis_verification_rejects_wrong_state_and_ambiguous_lineages` |
| The account is spent beside the controller it names and comes back with the same ID, state and value. | `the_account_is_spent_beside_the_controller_it_names_and_comes_back` |
| The account is spent only with the output it names at the input right after it. Not beside an ordinary coin, not beside another controller, even one with the same script, not with its controller at another input. | `the_account_is_not_spent_without_the_controller_it_names`, `the_controller_id_alone_separates_otherwise_identical_transactions` (kaa-examples-sigscheme-ots) |
| The account stands at any input, with its controller right after it. | `the_account_stands_at_any_input_with_its_controller_right_after_it` |
| Two accounts with controllers of their own act in one transaction, each right before its controller. Two accounts that name one controller never do. | `two_accounts_with_controllers_of_their_own_pay_in_one_transaction`, `two_accounts_that_name_one_controller_never_act_in_one_transaction` (kaa-examples-sigscheme-ots) |
| The account comes back as exactly one output under its ID, holding the account script, bound to its input, with its value, at any output. | `the_account_comes_back_as_one_output_bound_to_it_with_its_value`, `the_account_comes_back_as_one_output`, `the_account_comes_back_as_an_account` |
| A second output under the account's ID bound to its input, or a second successor of its controller, is refused wherever it stands. An output that starts a new lineage from the account's input is no successor and is not refused. | `a_second_output_bound_to_the_account_or_its_controller_is_refused_wherever_it_stands` |
| A script that reads the account's successor through its binding finds it in every order of the outputs, and never a decoy with the account's script, unbound or starting a lineage of its own. | `a_reader_finds_the_accounts_successor_by_its_binding_in_every_order` |
| With a decoy at the account's index, the recovery policy holds the real successor. | `with_a_decoy_at_the_accounts_index_the_pin_holds_the_real_successor` (kaa-examples-policy-recovery) |
| The account comes back naming the controller its witness gives, and no spend makes it name zero. An account opened naming zero is refused by `AccountCoin::verify_genesis` alone. | `the_account_holds_what_its_witness_names_and_never_zero`, `an_account_never_comes_to_name_zero` |
| Beside its controller the account closes: its witness names zero, in either form a witness pushes it, and no output carries its ID afterwards. Its reserve and its coins leave in that transaction, and a coin paid to the address later is released by nothing. Without its controller right after it, it does not close. | `a_close_takes_the_account_and_its_coins_once_and_for_good` |
| Behind a recovery policy the spend path does not let the account close, and the recovery path does. | `the_spend_path_does_not_let_the_account_close_and_the_recovery_path_does` (kaa-examples-policy-recovery), `only_what_opens_the_recovery_path_closes_an_account_behind_a_recovery_policy` (kaa-examples-sigscheme-schnorr) |
| A copy of the account's script outside every covenant never comes back as an account. The controller it names sweeps it with a close. | `a_copy_of_the_account_outside_every_covenant_is_only_swept_by_its_controller` |
| An account that names itself is frozen, and its coins stay where they are. | `an_account_that_names_itself_is_frozen` |
| A coin at the address is spent only in a transaction that spends its account. Not alone, not beside the controller without the account, not beside another account. | `a_coin_at_the_address_is_spent_only_beside_its_account` |
| One account input releases any number of coins, at any other input. | `one_account_input_releases_many_coins_anywhere_behind_the_controller` |
| An output at the address under a covenant ID of its own, which anybody can fund, leaves only beside its account, like a coin. The address does not look at that ID: the spend may drop it or carry it on. It is never the account's ID, because the account's lineage stays one output. | `a_coin_under_a_covenant_id_of_its_own_leaves_only_beside_its_account_and_may_carry_that_id_on`, `the_library_counts_only_unbound_coins_at_the_accounts_own_script_as_its_own` |
| The address depends on the account ID alone and stays when the account comes to name another controller. | `the_receive_address_depends_on_the_account_id_alone` |
| A deposit is an ordinary payment that touches neither the account nor its controller. | `a_deposit_is_an_ordinary_payment` |
| Under an open controller anybody moves a coin anywhere. | `with_an_open_controller_anybody_moves_a_coin_anywhere` |
| The two scripts are the listings in the tests, opcode by opcode, 88 and 34 bytes, and the address is the hash of the address script with the account ID in it. The witness that recreates the account or changes its controller, 123 bytes, is the controller it names next and its script as it was, and the one that closes it, 91 bytes, an empty push and that script. | `the_account_script_is_this_listing`, `the_address_script_is_this_listing`, `an_address_is_the_hash_of_the_template_with_the_account_id_in_it`, `each_signature_script_spends_the_account_as_it_was` |
| An account and an address are their script's bytes, field by field, of the script's size with an alignment of one and no padding on every target: bytes are read as one in place, at any offset, and written there. | `an_account_and_an_address_are_their_bytes_read_and_written_in_place` |
| Code put in place of a rule is padded with `OpNop` to the rule's block in the code: the script keeps its length, its successors and a kit's accounts carry the same code, `IsStandard` tells it apart, and longer code is refused. The default script is the standard one with zero in the slot. | `code_in_place_of_a_rule_keeps_the_length_and_is_seen`, `code_longer_than_the_rule_is_refused`, `the_default_is_the_standard_script_with_zero_in_the_slot` |

### What the engine and the compiler guarantee

The scripts rest on what the engine does. The controllers' scripts,
written in Argent, rest on what the compiler writes as well.

| Property | Test |
| --- | --- |
| The engine gives an input exactly the outputs bound to it under its own covenant ID, in the order they stand, and none to an input outside every covenant. | `the_engine_finds_for_an_input_only_the_outputs_bound_to_it_under_its_own_covenant_id` |
| An output bound to an input under an ID that input does not carry starts a new lineage. Under the ID the engine derives, it is valid and not counted as authorized by that input. Under any other ID the whole transaction is invalid. | `an_output_under_an_id_its_input_does_not_carry_is_a_new_lineage_or_the_transaction_is_invalid` |
| For `emits next`, the compiler requires that the input authorizes exactly one output and makes it the successor. | `the_compiler_requires_one_authorized_output_and_makes_it_the_successor` |

### Each rule is necessary

Each test takes one rule out of a copy of the scripts, and builds the
transactions that rule stops: the real scripts refuse them, and the copy
accepts every input. A copy puts code that does nothing of the rule in
place of its block, padded with `OpNop`, in the open bytes of the script
(`without_rule` of kaa-testing). Any build can make one: a copy is
another script, opened it is another account ID, and `IsStandard` of
kaa-testing tells it apart. Several end in a theft on the copy: an output under
the account ID that anybody can spend releases every coin at the address.

| Property | Test |
| --- | --- |
| Without the address's rule that an input carries the account ID, a coin leaves alone. | `a_coin_at_the_address_leaves_only_beside_its_account` |
| Without the rule that the controller stands right after the account, the account follows anything, and a coin leaves with no controller in the transaction. | `the_account_follows_only_the_controller_it_names` |
| Without the rule that zero closes, the account is made to name zero and then follows any ordinary coin right after it. | `an_account_never_comes_to_name_zero` |
| Without the rule that the next controller is 32 bytes, a name of 97 bytes, whose length makes `OpNop`, runs as code and turns the successor into a script anybody spends, and the coins at the address go with it. | `the_controller_named_next_is_32_bytes` |
| Without the rule of one successor, a second output under the account ID that anybody spends takes the coins at the address. An account with no successor is refused without the rule as well. | `the_account_comes_back_as_one_output` |
| Without the rule on the successor's value, the account's reserve is drained or changed. | `the_account_keeps_its_value` |
| Without the rule on the successor's script, the one output under the account ID is a script anybody spends, and the coins at the address go with it. | `the_account_comes_back_as_an_account` |
| Without the rule that a closed account authorizes no output, a close leaves an output under the account ID that anybody spends. | `a_closed_account_does_not_come_back` |
| Each rule is a block of its own. | `every_rule_is_a_block_of_its_own` |
| A token's safety rests on one rule of the address and one of the account: a copy without either accepts the theft whole. | `a_tokens_safety_rests_on_one_rule_of_the_address_and_one_of_the_account` |

### What the library refuses

The libraries check the same layouts before anything is signed, so that
a mistake in code that builds a transaction is refused with a reason
before a key is used: kaa-core-account's checks, and those of the spend
builder in [kaa-devkit-argent](../../../devkit/argent/README.md). These are
rules of the libraries, not of a script.

| Property | Test |
| --- | --- |
| `AccountCoin::check_paired` refuses an account not followed by the controller it names, the account as the last input, and an account with no successor, two, or one bound to another input. | `the_library_refuses_an_account_not_followed_by_the_controller_it_names` |
| `AccountCoin::check_paired` refuses two accounts that name one controller. | `the_library_refuses_two_accounts_that_name_one_controller` |
| `AccountCoin::enter` refuses an index the account does not stand at. | `the_library_refuses_to_enter_an_account_where_the_transaction_does_not_stand` |
| `Policy::check_laid_in` refuses a policy that holds the input before it behind an input that does not come back with its script, and a policy with no successor, two, or one bound to another input. | `a_policy_that_holds_the_input_before_it_is_refused_behind_an_input_that_changes` |
| `AccountCoin::next_account` refuses zero and the account's own ID, and `AccountCoin::verify_genesis` and `AccountCoin::check` an account that names zero. | `the_account_holds_what_its_witness_names_and_never_zero`, `an_account_that_names_itself_is_frozen` |
| `AccountCoin::check_closed` checks that a transaction closes the account as its script asks. | `a_close_takes_the_account_and_its_coins_once_and_for_good` |
| kaa-core-account takes any covenant ID, as the scripts do. `Framework::address` and everything built on it refuse account ID zero, and `Framework::account` and `AccountCoin::next_account` a controller of zero. | `the_receive_address_depends_on_the_account_id_alone`, `the_scripts_take_zero_and_the_kit_refuses_it` |
| `Framework::check_coins` counts only unbound outputs at the account's own address. This is the library's rule alone: the address script does not read its own covenant ID, so a bound output with that script is spent beside the account as well. | `the_library_counts_only_unbound_coins_at_the_accounts_own_script_as_its_own` |

The spend builder has no sigscheme of its own, so its refusals are
tested through the sigschemes, in the crates named. Each refusal comes
before a signing hash leaves the builder.

| Property | Test |
| --- | --- |
| A spend that closes the account names no next controller for it, and takes no path whose first policy keeps the account as it was. It has no successor of the account to give. | `a_spend_may_close_the_account_for_good`, `only_what_opens_the_recovery_path_closes_an_account_behind_a_recovery_policy` (kaa-examples-sigscheme-schnorr) |
| A policy that comes back changed is signed for only in a spend that says it is a repair. | `a_payment_repairs_nothing_on_the_side` (kaa-examples-policy-recovery), `a_repair_passes_with_the_controller_as_the_recovery_controller` (kaa-examples-sigscheme-schnorr, kaa-examples-sigscheme-schnorr-masked) |
| A policy on no way from an account of the spend to the signing sigscheme is refused, and so are policies that ask for each other in a circle. | `a_payment_repairs_nothing_on_the_side`, `a_way_that_goes_round_in_a_circle_is_refused` (kaa-examples-policy-recovery) |
| A policy that asks for a controller the spend does not hold is refused. | `another_key_chain_does_not_open_the_spend_path`, `the_journal_runs_the_whole_path_before_it_binds_a_key` (kaa-examples-policy-recovery), `the_journal_runs_a_path_before_it_binds_a_key` (kaa-examples-sigscheme-ots) |
| Every account among the inputs is one the caller named. A further account is refused when named twice, when it is the spend's own account, when it names no policy of the path, or when it names the policy another account names. | `a_further_account_is_signed_for_only_as_the_spend_names_it`, `one_key_chain_named_by_two_controllers_spends_from_both_accounts_in_one_transaction`, `a_key_chain_named_for_recovery_by_a_second_controller_moves_the_second_account_in_a_payment_of_the_first` (kaa-examples-policy-recovery) |
| A policy or an account that would come back naming an account of the spend is refused. | `a_repair_that_names_an_account_of_the_spend_is_refused`, `a_further_account_is_signed_for_only_as_the_spend_names_it` (kaa-examples-policy-recovery) |
| No output of the caller's continues the lineage of an input, or pays to a script the engine's `is_unspendable` names or to the address of account ID zero. | `the_library_pays_no_output_that_nobody_can_spend_and_makes_every_successor_itself` (kaa-examples-sigscheme-ots) |
| An order of the outputs must be an order of the spend's outputs, and must keep the order of a token transfer's outputs. | `the_library_checks_what_it_is_handed`, `token_outputs_stand_anywhere_in_the_order_of_their_transfer` (kaa-examples-sigscheme-schnorr-masked) |
| An output of the caller's that starts a covenant carries the ID for the place it stands. | `a_covenant_the_caller_starts_carries_the_id_for_the_place_it_stands` (kaa-examples-sigscheme-schnorr-masked) |

### A policy one level down

[`tests/policy.rs`](../tests/policy.rs) runs a policy with a spend slot
and a recovery slot, below an account, with open controllers in both
slots.

| Property | Test |
| --- | --- |
| A spend pulls in the spend controller, and takes no other. | `a_spend_pulls_in_the_spend_controller`, `the_spend_path_takes_no_other_controller` |
| The spend path changes neither the policy nor the account. | `the_spend_path_changes_neither_the_policy_nor_the_account` |
| Recovery pulls in the recovery controller, takes no other, and installs a new spend controller. | `recovery_pulls_in_the_recovery_controller_and_replaces_the_spend_controller`, `the_recovery_path_takes_no_other_controller` |
| On the recovery path the account may come to name another controller. | `the_recovery_path_may_move_the_account_away_from_the_policy` |
| A recovery that leaves the account alone does not need it in the transaction. | `recovery_needs_no_account_in_the_transaction` |
| Where a script asks for a name with `co_spent()`, zero is a dead name: a slot that names it never opens. | `installing_zero_closes_a_path_like_any_dead_name`, `a_policy_that_names_zero_is_open_to_nobody_and_closed_to_its_owner` |
| `co_spent()` does not say where the controller stands. | `the_policy_does_not_say_where_the_controller_stands` |

### Tokens

| Property | Test |
| --- | --- |
| The token program in use is the one the reference publishes, script for script. | `the_token_is_the_published_reference_program` |
| Tokens reach an account in an ordinary transfer or mint, without the account, its controller or a coin. | `tokens_reach_an_account_without_the_account_taking_part` |
| Tokens held at the address move in a transaction of the account, pointed at any one of its coins, and not pointed at anything else. | `tokens_at_the_address_move_beside_a_coin_there` |
| Tokens held by account ID move beside the account, with no coin. | `tokens_held_by_covenant_id_move_beside_the_account` |
| Tokens move with the account away from input 0. | `tokens_move_with_the_account_away_from_input_0` |
| Several token outputs, in both forms, merge in one transfer, and two tokens move in one transaction. | `several_token_outputs_merge_in_one_transaction`, `two_tokens_move_in_one_transaction` |
| A token does not move without its account beside the controller it names. | `a_token_does_not_move_without_its_account` |
| The token's own rules hold inside a transaction of the account, and `Transfer::check_all` gives the reason first. | `the_token_keeps_its_own_rules` |
| A sender tops up an output open to borrowed receive without the account, and `Transfer::check_closed_to_borrowing` refuses such inputs. | `a_sender_tops_up_the_accounts_tokens_without_the_account` |
| Under an open controller, anybody moves the account's tokens anywhere. | `under_an_open_controller_anybody_moves_the_tokens` |
| To a token held by account ID, any input of the account's lineage is the owner. Only the account can be such an input, because the lineage stays one output. | `what_a_token_takes_for_its_account_is_any_input_of_that_lineage`, `the_account_comes_back_as_one_output` |
| A transfer stored with a spend is read back as it was, and a field the library does not know is refused. | `a_transfer_is_stored_and_read_back_as_it_was` |

### Costs

| Property | Test |
| --- | --- |
| The account and each coin cost the same under every controller, as the README's table says. | `the_account_and_each_coin_at_the_address_cost_a_fixed_amount_under_every_controller` |
| A token transfer costs what the token program costs, as [tokens.md](tokens.md#what-it-costs) says. | `a_token_transfer_costs_what_the_token_program_costs` |
| A payment through the policy of these tests is larger than the same payment by an account that names its controller directly. | `what_the_policy_costs` |

## Assumptions

- **The account's opening was verified** with `AccountCoin::verify_genesis`.
  Nothing on chain ties a covenant ID to a genuine account. An account
  opened naming zero is open to everybody from its first spend.
- **The controller's opening was verified** with its own crate's check.
  The account cannot see what an ID leads to.
- **The controller keeps its side** of
  [controllers.md](controllers.md#what-a-controller-owes).
- **The covenant rules of the [pinned
  engine](../../../docs/building.md#pinned-versions)** are what consensus
  enforces: one covenant ID per lineage, `OpAuthOutputCount` and
  `OpAuthOutputIdx` as the engine implements them, and a covenant ID
  derived from the opening outpoint and outputs.
- **The account and the address are what `tests/scripts.rs` lists.**
  They are written by hand: no compiler stands between the listing and
  the script, and no tool checks the listing beyond these tests.
- **The token program is what its publisher says, and does what KCC-20
  says.** It is somebody else's code, and KCC-20 is a draft. A wallet
  takes the program for a token from a source it trusts, and learns a
  token output's state from the transaction that created it.

## Not verified

- Acceptance by a node, mempool policy, fee relay, and behavior under
  reorganization.
- What a wallet sees while one of two conflicting spends of an account
  is unconfirmed.
- Any independent review.
- The Argent compiler and the Silverscript toolchain themselves, which
  build the controllers' scripts.
- Any token program but the KCC-20 reference, and that one only by
  running it. The bound on token inputs inside its script was not
  exercised: `Transfer::check_all` and the Argent runtime refuse a fourth
  input first.
- What a hostile token program could do. By reasoning, its script runs
  only in its own inputs and nothing the account holds asks it for
  anything. No test runs a hostile program.
- How a token program that reads other inputs or outputs of the
  transaction meets a controller's layout.
- Finding the token outputs that name an account. Callers supply them.
