# kaa-core-account: security

What the framework guarantees, the tests that show it, what it assumes,
and what is not verified.

## What it guarantees

That an asset moves only in a transaction that spends its account, and
the account only beside the controller it names, which receives the
reference to the account, is the framework's guarantee
([kaa-core-account](../README.md)). So an account whose opening was
checked is exactly as sound as the controller it names
([the controller decides](../../../README.md#the-controller-decides)).

The framework protects an account from everybody except its controller.
With the controller, every coin and every token of the account may
leave, and the account may come to name any controller. An open
controller, which checks nothing, lets anybody do all of that.

## Evidence

Every transaction in these tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on. That is not acceptance by a node. A
test that expects a refusal names the input that must refuse.

Every controller in this crate's tests is an open controller, so each
refusal there is the account's or the address's own. The tests are one
for each rule of the two scripts, and no more: what a wallet checks is
tested in kaa-devkit-wallet, and what a policy or a sigscheme does with
the caller reference in the crate of each. Rows that name another crate
use that crate's tests.

### What the scripts establish

| Property | Test |
| --- | --- |
| An account opens as exactly one output of the account script, naming the expected controller, under the covenant ID consensus derives for it. Every other opening is refused by `AccountExt::verify_genesis`. | `genesis_creates_one_verified_account`, `genesis_verification_rejects_wrong_state_and_ambiguous_lineages` (kaa-devkit-wallet) |
| The account is spent beside the controller it names and comes back with the same ID, state and value. | `the_account_is_spent_beside_the_controller_it_names_and_comes_back` |
| The account is spent only beside the output it names. Not beside an ordinary coin, and not beside another controller that receives the reference to it, even one with the same script. | `the_account_is_not_spent_without_the_controller_it_names`, `the_controller_id_alone_separates_otherwise_identical_transactions` (kaa-examples-sigscheme-ots-contract) |
| The controller's signature script starts with the reference to the account: the account's input index, and whether the account is changed. The account refuses a reference that names another input, one that says changed of an account that is only spent, one that says only spent of an account that comes to name another controller or closes, and the same two bytes pushed by another opcode. `CallerRef::new` gives the reference to an account, changed as `Account::is_changed_by` says. What the reference holds takes a controller that reads it: a recovery policy whose own witness starts with the reference to another input than the account's passes, and the account refuses. | `the_controller_receives_the_reference_to_the_account`, `the_account_checks_the_caller_reference_its_controller_reads` (kaa-examples-policy-recovery-contract) |
| The account and its controller stand at any input: the account behind coins, a coin between the two, the controller in front of the account. | `the_account_and_its_controller_stand_at_any_input` |
| Two accounts with controllers of their own act in one transaction. Two accounts that name one controller never do, in any order of the inputs and whichever account the controller answers: the other one refuses. | `two_accounts_with_controllers_of_their_own_pay_in_one_transaction`, `two_accounts_that_name_one_controller_never_act_in_one_transaction` (kaa-examples-sigscheme-ots-contract) |
| The account comes back as exactly one output under its ID, holding the account script, bound to its input, at any output. | `the_account_comes_back_as_one_output_bound_to_it` |
| The account comes back naming the controller its witness gives, and no spend makes it name zero. An account opened naming zero is refused by `AccountExt::verify_genesis` alone. | `the_account_holds_what_its_witness_names_and_never_zero` |
| The controller named next is 32 bytes. The successor's script pushes it with the opcode its length makes, so a name of 31 or 33 bytes would name no controller and freeze the account, and one of 97 bytes makes `OpNop`: its bytes would run as code and make the successor a script anybody spends. Each is refused, beside a successor that holds exactly the script the name would make. | `the_controller_named_next_is_32_bytes` |
| Beside its controller the account closes: its witness pushes nothing for the next controller, and no output carries its ID afterwards. Its reserve and its coins leave in that transaction, and a coin paid to the address later is released by nothing. Zero in any other length neither closes nor names: 32 zero bytes, two, one, and the zero with a sign are refused. Without its controller, it does not close. | `a_close_takes_the_account_and_its_coins_once_and_for_good` |
| A closed account authorizes no output. A close beside an output under the account's ID is refused, whether that output is a script anybody spends or the account's own. | `a_closed_account_does_not_come_back` |
| Behind a recovery policy the spend path does not let the account close, and the recovery path does. | `the_spend_path_does_not_let_the_account_close_and_the_recovery_path_does` (kaa-examples-policy-recovery-contract), `only_what_opens_the_recovery_path_closes_an_account_behind_a_recovery_policy` (kaa-examples-sigscheme-schnorr-contract) |
| A coin at the address is spent only in a transaction that spends its account. Not alone, not beside the controller without the account, not beside another account. | `a_coin_at_the_address_is_spent_only_beside_its_account` |
| One account input releases any number of coins, at any other input. | `one_account_input_releases_many_coins_wherever_they_stand` |
| The address depends on the account ID alone and stays when the account comes to name another controller. | `an_address_is_the_hash_of_the_template_with_the_account_id_in_it`, `the_receive_address_depends_on_the_account_id_alone` (kaa-devkit-wallet) |
| The two scripts are the listings in the tests, opcode by opcode, 89 and 34 bytes, and the address is the hash of the address script with the account ID in it. The witness that names a controller next, the same one (`AccountOperation::Keep`) or another (`ChangeController`), 124 bytes, is that controller and the account's script as it was, and the one that closes it (`Close`), 92 bytes, an empty push and that script. `Account::next_account` gives the account each leaves, and none for the close. | `the_account_script_is_this_listing`, `the_address_script_is_this_listing`, `an_address_is_the_hash_of_the_template_with_the_account_id_in_it`, `each_signature_script_spends_the_account_as_it_was` |
| An account and an address are their script's bytes, field by field, of the script's size with an alignment of one and no padding on every target, and a signature script ends with them. | `an_account_and_an_address_are_the_bytes_of_their_scripts` |
| The default account and the default address are the scripts with zero in the slot. | `the_default_is_the_script_with_zero_in_the_slot` |

### What the library refuses

The libraries check the same layouts before anything is signed, so that
a mistake in code that builds a transaction is refused with a reason
before a key is used: kaa-devkit-wallet's checks, and those of a spend
in [kaa-devkit-argent](../../../devkit/argent/README.md). These are
rules of the libraries, not of a script.

| Property | Test |
| --- | --- |
| `Live<Account>::check_continued` finds the account at any input and refuses an account without the controller it names among the inputs, an account that is no input, and an account with no successor, two, or one bound to another input. | `the_library_refuses_an_account_without_the_controller_it_names` (kaa-devkit-argent) |
| `Live<Account>::check_continued` refuses two accounts that name one controller. | `the_library_refuses_two_accounts_that_name_one_controller` (kaa-devkit-argent) |
| The fee of a transaction that spends an outpoint twice is refused, and so is the storage mass of one without an input or with a zero amount. The relay floor is a number for any committed storage mass. | `the_library_counts_no_fee_and_no_mass_for_a_transaction_a_node_would_not_take` (kaa-devkit-argent) |
| `TxContextExt::account` appends the account as the next input of a transaction and its successor as the next output, bound to that input, or no output for an account that closes, and refuses a successor that names zero or the account itself. | `the_library_enters_an_account_at_the_next_input_and_binds_its_successor_to_it` (kaa-devkit-argent) |
| `Policy::check_laid_in` refuses a policy at another input than the one given, and a policy with no successor, two, or one bound to another input. `Policy::signature_script` puts the reference to the policy's caller where its witness starts. | `a_policy_is_laid_in_at_its_input_with_one_successor_and_its_caller_reference` (kaa-devkit-argent) |
| `Live<Account>::next_account` refuses zero and the account's own ID. | `the_account_holds_what_its_witness_names_and_never_zero`, `the_library_enters_an_account_at_the_next_input_and_binds_its_successor_to_it` (kaa-devkit-argent) |
| `Live<Account>::check_closed` checks that a transaction closes the account as its script asks. | `a_close_takes_the_account_and_its_coins_once_and_for_good` |
| kaa-core-account takes any covenant ID, as the scripts do. `AddressExt::try_new` and everything built on it refuse account ID zero, and `AccountExt::try_new` and `Live<Account>::next_account` a controller of zero. | `the_receive_address_depends_on_the_account_id_alone`, `the_scripts_take_zero_and_the_wallet_layer_refuses_it` (kaa-devkit-wallet) |
| `AddressExt::check_coins` counts only unbound outputs at the account's own address. This is the library's rule alone: the address script does not read its own covenant ID, so a bound output with that script is spent beside the account as well. | `the_library_counts_only_unbound_coins_at_the_accounts_own_script_as_its_own` (kaa-devkit-wallet) |

A spend has no sigscheme of its own, so its refusals are tested through
the sigschemes, in the crates named. Each refusal comes before the
function that signs is called.

| Property | Test |
| --- | --- |
| A spend does one thing to its account. One that closes it has no next account and no successor of the account to give, and one that is given a controller afterwards closes no longer. Nothing is released at the address of a closed account, so a closing spend with an output there gets no message, and one that would take its change there, or keeps a token output for the account, by its ID or at its address, is refused. A closing spend that pays everything out pays its fee and leaves no change. | `a_spend_may_close_the_account_for_good` (kaa-devkit-argent) |
| A spend writes each controller the reference to the input before it: as changed if the account is changed or a policy before it on the path is. A policy that is asked about a change and whose witness answers none is refused, so a spend that changes the account or closes it takes no path whose first policy keeps its caller as it was. | `the_key_chain_that_spends_cannot_move_the_account` (kaa-examples-policy-recovery-contract), `only_what_opens_the_recovery_path_closes_an_account_behind_a_recovery_policy` (kaa-examples-sigscheme-schnorr-contract) |
| The path runs as the account's way to the signing sigscheme does: a policy that does not ask for the controller right after it is refused, and so are policies that ask for each other in a circle. | `a_payment_repairs_nothing_on_the_side`, `a_way_that_goes_round_in_a_circle_is_refused`, `a_path_in_another_order_is_refused_before_a_key_signs` (kaa-examples-policy-recovery-contract) |
| The last policy of the path asks for the sigscheme that signs: one that asks for another controller is refused. | `another_key_chain_does_not_open_the_spend_path`, `the_journal_runs_the_whole_path_before_it_binds_a_key` (kaa-examples-policy-recovery-contract), `the_journal_runs_a_path_before_it_binds_a_key` (kaa-examples-sigscheme-ots-contract) |
| A spend is of one account. The policy of another account on the path is refused, and so is another account handed over as a policy. The scripts refuse the same: one controller answers one caller in a transaction. | `one_key_chain_answers_one_caller_in_a_transaction`, `a_key_chain_named_for_recovery_by_a_second_controller_moves_no_second_account_in_a_payment_of_the_first` (kaa-examples-policy-recovery-contract) |
| A policy that would come back naming the account is refused. | `a_repair_that_names_an_account_of_the_spend_is_refused` (kaa-examples-policy-recovery-contract) |
| A wallet lays a spend into a transaction with its witness open, signs what the spend gives it to sign for that transaction, and puts the signature in. A transaction whose witness is open is not assembled. A spend that pays a fee takes its change: one output at the account's address with what its inputs hold beyond its outputs and the fee, none if nothing is left, and nothing of a coin beside the spend. The spend gives that coin back from the transaction, as it gives its successors. A fee its inputs do not hold is refused. | `a_wallet_lays_a_spend_in_signs_it_and_takes_the_change` (kaa-devkit-argent) |
| The signature covers the whole transaction, so a spend signs beside no input of a covenant it does not spend, and beside no coin at the account's address that it does not take. An ordinary coin beside it is signed for. | `a_spend_signs_beside_no_covenant_it_does_not_spend_and_no_coin_it_does_not_take` (kaa-devkit-argent) |
| No output but those the spend makes continues the lineage of one of its inputs, and none pays to a script the engine's `is_unspendable` names or to the address of account ID zero. | `the_library_pays_no_output_that_nobody_can_spend_and_makes_every_successor_itself` (kaa-examples-sigscheme-ots-contract) |
| The outputs stand in any order that keeps the order of a token transfer's outputs. | `token_outputs_stand_anywhere_in_the_order_of_their_transfer` (kaa-devkit-argent) |
| A transaction laid out by hand is built over the apps of its actors, with every input run and the storage mass committed. Over no app it is refused, and so are two different artifacts of one app. The transaction to sign holds the same inputs and outputs and no witness. | `a_transaction_laid_out_by_hand_is_built_over_the_apps_of_its_actors` (kaa-devkit-argent) |
| An output of the caller's that starts a covenant carries the ID for the place it stands. | `a_covenant_the_caller_starts_carries_the_id_for_the_place_it_stands` (kaa-devkit-argent) |

### Costs

| Property | Test |
| --- | --- |
| The account and each coin cost the same under every controller, as the README's table says. | `the_account_and_each_coin_at_the_address_cost_a_fixed_amount_under_every_controller` |

## Assumptions

- **The account's opening was verified** with `AccountExt::verify_genesis`.
  Nothing on chain ties a covenant ID to a genuine account. An account
  opened naming zero is frozen from its first transaction on.
- **The controller's opening was verified** with its own crate's check.
  The account cannot see what an ID leads to.
- **The controller keeps its side** of
  [controllers.md](controllers.md#what-a-controller-owes): among other
  things it comes back as exactly one output. For a controller written
  in Argent that is the compiler's doing, and each example checks in
  the Silverscript the compiler wrote for it.
- **The covenant rules of the
  [pinned engine](../../../docs/building.md#pinned-versions)** are what
  consensus enforces: one covenant ID per lineage, `OpAuthOutputCount`
  and `OpAuthOutputIdx` as the engine implements them, and a covenant ID
  derived from the opening outpoint and outputs. They are the engine's
  to guarantee and are tested there. No test of this crate runs them on
  their own.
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
