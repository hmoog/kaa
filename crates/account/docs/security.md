# Security properties

What the framework establishes, on what assumptions, and what is not
verified. Tests are named so that each claim can be checked.

All tests run Rusty Kaspa's script engine locally with covenant rules on
(`kaspa-txscript` 2.2.0). That is not acceptance by a node. Mempool
policy, relay and reorganizations are not exercised.

## The trust statement

> An account is exactly as sound as the controller it names.

The framework protects an account from everybody *except* its controller.
Beside the controller, every coin may leave and the account takes any
controller ID. This is shown on purpose, not hidden:
`with_an_open_controller_anybody_moves_a_coin_anywhere`
([tests/address.rs](../tests/address.rs)) spends an account's funds with no
signature at all, because its controller is of a type that checks
nothing.

## Properties established

Every controller in these tests checks nothing, so each refusal is the
account's or the coin's own.

| Property | Tests |
| --- | --- |
| A coin is spent only in a transaction that spends its account. Not alone, not beside the controller without the account, not beside another account. | `a_coin_at_the_address_is_spent_only_beside_its_account` |
| The account is spent only beside the output it names, at the input right after it. Not beside an ordinary coin, not beside another controller of the same type, not with its controller at another input, before it or further back. | `the_account_is_not_spent_without_the_controller_it_names` |
| The account stands at any input, with its controller right after it. | `the_account_stands_at_any_input_with_its_controller_right_after_it` |
| The account comes back as exactly one output holding the account script, with its value, bound to its input, at any output. | `the_account_comes_back_as_one_output_bound_to_it_with_its_value`, `the_lineage_stays_one_output_of_the_account_script` |
| A script that reads the account's successor through its binding finds it in every order of the outputs, and never a decoy with the account's script, bound or not. A second output bound to the account's input under its ID is refused wherever it stands. | `a_reader_finds_the_accounts_successor_by_its_binding_in_every_order`, `a_second_output_bound_to_the_account_or_its_controller_is_refused_wherever_it_stands` |
| The account holds the controller ID its witness names. Witness and output must agree. It never comes to name zero. | `the_account_holds_what_its_witness_names_and_never_zero` |
| An account that names itself is frozen, not open, at input 0 or behind a coin. Its coins stay where they are. | `an_account_that_names_itself_is_frozen` |
| The receive address depends on the account ID alone and survives a move to another controller. | `the_receive_address_depends_on_the_account_id_alone` |
| A deposit is an ordinary payment that touches neither the account nor the controller. | `a_deposit_is_an_ordinary_payment` |
| One account input releases any number of coins, at any input after the controller. | `one_account_input_releases_many_coins_anywhere_behind_the_controller` |
| An opening is accepted only as exactly one output of the account script, naming the expected controller, under the covenant ID consensus derives for it. | `genesis_creates_one_verified_account`, `genesis_verification_rejects_wrong_state_and_ambiguous_lineages` |
| The checked-in Silverscript is what the pinned compiler produces. Each app holds one actor with one entry. | [tests/generated.rs](../tests/generated.rs) |

The library checks the same layouts before anything is signed, so that
a mistake in code that builds a transaction is refused with a reason
before a key is used. These are checks of the library, not of a script:

| The library refuses | Tests |
| --- | --- |
| An account not followed by the controller it names, the account as the last input, and an account with no successor, two, or one bound to another input (`Account::check_paired`). It finds the successor at any output. The script refuses each of these transactions too. | `the_library_refuses_an_account_not_followed_by_the_controller_it_names` |
| Two accounts that name one controller, before it looks at the order (`Account::check_paired`). The scripts refuse each order run here. | `the_library_refuses_two_accounts_that_name_one_controller` |
| An account entered at an index the transaction does not stand at (`Account::enter`). | `the_library_refuses_to_enter_an_account_where_the_transaction_does_not_stand` |
| A policy that holds the input before it behind an input that does not come back with its script, behind an input outside every covenant, or behind an input that authorizes no output; a policy at another input than the library says; and a policy with no successor, two, or one bound to another input (`Policy::check_laid_in`). | `a_policy_that_holds_the_input_before_it_is_refused_behind_an_input_that_changes` |
| An account that would come back naming itself (`Account::next`), as it refuses zero. The script takes the account's own ID, and the account is frozen; that transaction is built past the library. | `an_account_that_names_itself_is_frozen` |
| An address script, a receive address, an address commitment or a list of coins for account ID zero (`Kit::address_script` and what goes through it). The address script for zero, built past the library, holds a coin paid there. | `the_receive_address_depends_on_the_account_id_alone` |

The owner's principle for this split: scripts carry no rule against a
developer's mistake except zero at an input they pick, and the
libraries refuse every mistake they can detect from what they are handed
([types.md](types.md#a-wrong-name-is-not-caught)).

The spend builder ([`Spend`](../src/spend.rs)) is shared by the three
signing libraries and generic over the sigscheme that signs. This
package has no sigscheme, so its refusals are tested through the signing
libraries, in the packages named. Every one runs before a signing hash
leaves the builder, so before any key signs.

| The spend builder refuses | Tests |
| --- | --- |
| A policy that comes back changed, in a spend that does not say it is a repair. | `a_payment_repairs_nothing_on_the_side` (kaa-policy-recovery), `a_repair_passes_with_the_controller_as_the_recovery_controller` (kaa-sigscheme-schnorr), `as_the_recovery_controller_of_a_recoverable_controller_a_repair_passes` (kaa-sigscheme-schnorr-masked) |
| An account among the inputs that the caller did not name: an account handed over as a policy. One signature covers several accounts only when the caller names each of them (`Spend::beside`). | `one_key_chain_named_by_two_controllers_spends_from_both_accounts_in_one_transaction`, `a_key_chain_named_for_recovery_by_a_second_controller_moves_the_second_account_in_a_payment_of_the_first` (kaa-policy-recovery) |
| A further account named twice, or that is the spend's own account, one that names no policy of the path, and one that names the policy another account names. | `a_further_account_is_signed_for_only_as_the_spend_names_it` (kaa-policy-recovery) |
| A policy that asks for a controller the spend does not hold (`Policy::asks_for`). | `another_key_chain_does_not_open_the_spend_path`, `the_journal_runs_the_whole_path_before_it_binds_a_key` (kaa-policy-recovery), `the_journal_runs_a_path_before_it_binds_a_key` (kaa-sigscheme-ots), `as_the_recovery_controller_of_a_recoverable_controller_a_repair_passes` (kaa-sigscheme-schnorr-masked) |
| A policy on no way from an account of the spend to the signing controller. | `a_payment_repairs_nothing_on_the_side`, `one_key_chain_named_by_two_controllers_spends_from_both_accounts_in_one_transaction` (kaa-policy-recovery) |
| Policies that ask for each other, so that the way goes round in a circle. | `a_way_that_goes_round_in_a_circle_is_refused` (kaa-policy-recovery) |
| A policy that comes back changed naming an account of the spend (`Policy::names`), and an account that comes back naming an account of the spend. | `a_repair_that_names_an_account_of_the_spend_is_refused`, `a_further_account_is_signed_for_only_as_the_spend_names_it` (kaa-policy-recovery) |
| An output of the caller's that continues the lineage of an input, and one that pays to a script no transaction can spend: one the script engine's `is_unspendable` names (OP_RETURN first, or a script that does not parse), or the receive script of account ID zero. | `the_library_pays_no_output_that_nobody_can_spend_and_makes_every_successor_itself` (kaa-sigscheme-ots) |
| An order of the outputs (`Spend::output_order`) that is no order of the spend's outputs: too short, too long, one output twice, an index past the last. | `the_library_checks_what_it_is_handed` (kaa-sigscheme-schnorr-masked) |
| An order of the outputs that changes the order of a token transfer's outputs, which the token's leader checks in order. | `token_outputs_stand_anywhere_in_the_order_of_their_transfer` (kaa-sigscheme-schnorr-masked) |
| Covenant bindings the engine refuses, such as an output of the caller's that starts a covenant under an ID made for another place than the one it stands at. | `a_covenant_the_caller_starts_carries_the_id_for_the_place_it_stands` (kaa-sigscheme-schnorr-masked) |

What a policy does not say of itself, the builder cannot read, and what a
name leads to outside the spend no library can. The policy's own script
refuses a transaction without the output it asks for, and `assemble`
runs every script before it hands out a transaction.

## Tokens

An account holds KCC-20 tokens with no script of its own for them
([tokens.md](tokens.md)). The token in these tests is the KCC-20
reference implementation's program, compiled from its source and accepted
only if the scripts are the published ones. The controllers check
nothing, so each refusal is the token's, the coin's or the account's.
All of it is in [tests/kcc20.rs](../tests/kcc20.rs).

| Property | Tests |
| --- | --- |
| The token program in use is the one the reference publishes, script for script. A source that compiles to anything else is refused, and so is a configuration that does not fit the program. | `the_token_is_the_published_reference_program` |
| Tokens reach an account in an ordinary KCC-20 transfer or a mint. Neither the account, nor its controller, nor a coin is in the transaction. The owner a sender writes is the account ID, or the payload of the receive address. | `tokens_reach_an_account_without_the_account_taking_part` |
| Tokens held at the address move in a transaction of the account, pointed at any one of its coins. Pointed at the account, the controller or themselves, they do not. | `tokens_at_the_address_move_beside_a_coin_there` |
| Tokens held by the account ID move beside the account output, with no coin. | `tokens_held_by_covenant_id_move_beside_the_account` |
| Several token outputs, in both forms, merge in one transfer. Two tokens move in one transaction, each admitted by its own leading input. | `several_token_outputs_merge_in_one_transaction`, `two_tokens_move_in_one_transaction` |
| A token does not move without its account beside the controller it names. Refused, with the input that refuses: the token alone (the token); beside another account, its controller and its coin (the token, in both forms); beside an input locked to the right address that somebody paid in, with another account or with none (that coin); beside the right account and another controller, or no controller (the account). | `a_token_does_not_move_without_its_account` |
| That refusal is one rule of the address and one of the account. A copy of the framework without either accepts the same transaction whole. | `a_tokens_safety_rests_on_one_rule_of_the_address_and_one_of_the_account` |
| The token's own rules hold inside a transaction of the account: amounts are conserved, owner and borrow schemes are defined ones, the extension commitment is kept, no more than three outputs. The token's script refuses each, and `Transfer::check_all` gives the reason first. | `the_token_keeps_its_own_rules` |
| A sender can top up an output that is open to borrowed receive, without the account. The output is then another one, and `check_closed_to_borrowing` refuses such inputs and such kept outputs for a type that asks. | `a_sender_tops_up_the_accounts_tokens_without_the_account` |

Two tests are there to say what is *not* established:

- `under_the_open_type_anybody_moves_the_tokens`: with a controller that
  checks nothing, a stranger sends the account's tokens to a key of their
  own and no input objects. Who may move tokens, and where to, is the
  type's to settle ([types.md](types.md#when-the-account-holds-tokens)).
- `what_a_token_takes_for_its_account_is_any_input_of_that_lineage`: to a
  token held by covenant ID, any input that carries the account's ID is
  the owner. The test hands it a pretended one, which the token accepts.
  No such output can exist beside the account: the account returns one
  successor and consensus admits no other output under its ID. Tokens
  held that way are exactly as safe as that.

## Each rule is necessary

[tests/necessity.rs](../tests/necessity.rs) compiles a copy of the
contracts with one `require` removed, builds one concrete transaction,
and checks that the real contracts refuse it and the weakened copy
accepts every input of it.

| Rule removed | What then gets through | Test |
| --- | --- | --- |
| `account_id.co_spent()` in the address script | A coin at the address leaves alone. | `a_coin_at_the_address_leaves_only_beside_its_account` |
| `OpInputCovenantId(this.activeInputIndex + 1) == controller` | The account follows anything. A coin leaves with no controller in the transaction. | `the_account_follows_only_the_controller_it_names` |
| `next_controller != zero` | In two steps: the account is made to name zero, then follows any ordinary coin right after it, at input 0 or further back. | `an_account_never_comes_to_name_zero` |
| `next.value == self.value` | The account's reserve is drained or changed. | `the_account_keeps_its_value` |

An earlier version also required the successor at the output with the
index of the account's input, so that a type could authenticate "the
output with the account's index" as the account's next state. It is
removed. Without it that output can be a decoy that holds the account's
script while the real successor stands elsewhere, so no type of this
workspace reads a place: each reads the successor through its binding,
`OpAuthOutputIdx(input, 0)`. With a decoy at the account's index, the
recovery policy holds the real successor
(`with_a_decoy_at_the_accounts_index_the_pin_holds_the_real_successor`
in kaa-policy-recovery).

One rule has no attack:

| Rule | Finding |
| --- | --- |
| `id != zero` in the account | Redundant under the pinned compiler. For an entry that emits a successor, the compiler writes "this input authorizes exactly one output", and the engine counts none for an input outside every covenant. The weakened copy refuses the same coin. The rule is kept as defence in depth: without it the property would rest on a line the compiler writes. `a_copy_of_the_account_outside_every_covenant_is_never_spent` |

## Assumptions

- **The account's opening was verified.** Nothing on chain checks that a
  covenant ID belongs to a genuine account. `Account::verify_genesis` does,
  off chain. An account opened naming zero is open to everybody from its
  first transaction, and only this check and `Account::genesis`
  refuse it.
- **The controller's opening was verified, by its type's own check.**
  The account cannot see what an ID leads to.
- **The type keeps its side** of [types.md](types.md): complete
  authentication, one successor of the same script, a singleton start.
- **The covenant rules of the pinned engine** are what consensus
  enforces: one covenant ID per lineage, `OpAuthOutputCount` and
  `OpAuthOutputIdx` as the engine implements them, and a covenant ID
  derived from the opening outpoint and outputs.
- **The pinned Argent compiler** translates the contracts as the
  checked-in Silverscript shows. The Silverscript is checked in so that
  it can be read.
- **For tokens: the token program is what its publisher says, and does
  what KCC-20 says.** It is somebody else's code. The reference program
  was run here, not reviewed. KCC-20 is a draft standard, and a later
  version of it or another program may behave differently. A wallet must
  get the program for a token from a source it trusts, and must learn a
  token output's state from the transaction that created it.

## Not verified

- Acceptance by a node, mempool policy, fee relay, and behavior under
  reorganization.
- Two transactions of one account in the same block. A covenant output
  is spent once, so two spends of the same account state conflict. What a
  wallet sees while one of them is unconfirmed is not examined.
- Any independent review. Nobody but the authors has read this code.
- The Argent compiler and the Silverscript toolchain themselves.
- Any token program but the KCC-20 reference implementation, and that
  one only by running it. The bound on token inputs inside its script was
  not exercised: a fourth input is refused earlier, by `Transfer::check_all` and
  by the Argent runtime.
- What a hostile token program could do. By reasoning, its script runs
  only in its own inputs and nothing the account holds asks it for
  anything. No test was written against a hostile program.
- Finding the token outputs that name an account. Callers supply them.

## What the framework does not protect against

- **A flawed or malicious type.** By construction.
- **A lost controller.** If the controller's keys or state are lost and
  its type has no recovery rule, the account is stuck. If the controller's
  lineage ends, the account names an ID no output carries, and is stuck.
  Stuck is not open: nobody else gains anything.
- **A wrong address.** A sender who is given an address derived from
  something that is not a genuine account ID pays into nothing useful.
  That is true of every address.
- **A wrong owner in a token.** A sender who writes the account ID under
  the address's scheme, or the reverse, creates tokens nobody can move.
- **A token output replaced before a transaction confirms**, if it was
  left open to borrowed receive.
- **Its own bugs.** This is research code.
