# Security properties

What the recoverable controller establishes, what its script leaves
open, and what is not established. Each claim names the test that shows
it, or says that it is reasoned and not tested.

Every transaction in the tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on (`kaspa-txscript` 2.2.0). That is not
acceptance by a node. Nothing was submitted to any network. No node's
mempool policy, no relay and no reorganization is exercised. Fees and
mass are computed only where the signing library of the last two test
files does it. See [Not established](#not-established).

The framework's own properties are established in
[kaa-account](../../../account/docs/security.md): an asset leaves only
beside its account, and the account is spent only beside the controller
it names. This document is about what a recoverable controller does with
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
endpoint that checks one.

In the first four files, wherever a slot names a live output, that
output is one of three things: the fixture of
[`tests/contracts/open.ag`](../tests/contracts/open.ag), which checks
nothing, the placeholder, or a recoverable controller. Anybody can build
every transaction in them. So what those files establish is what the
recoverable controller's script enforces by itself. They establish
nothing about who may spend an account. That is decided by whatever
stands in the slots.

The last two files put a real signature scheme in the slots: the
one-time-signature controller of
[kaa-controller-ots](../../ots/README.md), which
this crate takes as a dev-dependency. A **key chain** below is a chain
of one-time keys together with the controller that holds its guard. It
is an endpoint: it names nobody and is spent by one signature of its
next key over the whole transaction. What those two files establish is
what the two scripts enforce together, in the transactions they run.
The scheme itself is taken as it is.
[Its own `docs/security.md`](../../ots/docs/security.md)
says what is and is not established about it.

A test that expects a refusal names the inputs whose scripts must
refuse. Every other input must pass. A transaction that fails for
another reason, or at another input, fails the test
(`assert_refused_by` in [`tests/common/mod.rs`](../tests/common/mod.rs)).

## The claim

> A recoverable controller is spent only in a transaction that also
> spends one of the two outputs it names.
>
> Beside the output it names for spending, it comes back as it was, and
> output 0 holds the script that input 0 held.
>
> Beside the output it names for recovery, it comes back holding the two
> names its witness gives, neither of them zero.
>
> On either path it comes back as exactly one output of its own script,
> with the value it had, at the output with the index it was spent at.

Three things limit the claim.

It is a claim about one script. An account behind a recoverable
controller is exactly as sound as what stands in the two slots, and in
the slots of every level below. Being among the inputs shows that an
output is there, not that its owner agreed to the transaction. So
whatever stands in a slot must itself authenticate everything the
transaction does.

It rests on openings that no script checks. An account names a
controller by ID, and a recoverable controller names two more IDs.
Nothing on chain says what a named ID is the ID of. See
[Assumptions](#assumptions).

It was tested, not proven. The tests run concrete transactions. That no
other transaction gets through is not shown by any of them.

## Properties established

### One recoverable controller

All in `paths.rs`.

- An opening is accepted only as exactly one output that holds the
  controller's script with the two names stated. The same transaction is
  no opening of a controller with other names, and no opening of a
  placeholder. Shown by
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
  controller. The account's own script would allow it. The recoverable
  controller refuses. Shown by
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
- A repair installs no zero name, in either slot or in both. The library
  opens no controller with a zero name. Shown by
  `a_recovery_installs_no_zero_name`.
- A path that names zero opens beside nothing: not alone, not beside a
  fixture output, not beside an ordinary coin. The other path still
  works. Shown by `a_path_that_names_zero_opens_for_nothing`.
- On the recovery path the controller's value changes in neither
  direction. Shown by `a_recovery_keeps_the_controllers_value`.
- On either path the controller cannot be burned, split or turned into
  another script. Shown by
  `on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`.
- The placeholder's opening is checked like any other. Its script
  refuses the only witness it has, with its successor in place and
  without. Shown by
  `the_placeholder_is_one_output_and_refuses_to_be_spent`.
- With the placeholder in the recovery slot the recovery path is closed,
  and the spend path works. Shown by
  `a_controller_that_names_the_placeholder_for_recovery_cannot_take_its_recovery_path`.
- With the placeholder in the spend slot the spend path is closed, and
  the recovery path installs a spend controller that works. Shown by
  `a_controller_that_names_the_placeholder_for_spending_cannot_take_its_spend_path`.

Five more tests of `paths.rs` show what the script does not refuse. They
are in [What the script leaves open](#what-the-script-leaves-open) and
in [Races and history](#races-and-history).

### Chains of recoveries

All in `chain.rs`. Three levels are chained, and the last names the
placeholder. The spend controller of each level is the fixture.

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
- The last level names the placeholder, and nothing else in the chain
  opens its recovery path. Shown by
  `the_last_level_names_the_placeholder_and_nothing_repairs_it`.
- A controller stands at any input, and its successor at the output of
  the same index. A successor at another output is refused by its
  controller. Shown by
  `the_controller_stands_at_any_input_and_its_successor_at_the_output_of_the_same_index`.
- Beside a controller on its spend path, output 0 holds the script of
  input 0, whatever stands there. Shown by
  `beside_a_controller_on_its_spend_path_input_0_comes_back_with_the_script_it_had`.
- A repair through a lower level of this script does not move the
  account in the same transaction. It does in two. It pays out the
  account's asset in one. Shown by
  `a_repair_by_a_level_of_this_script_moves_the_account_in_two_transactions_and_not_in_one`.

### With a real signature scheme in the slots

All in `signed_paths.rs`, except the chain, which is in
`signed_chain.rs`. Every slot that is not a recoverable controller or
the placeholder holds a key chain. The recoverable controller hands
itself out as a step, and the signing library assembles the
transaction: see
[controller.md](controller.md#used-from-a-signing-library). A
transaction that must be refused is built by hand, input for input what
the signing library would build. Where a key chain is said to sign
one, its signature is over exactly that transaction, so the refusal is
not for want of a good signature.

The spend path, with one key chain named for spending and a second for
recovery:

- A payment has four inputs: the account, the recoverable controller on
  its spend path, the controller that signs at input 2, and an asset.
  Every input passes. The recoverable controller's witness is the bytes
  the library hands out for its state, the same for every payment, and
  holds no secret. It comes back with the script and the value it had,
  and the account still names it. The controller that signs runs more
  than 50 times the script units of the recoverable controller. Shown
  by
  `a_payment_runs_three_scripts_and_only_one_of_them_checks_a_signature`.
- A transaction of the account, the recoverable controller and an
  asset, with nobody who signs, is refused by the recoverable
  controller. The account and the asset pass. Shown by
  `without_the_controller_that_signs_the_account_is_not_spent`.
- A key chain that the recoverable controller does not name does not
  open the spend path. A stranger's key chain signs a payment of the
  account's asset to themselves. Their own controller passes, and the
  recoverable controller refuses. Shown by
  `another_key_chain_does_not_open_the_spend_path`.
- The key chain that spends signs a transaction in which the account
  comes back naming another controller. The account's script allows
  that, and the signature covers it. The recoverable controller
  refuses, and every other input passes. Shown by
  `the_key_chain_that_spends_cannot_move_the_account`.
- The key chain that spends signs a payment in which the recoverable
  controller comes back with another spend name, another recovery name
  or both, as an ordinary script, or as an output at the account's
  receive address. It signs one that takes 1 KAS out of the
  controller's value, and one that puts 1 KAS in. The recoverable
  controller refuses each, and every other input passes. Shown by
  `the_key_chain_that_spends_cannot_change_the_two_names_or_take_the_controllers_value`.
- The key chain that spends signs five payments in which a successor
  stands elsewhere: the account's and the recoverable controller's
  change places, the two controllers' change places, the recoverable
  controller's stands behind the payee, the payee's output is a second
  output of the recoverable controller's lineage, and the recoverable
  controller's successor leaves its lineage. The recoverable controller
  refuses each. In the first the account refuses too, and in the second
  the controller that signs. Shown by
  `the_key_chain_that_spends_cannot_put_the_controllers_successor_elsewhere`.
- The key chain that spends signs a complete transaction in which the
  recoverable controller takes its recovery path and comes back with
  another spend name. The recoverable controller refuses: that path
  asks for the output named for recovery. Shown by
  `the_key_chain_that_spends_does_not_open_the_recovery_path`.
- Two accounts, each behind a recoverable controller of its own, name
  one key chain for spending. A signature for a payment of the first is
  presented beside the second account and its controller. The
  controller that signs refuses, and every other input passes: the
  signed message names the account, and the outpoints of the account
  and of its recoverable controller. The owner can sign the second
  payment, and it passes. Shown by
  `a_signature_for_one_account_is_not_good_for_another_behind_the_same_key_chain`.

The recovery path:

- The key chain named for recovery signs a repair in which the
  recoverable controller comes back naming a fresh key chain for
  spending. Every input passes. The account keeps its ID, and the fresh
  key chain pays from it. The key chain that was replaced signs a
  payment once more: its own controller passes, and the recoverable
  controller refuses. Shown by
  `a_second_key_chain_named_for_recovery_repairs_a_stopped_account`.
- The key chain named for recovery leaves both names as they are and
  pays the account's asset to an ordinary address. It also moves the
  account to a controller of its choosing. Both pass. On the spend path
  the recoverable controller refuses it. Shown by
  `the_key_chain_named_for_recovery_is_a_master_key`.
- A signed payment and a signed repair each pass, and both spend the
  same output of the account and the same output of the recoverable
  controller. Shown by
  `a_payment_signed_before_a_repair_is_void_after_it`. What follows
  from that is in [Races and history](#races-and-history).

An account that names a key chain directly:

- The key chain signs the account over to a recoverable controller that
  names the same key chain for spending and a second one for recovery.
  No step is in that transaction, and it has three inputs. The account
  keeps its ID. Afterwards the signing library refuses a payment by the
  key chain alone. Behind the recoverable controller the key chain pays
  with four inputs, the recoverable controller refuses a transaction
  that moves the account back out, and the second key chain repairs the
  account. Shown by
  `an_account_that_names_a_key_chain_directly_moves_behind_a_recoverable_controller`.

A chain of three levels with a key chain in every spend slot, all in
`signed_chain.rs`. The last level names the placeholder.

- The second level repairs the first. Five inputs: the account, the
  first level's controller on its recovery path, the second level's on
  its spend path, the controller of the second level's key chain at
  input 3, and an asset. One signature covers all of it. The fresh key
  chain then pays, and the first level still names the second for
  recovery. Shown by
  `a_recovery_controller_that_is_itself_a_controller_repairs_the_level_above`.
- The second level's key chain signs a repair without the second
  level's controller among the inputs. The first level's controller
  refuses. The second level's controller beside the third level's key
  chain refuses, while the first level's controller passes. Shown by
  `a_level_is_opened_only_by_the_controller_below_it_and_that_one_only_by_its_own_key_chain`.
- The third level repairs the second and the first in one transaction
  of six inputs, under one signature of its key chain at input 4. Both
  fresh key chains work afterwards: the first pays, and the second
  repairs the first level once more. Shown by
  `the_last_level_repairs_every_level_above_it_in_one_transaction`.
- The third level repairs the second in a transaction that holds
  neither the account nor the first level's controller. The third
  level's controller stands at input 0 and comes back as it was, the
  second level's takes its recovery path at input 1, the third level's
  key chain signs at input 2, and an ordinary coin pays the fee. Both
  recoverable controllers pass before anything is signed. The signed
  message names the covenant ID of what stands at input 0, here the
  third level's controller. This transaction is built by hand. Shown by
  `a_lower_level_is_repaired_without_the_account`.

The fifth test of that file, `what_a_repair_costs`, prints sizes. See
[controller.md](controller.md#what-it-costs).

### What the libraries check

All in `signed_paths.rs`. These are checks of two libraries, not rules
of a script. A transaction built without them meets the scripts alone.
A **plan** below is what the signing library is asked to sign: its
`Spend`, which holds the account, the path of steps, the controller
that signs, the assets and the outputs.

- **This library makes a step only of a controller that is what it
  says.** `Recoverable::spend_step` and `Recoverable::recovery_step`
  refuse a controller with another covenant ID than its output carries,
  and one with other names than its script holds. `recovery_step` also
  refuses a repair that installs the controller's own ID, in either
  slot, a zero name, or one name in both slots. Shown by
  `a_step_is_made_only_of_a_controller_that_is_what_it_says`. The
  refusal of the controller's own ID is in `recovery_step` and not in
  the script: see
  [The controller's own covenant ID in a slot](#the-controllers-own-covenant-id-in-a-slot).
  It does not refuse the ID of the account the controller serves: see
  [The account's covenant ID in the spend slot](#the-accounts-covenant-id-in-the-spend-slot).
- **The signing journal runs the whole path before it binds a key.**
  The signing library cannot read what a step names, because it does
  not know a step's type. It refuses, with a reason, an account that
  does not name the first step of the path, or the controller that
  signs when there is no path. What only a script can see, the journal
  refuses when it runs the assembled transaction: a payment that would
  move the account, a repair that is not this key chain's to sign,
  asked for as a repair, and a payment behind a recoverable controller
  that names another key chain for spending. The signing library's own
  check passes for the last. In each case the key stays free. The
  honest payment binds the key. Shown by
  `the_journal_runs_the_whole_path_before_it_binds_a_key`. That test
  asserts the refusal and the free key. Which script refuses such a
  transaction is shown by the tests of the spend path above.
- **A payment repairs nothing on the side.** A step's script passes
  wherever the output it names is among the inputs, whether or not the
  account leads to that step. Running the transaction does not show the
  difference. In the test one key chain is named for spending by the
  controller of a first account, and for recovery by the controller of
  a second account. A plan pays from the first account. Its path holds
  the first controller on its spend path and, as a further step, the
  second controller on its recovery path, coming back naming a
  stranger's key chain for spending. Every script of that transaction
  passes. The signing library cannot read what a step names. It can
  read that a step comes back under another script than it has
  (`Step::changed` of kaa-account), and it refuses such a step unless
  the plan is marked as a repair. The journal refuses the plan above
  with that reason, and its key stays free. So a journal that is asked
  for a payment changes no controller but its own. Shown by
  `a_payment_repairs_nothing_on_the_side`.
- **The journal assembles a repair like a payment.** A repair with the
  account in it is the same assembly with the recoverable controller on
  its recovery path, marked as a repair. The journal of the key chain
  named for recovery runs the repair, with its mass limits and the
  default relay fee floor, and binds its key only then. The repaired
  controller names the fresh key chain. Asked for the same repair
  without the mark, the journal refuses and binds no key. Shown by
  `the_journal_assembles_a_repair_like_a_payment`.
- **The two libraries meet over the same scripts.** Each takes a kit of
  its own over the same apps. The account's and the asset's script are
  the same bytes through either kit. The recoverable controller's
  script is the same bytes without the signing scheme in the kit, and
  beside a signing script compiled with other loop bounds. Shown by
  `the_two_libraries_meet_over_the_same_scripts`.

What these checks do not cover:

- **Which steps a repair changes.** The mark is all the signing library
  asks for. Marked as a repair, a plan is signed with any step that
  changes, whichever controller that is. The second half of
  `a_payment_repairs_nothing_on_the_side` shows it: the same plan, said
  to be a repair, is signed, every input passes, and the second account
  then stands behind the stranger's key chain. Whoever lets a key sign
  a repair has to read the plan step by step: which steps change, and
  what each new name is the ID of. See
  [Whoever can open the recovery path holds the account](#whoever-can-open-the-recovery-path-holds-the-account).
- **A recovery path that changes no name.** The mark is about what a
  controller holds afterwards, not about the path it takes. A
  recoverable controller on its recovery path with both names left as
  they are is no changed step. In
  `the_key_chain_named_for_recovery_is_a_master_key` the key chain
  named for recovery pays out the account's asset and moves the account
  that way. No step changes in those two plans, so the test helper does
  not mark them as repairs, and the signing library signs them. The
  account's move is in the plan, as the controller the account names
  next.
- A repair without the account is not assembled by the signing library,
  which starts a transaction at an account. No journal runs such a
  repair before it binds a key.
- Neither library looks at what a new name leads to: a name that no
  output carries, a ring of names, or the ID of the account itself.
- The journal's own limits stand. Never restore an old copy of a
  journal and never run two. A transaction that never confirms uses up
  its key. See
  [kaa-controller-ots's `docs/wallet.md`](../../ots/docs/wallet.md).

### Each rule is necessary

All in `necessity.rs`. Each case compiles a copy of the contract without
one `require` and lays out one transaction twice. The shipped script
must refuse it at the controller's input and at no other. The copy must
accept every input of it. A copy's generated Silverscript must be the
shipped one without the one line the rule compiles to. Each item below
names the rule that is removed and what then gets through.

- **`spend.co_spent()` in `spend`.** A payment with nothing beside the
  controller. The asset leaves to whoever built the transaction. Shown
  by `without_the_spend_rule_the_spend_path_asks_for_nobody`.
- **`recovery.co_spent()` in `recover`.** A repair with nothing beside
  the controller. A stranger installs two names and then pays. Shown by
  `without_the_recovery_rule_anybody_replaces_both_names`.
- **`tx.outputs[0].scriptPubKey == tx.inputs[0].scriptPubKey` in
  `spend`.** A payment in which the account comes back naming another
  controller. The recovery controller has no say any more. Shown by
  `without_the_pin_the_spend_path_moves_the_account`.
- **`next_spend != zero` in `recover`.** A repair that installs zero in
  the spend slot. No input opens the spend path afterwards. Shown by
  `without_the_zero_rules_a_recovery_installs_zero_and_that_path_opens_for_nothing`.
- **`next_recovery != zero` in `recover`.** A repair that installs zero
  in the recovery slot. No input opens the recovery path afterwards.
  Shown by
  `without_the_zero_rules_a_recovery_installs_zero_and_that_path_opens_for_nothing`.
- **`next.value == self.value` in `spend`.** A payment that takes 1 KAS
  out of the controller. Shown by
  `without_the_value_rules_the_controllers_value_leaves_on_either_path`.
- **`next.value == self.value` in `recover`.** A repair that does the
  same. Shown by
  `without_the_value_rules_the_controllers_value_leaves_on_either_path`.
- **`OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex`
  in `spend`.** A payment whose successor stands at another output.
  Nothing else was found. Shown by
  `the_index_rules_fix_one_layout_and_guard_nothing_else`.
- **`OpAuthOutputIdx(this.activeInputIndex, 0) == this.activeInputIndex`
  in `recover`.** A repair whose successor stands at another output.
  Nothing else was found. Shown by
  `the_index_rules_fix_one_layout_and_guard_nothing_else`.

`every_require_of_the_source_is_in_the_table` counts the `require`s of
the source against these nine cases. A rule added to the source fails
there until it has a case.

The rules the compiler writes for `emits next` are not in the source and
cannot be removed this way. They are shown by
`on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`
and `a_recovery_installs_the_names_its_witness_gives` in `paths.rs`.

### The scripts are what the documents say

All in `generated.rs`. These tests run no transaction.

- The checked-in Silverscript of both scripts is byte for byte what the
  pinned compiler writes, and nothing else lives beside it. Shown by
  `checked_in_silverscript_is_current`.
- Each app holds one actor. The recoverable controller has one entry for
  each path, the spend entry takes no argument, and the placeholder has
  one entry. Neither source imports anything. Shown by
  `each_app_holds_one_actor_with_the_expected_entries`.
- The scripts are 257 and 109 bytes. Shown by
  `the_script_sizes_are_the_recorded_ones`.

## What the script leaves open

### Whoever can open the recovery path holds the account

The recovery path checks that the recovery controller is among the
inputs, that the two new names are nonzero, and its own successor: one
output, at its own index, with its value. It does not look at the rest
of the transaction. So a repair may also do the following.

- **Pay out what the account holds.** Beside the recovery controller,
  with both names left as they were, the account's asset leaves to
  whoever built the transaction
  (`the_recovery_path_also_spends_what_the_account_holds` in
  `paths.rs`).
- **Move the account.** Beside the recovery controller the account comes
  back naming any controller. It is then spent beside that controller
  with no recoverable controller in the transaction, and the controller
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
asset to an ordinary address, and it moves the account to a controller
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

### The spend path returns input 0 as it was, and no more

The spend path requires that output 0 holds the script of input 0.
Beside its account, input 0 is the account, and an account's script
holds the ID of its controller. The controller itself comes back with
its script and its value. So the key that spends cannot move the
account, cannot replace either name and cannot take the controller's
value (`the_spend_path_does_not_move_the_account`,
`the_spend_path_changes_neither_name` and
`the_spend_path_keeps_the_controllers_value` in `paths.rs`).

The fixture in the spend slot agrees to every transaction. So these
refusals do not depend on what a spend controller would sign. The
account's own script allows the move, the fixture allows it, and the
recoverable controller refuses. Without the rule the account leaves
(`without_the_pin_the_spend_path_moves_the_account` in `necessity.rs`).
A key chain in the spend slot fares no better. Its key signs the move,
the new names or the smaller value exactly, and the recoverable
controller refuses
(`the_key_chain_that_spends_cannot_move_the_account` and
`the_key_chain_that_spends_cannot_change_the_two_names_or_take_the_controllers_value`
in `signed_paths.rs`).

This protection exists only behind a recoverable controller. An account
that names a key chain directly has no recoverable controller in its
transactions, and nothing pins output 0. Its key chain decides
everything the account does, including which controller the account
names next:
`an_account_that_names_a_key_chain_directly_moves_behind_a_recoverable_controller`
in `signed_paths.rs` uses exactly that to sign such an account over to
a recoverable controller. Until then the account has no recovery path,
and a stopped key chain is the end of it. That last point follows from
the account's own rule. It is the subject of
[kaa-controller-ots](../../ots/docs/security.md),
and no test here shows it.

The rule does not limit what leaves the account. The key that spends
pays out every asset: that is what the spend path is for. A repair
replaces a spend controller. It does not bring back what that spend
controller already paid out.

The rule holds for whatever stands at input 0
(`beside_a_controller_on_its_spend_path_input_0_comes_back_with_the_script_it_had`
in `chain.rs`). In a chain that has a consequence. A lower level agrees
through its spend path, so a repair through a lower level of this script
moves the account in a second transaction, not in the same one. In the
first transaction the lower level installs, as the upper level's
recovery controller, an output of another script. In the second that
output opens the upper level's recovery path, no controller of this
script is on its spend path, and the account moves
(`a_repair_by_a_level_of_this_script_moves_the_account_in_two_transactions_and_not_in_one`
in `chain.rs`). The rule costs a lower level one more transaction. It
does not stop it.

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

The script does not refuse it. The library refuses it in one place.
`Recoverable::recovery_step`, which hands the controller out as a step
on its recovery path, makes no step that installs the controller's own
ID in either slot
(`a_step_is_made_only_of_a_controller_that_is_what_it_says` in
`signed_paths.rs`). That refusal is in `recovery_step` and not in the
script. A repair that is assembled from such a step cannot make this
mistake. A repair that is built any other way can:
`recoverable_unlock_recovery` builds the witness for any two names, and
the test above builds its repairs from it. The library's check of a
state compares the two names with zero and with each other and with
nothing else (`RecoverableState::check` in
[`src/lib.rs`](../src/lib.rs)), and the controller that holds its own
ID passes the library's check of a live output in that test.

An account that names itself is frozen, not open: the account stands at
input 0 and asks for its controller at input 1, and no transaction has
one output twice
([kaa-account](../../../account/docs/security.md)). A recoverable
controller asks for its two outputs at any input, so the same mistake
opens it.

**A possible extension, not implemented.** Two more rules in `recover`
would refuse both cases:

```
require(next_spend != OpInputCovenantId(this.activeInputIndex));
require(next_recovery != OpInputCovenantId(this.activeInputIndex));
```

They are not in [`contracts/recoverable.ag`](../contracts/recoverable.ag),
and no test in this package compiles or runs them.

They would not refuse the account's ID, which is the next section, and
they would not refuse the same mistake one step removed. Two recoverable
controllers that name each other for recovery each find the other among
the inputs. A transaction that spends both on their recovery paths needs
nothing else. The same holds for any ring of names among recoverable
controllers. This follows from the rules of the script, and no test in
this package runs it. A ring cannot be seen from inside one script.
Whoever writes the names of a repair has to know what each name leads
to.

### The account's covenant ID in the spend slot

The same mistake with another name. A path asks for an input of the
covenant it names, and the account is an input of every payment. So a
controller that holds its account's ID as the spend name has its spend
path open beside the account alone.

`a_recovery_that_installs_the_accounts_id_opens_the_account_to_anybody`
in `paths.rs` runs it. A repair installs the account's ID as the spend
name and passes. The account still names the controller. Then a
payment of three inputs passes: the account, the controller and the
asset, and nobody who decides. Anybody pays from then on.

Neither the script nor the library refuses it. The test asks
`Recoverable::recovery_step` for the step of that repair and gets it,
right after the same function has refused the controller's own ID.
`recovery_step` cannot refuse the account's ID, because it does not
know which account the controller serves. The script does not know it
either.

As with the controller's own ID, only whoever opens the recovery path
can install such a name. It is a mistake of whoever writes the names of
a repair, or the choice of whoever holds the recovery path. It is not a
way in for a stranger.

The test installs the account's ID as the spend name. By the same rule
the account's ID as the recovery name would open the recovery path
beside the account, to anybody. That is reasoned, and no test runs it.

This is one more case of a rule that holds throughout: neither the
script nor a library looks at what a name leads to. Whoever signs a
repair has to know what each new name is the ID of.

### The zero rules stop zero, and no other name that no output carries

The two zero rules refuse one value: the one a name holds when nobody
set it. No input counts as an input of covenant zero, so a path that
names zero opens beside nothing, an ordinary coin included
(`a_path_that_names_zero_opens_for_nothing` in `paths.rs`).

The shipped script accepts a repair that installs any other 32 bytes. A
name that no output carries closes its path as zero would. The last part
of
`without_the_zero_rules_a_recovery_installs_zero_and_that_path_opens_for_nothing`
in `necessity.rs` installs such a name in both slots of the shipped
script. The repair passes, and afterwards neither path opens.

Such a name closes a path for good wherever nothing can replace it, and
only the recovery path replaces names:

- In the spend slot it closes the spend path until a repair installs
  another name
  (`a_controller_that_names_the_placeholder_for_spending_cannot_take_its_spend_path`
  in `paths.rs` repairs a spend path that the placeholder closed).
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

The script does not ask that the two names differ. A repair can install
one output in both slots. That output then opens both paths: what speaks
for payments also replaces the names and moves the account
(`the_script_takes_one_output_for_both_slots_and_the_library_opens_no_such_controller`
in `paths.rs`).

The library refuses this at an opening and in a step. It does not
refuse it in a witness. `recoverable_genesis` and
`verify_recoverable_genesis` call `RecoverableState::check`, which
refuses two equal names. `Recoverable::recovery_step` calls it for the
names a repair installs. `recoverable_unlock_recovery` builds the
witness of a repair without that check. The test covers `check` and
`recoverable_genesis`.
`a_step_is_made_only_of_a_controller_that_is_what_it_says` shows that
`recovery_step` refuses one name twice.

### The index rule

`the_index_rules_fix_one_layout_and_guard_nothing_else` in
`necessity.rs` removes the index rule from each entry in turn. Without
it the successor stands at another output, and the library no longer
finds it at the controller's index. No transaction was found in which
anybody gains by that.

What was tried against the copies:

| Path of the copy | Attempt | Result |
| --- | --- | --- |
| Spend | The misplaced successor holds another name. | refused by the controller |
| Spend | The misplaced successor holds less value. | refused by the controller |
| Spend | The account comes back naming another controller. | refused by the controller |
| Spend | An output the controller does not name stands in for the spend controller. | refused by the controller |
| Recovery | The misplaced successor holds other names than the witness gives. | refused by the controller |
| Recovery | The witness gives a zero name. | refused by the controller |
| Recovery | The misplaced successor holds less value. | refused by the controller |
| Recovery | An output the controller does not name stands in for the recovery controller. | refused by the controller |

That is a list of attempts, not a proof. The rule is kept so that a
transaction of this controller has one layout.

### In a chain, every level is a key to the levels above it

The recovery path of a level opens when the controller of the level
below is among the inputs, on either of that controller's paths. So:

- The spend controller of the second level repairs the first
  (`the_second_level_repairs_the_first` in `chain.rs`) and pays out what
  the account holds
  (`a_repair_by_a_level_of_this_script_moves_the_account_in_two_transactions_and_not_in_one`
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
the key chain named for recovery is. The repairs of that file return
the account's asset to the account's address. Paying it out through a
lower level, and moving the account through one in two transactions,
are shown with the fixture only.

No test pays out the account's asset through the third level. By the
same rules it would pass. That is reasoned, not tested.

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
the account and the same output of the recoverable controller. The test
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
[kaa-controller-ots's `docs/wallet.md`](../../ots/docs/wallet.md)
and [`docs/security.md`](../../ots/docs/security.md).

## A spend controller that was replaced

A repair that replaces the spend controller does not spend it.
`beside_its_recovery_controller_the_controller_comes_back_holding_two_new_names`
in `paths.rs` checks that the replaced spend controller is not among the
inputs of the repair. Its output stays where it is, with its value,
under its own script. It no longer opens the spend path: a payment
beside it is refused by the recoverable controller (the same test, and
`the_second_level_repairs_the_first` in `chain.rs`).

With a key chain the same holds. The controller of the key chain that
was replaced is not among the inputs of the repair. Afterwards its own
script still accepts its key, and the recoverable controller no longer
names it
(`a_second_key_chain_named_for_recovery_repairs_a_stopped_account` in
`signed_paths.rs`).

Nothing in this package reclaims that output or its value. What can
still be done with it is the matter of its own script.

It is not gone either. A later repair can name it again, because the
recovery path installs whatever names its witness gives. The same test
ends with a repair that installs the first spend controller once more.

The outputs of this package's own two scripts keep what they hold.
Neither script has an entry that lets its value leave. A recoverable
controller keeps its value on both paths and cannot be burned
(`the_spend_path_keeps_the_controllers_value`,
`a_recovery_keeps_the_controllers_value` and
`on_either_path_the_controller_comes_back_as_one_output_of_its_own_script`
in `paths.rs`). A placeholder never moves
(`the_placeholder_is_one_output_and_refuses_to_be_spent` in `paths.rs`).
So what such an output holds, 2 KAS each in the tests, stays in it for
good, whether an account still leads to it or not.

## Assumptions

- **The framework holds** as documented in
  [kaa-account](../../../account/docs/security.md).
- **Every opening was verified, down to the last.** The account's, the
  recoverable controller's, and the opening of each output it names:
  `verify_recoverable_genesis` for a recoverable controller,
  `verify_closed_genesis` for a placeholder, and the check of its own
  type for anything else. For a key chain of the tests that is
  `verify_ots_controller_genesis` of kaa-controller-ots. For a chain
  that is every level. Each check also needs the funding transaction to
  have been accepted on the intended network, which the caller
  establishes. An opening shows the first state of a lineage. The two
  names move on with every repair.
- **Whatever stands in a slot authenticates everything the transaction
  does**, the successors of the account and of the recoverable
  controller included. Nothing in this package checks that. For the
  one-time-signature controller in the last two test files it is the
  claim of
  [kaa-controller-ots](../../ots/docs/security.md),
  with the assumptions made there.
- **The keys of whatever signs are handled as their scheme requires.**
  A one-time key signs one message. The signing journal of
  kaa-controller-ots enforces that within limits of its own: never
  restore an old copy of a journal, and never run two. See
  [its `docs/wallet.md`](../../ots/docs/wallet.md).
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
  computed for it. That is every transaction of the four files with the
  fixture, and every transaction the other two build by hand, the
  refused ones among them. The signing library commits the compute
  budget it measured for each input, and the storage mass, of a
  transaction it assembles. Its journal runs a transaction under those
  budgets and checks the mass limits and the default relay fee floor
  before it binds a key, in the three journal tests of
  `signed_paths.rs` and in the example. That is the library's own
  arithmetic with mainnet parameters. It is not a node's verdict.
- **Any signature scheme.** None lives here, and none was reviewed
  here. The last two test files take the one-time-signature controller
  of kaa-controller-ots as it is.
  [Its `docs/security.md`](../../ots/docs/security.md)
  says what is not verified about it.
- **The composition beyond the transactions the tests run.**
  `signed_paths.rs` and `signed_chain.rs` run concrete transactions
  with one signature scheme. Another scheme in a slot is not tested.
- **Any recovery scheme but a second key chain.** A repair has no
  delay, no veto and no limit, and none is designed here.
- **That no other transaction gets through.** The tests are concrete
  transactions.
- **That the index rule guards nothing but the layout.** See above.
- **That only one of a payment and a repair confirms.** See above.
- **A repair without the account, run before a key is bound.** The
  signing library starts a transaction at an account. The one such
  repair with a real key chain is built by hand and signed with a key
  held in memory.
- **A lower level that pays out or moves the account, with a real key
  chain.** Shown with the fixture only.
- **That an account which names a key chain directly cannot be
  repaired.** Reasoned from the account's rule. No test here.
- **A ring of names** among recoverable controllers. Reasoned, not run.
- **The account's ID as the recovery name.** Reasoned, not run. The
  test installs it as the spend name.
- **Any check of which steps a repair changes.** The signing library
  has none beyond the mark that a plan is a repair.
- **Chains of more than three levels.** The script holds no bound on
  their number.
- **A recoverable controller in a spend slot.** The tests put one into
  a recovery slot only.
- **Tokens.** The library can assemble a kit that knows token programs.
  No test here moves a token. kaa-controller-ots moves one from
  behind a step in its
  [`tests/path.rs`](../../ots/tests/path.rs). That
  step is a fixture, not a recoverable controller.
- **Several accounts that name one recoverable controller.** The script
  does not know which account it serves. No test here opens two accounts
  behind one controller. In
  `a_signature_for_one_account_is_not_good_for_another_behind_the_same_key_chain`
  each of the two accounts has a recoverable controller of its own.
- **Behavior under reorganization**, and two transactions of one
  controller in the same block.
- **Any independent review.** Nobody but the authors has read this code.
- **The Argent compiler and the Silverscript toolchain** themselves.

## No claim of post-quantum security

No claim of post-quantum security is made here, and none follows from
anything here.

The two scripts of this package verify no signature, as the
checked-in Silverscript shows. That is not a security property of an
account. An account behind a recoverable controller is spent by whatever
stands in its slots, and by every level below. A statement about any
signature scheme would be a statement about those controllers, about the
framework's two scripts and about every other way the account's holdings
can move. None of that was reviewed here.

The last two test files and the example put one-time signatures in the
slots. That changes nothing in this section. No claim of post-quantum
security is made for that scheme, for its composition with a
recoverable controller, or for an account behind either.

## What a recoverable controller does not protect against

- **A flawed or open controller in a slot.** An output anybody can spend
  in either slot gives the account to anybody. The fixture of the tests
  is such an output.
- **Whoever can open the recovery path.** It holds the account outright.
- **Whoever can open the spend path**, for everything the account holds
  at that time.
- **A mistake in the names of a repair.** A name that no output carries,
  the controller's own ID, the account's ID, a ring of names, or one
  output in both slots. The script accepts each. The library's
  `recovery_step` refuses the controller's own ID and one output in
  both slots, and nothing else on this list.
- **A repair that is signed without being read.** A plan marked as a
  repair is signed with every step that changes in it, the controller
  of another account included, if that controller names the same key
  chain for recovery.
- **A key chain that stops at the last level.** Nothing repairs the last
  level.
- **A one-time key spent on a transaction that never confirms.** A
  payment and a repair that race each other are such a case.
- **An account that names an endpoint directly.** No recoverable
  controller is in its transactions. It has no recovery path until its
  endpoint signs it over to a recoverable controller.
- **A relying party that does not verify every opening.**
- **Its own bugs.** This is research code.
