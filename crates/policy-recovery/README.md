# kaa-policy-recovery

A controller for [kaa-account](../account/README.md) that holds no
key and names two controllers.

> **Status: experimental research code.** It is not production
> infrastructure and it is not audited. Do not use it with real funds
> and do not deploy it to mainnet. Every result here is an execution in
> Rusty Kaspa's script engine, run locally with covenant rules on. That
> is not acceptance by a node. Nothing has been submitted to a node or
> to any network. No security claim is made beyond what the tests show,
> and no claim of post-quantum security is made.

In kaa-account an **account** is a small output that names one other
output, its **controller**, by covenant ID and is spent only beside it.
The **recovery policy** of this package does the same thing
one level down. It names two outputs, a **spend controller** and a
**recovery controller**, and is spent only beside one of them. It checks
no signature. Who may spend the account is decided by the two outputs it
names.

In the words of
[kaa-account's guide for type authors](../account/docs/types.md#controllers-sigschemes-and-policies),
the recovery policy is a **policy**: a controller that names other
controllers and checks no signature. It holds no key, names two
controllers and is spent only beside one of them. A **sigscheme** is a
controller that checks a signature and names no other controller.
Whatever a recovery policy names has to end in a sigscheme that
authenticates the whole transaction, or in a policy that names nothing
and refuses everything: the **closed policy** of
[kaa-policy-closed](../policy-closed/README.md), a package of its own.
A sigscheme is a script of another package as well, and the library
here knows neither. Its tests and its example take one of each as a
dev-dependency:
[With a real signature scheme in the slots](#with-a-real-signature-scheme-in-the-slots).

![A coin is spent only beside its account, the account only beside its recovery policy, and that controller only beside the spend controller or the recovery controller it names. On the spend path the account and the controller come back as they were. On the recovery path the controller comes back holding two new names.](docs/images/paths.svg)

"Spend controller" and "recovery controller" are the two **slots** of a
recovery policy: whatever output it names for its spend path and
for its recovery path. They are not scripts of this package. This
package holds one script.

| Script | Size | Holds | Rule |
| --- | ---: | --- | --- |
| [`policy.ag`](contracts/policy.ag) | 237 bytes | two covenant IDs: its spend controller and its recovery controller | The recovery policy. Spent only beside one of the two outputs it names. Comes back as one output of its own script, with its value, bound to the input it is spent at, at any output. |

The closed policy, which refuses every transaction and so closes a
slot that names it, is the script of
[kaa-policy-closed](../policy-closed/README.md), 30 bytes. Those bytes
never reach the chain: no transaction that spends a closed policy
passes, so its script is never revealed.

A test is named below with its file under [`tests/`](tests/README.md).
`paths.rs`, `chain.rs`, `necessity.rs` and `generated.rs` put a fixture
that checks nothing in the slots. `signed_paths.rs` and
`signed_chain.rs` put a real signature scheme there. Two test names
stand in both `chain.rs` and `signed_chain.rs`, so the file is always
given.

## The two paths

The witness picks the path, so anybody can pick either. That gives
nothing away, because the script authorizes nothing. A path opens only
beside the output named for it, and that output decides.

| | Spend path | Recovery path |
| --- | --- | --- |
| Opens beside | the spend controller | the recovery controller |
| The entry takes | no argument | the two names the controller holds afterwards |
| The controller comes back | as it was: both names and its value | holding the two names of the witness, with its value |
| The input right before the controller | comes back with the script it had: the first output it authorizes, wherever that stands, holds it. An input that authorizes no output, such as an ordinary coin, is refused there. An account that names this controller stands there, so it still names this controller. At input 0 nothing stands there, and nothing is asked. | is not looked at |
| The rest of the transaction | is not looked at | is not looked at |

What the tests show for the spend path, all in `paths.rs`:

- It opens beside the output named for spending and beside no other
  (`beside_its_spend_controller_the_controller_passes_and_both_come_back_as_they_were`,
  `only_the_output_it_names_for_spending_opens_the_spend_path`).
- It does not move the account, changes neither name and keeps the
  controller's value (`the_spend_path_does_not_move_the_account`,
  `the_spend_path_changes_neither_name`,
  `the_spend_path_keeps_the_controllers_value`).

What the tests show for the recovery path, all in `paths.rs`:

- It opens beside the output named for recovery and beside no other, and
  needs neither the account nor the spend controller in the transaction
  (`beside_its_recovery_controller_the_controller_comes_back_holding_two_new_names`,
  `only_the_output_it_names_for_recovery_opens_the_recovery_path`).
- It installs exactly the two names of its witness and keeps the
  controller's value (`a_recovery_installs_the_names_its_witness_gives`,
  `a_recovery_keeps_the_controllers_value`). The script does not judge
  the names. Zero, or a name that no output carries, closes the path
  that names it
  (`a_recovery_that_installs_zero_closes_that_path_like_any_dead_name`).
  The library makes no policy that installs zero, so that test builds the
  repair past it.
- It does not look at the rest of the transaction. A transaction that
  takes it may also move the account to another controller and pay out
  what the account holds
  (`a_recovery_may_also_move_the_account_to_another_controller`,
  `the_recovery_path_also_spends_what_the_account_holds`).

So the two paths are not two limited roles. Whoever can open the
recovery path holds the account. [docs/security.md](docs/security.md)
says what follows from that.

The two named outputs are separate outputs so that a transaction carries
only the script it uses. A payment in the tests has four inputs: the
account, the controller, the spend controller and a coin
(`what_the_controller_costs` in `chain.rs` prints them). A repair that
replaces the spend controller has three, and neither the account nor the
spend controller is one of them
(`beside_its_recovery_controller_the_controller_comes_back_holding_two_new_names`
in `paths.rs`).

[docs/controller.md](docs/controller.md) goes through the script rule by
rule.

## What may stand in a slot

A slot holds a covenant ID, not a script. An output with the same script
and the same value in another lineage does not open a path
(`only_the_output_it_names_for_spending_opens_the_spend_path` in
`paths.rs`). So a slot takes any output. Three kinds are meant.

![A recovery policy has a spend slot and a recovery slot. Either slot takes a sigscheme, which verifies a signature, the closed policy, a policy that names nothing, or another recovery policy.](docs/images/slots.svg)

| In the slot | The path that names it |
| --- | --- |
| A sigscheme, which verifies a signature | opens when that controller's script accepts the transaction |
| The closed policy, a policy that names nothing | is closed |
| Another recovery policy | opens when that controller is spent, on either of its own paths |

- **A sigscheme, which verifies a signature.** None is in this package,
  and the library knows none.
  [`kaa-sigscheme-ots`](../sigscheme-ots/README.md) is one.
  It does not build on this package. The tests of the two together
  are here, in `signed_paths.rs` and `signed_chain.rs`.
- **The closed policy** of
  [kaa-policy-closed](../policy-closed/README.md). In the recovery slot
  it closes the recovery path, and in the spend slot the spend path
  (`a_controller_that_names_the_placeholder_for_recovery_cannot_take_its_recovery_path`
  and
  `a_controller_that_names_the_placeholder_for_spending_cannot_take_its_spend_path`
  in `paths.rs`). With a closed policy in both slots the recovery
  policy is never spent again, and neither is the account that names
  it. That follows from the two tests and from the account's rule, and
  no test runs both slots closed.
- **Another recovery policy.** The tests put one into a recovery
  slot (`the_second_level_repairs_the_first` and
  `the_last_level_repairs_every_level_above_it_in_one_transaction` in
  `chain.rs`, and with a key chain at every level in
  `signed_chain.rs`). A recovery policy in a spend slot is not
  tested.

**What a controller in a slot owes.** It must authenticate everything
the transaction does: every input and every output, the successors of
the account and of the recovery policy included. Co-spending
shows that an output is there. It does not show that its owner agreed to
this transaction. The recovery policy checks the first and never
the second. This is the first rule of
[kaa-account's guide for type authors](../account/docs/types.md),
one level down.

Four of the test files show this from the other side. Both slots hold a
fixture that checks nothing
([`tests/contracts/open.ag`](tests/contracts/open.ag)), and with it
anybody pays out what the account holds
(`beside_its_spend_controller_the_controller_passes_and_both_come_back_as_they_were`
in `paths.rs`).

A controller in a slot is opened and verified like any other. Nothing on
chain checks what a named ID is the ID of, so whoever relies on an
account verifies each opening down to the last
(`a_controller_is_opened_as_one_output_that_holds_the_two_names` in
`paths.rs`, and `the_closed_policy_is_one_output_and_refuses_to_be_spent`
in kaa-policy-closed).

## Chains of recoveries

A recovery controller that is itself a recovery policy has a
spend controller and a recovery controller of its own. Each recovery
policy in such a chain is a **level**, and a transaction that takes
a recovery path is a **repair**. The tests chain three levels, and the
last names a closed policy for recovery.

![An account names the controller of the first level. Each level names a spend controller and, for recovery, the controller of the level below. The last level names a closed policy. Beside it, the inputs of the two repairs: the second level repairs the first, and the third level repairs the second and the first.](docs/images/chain.svg)

A level's recovery path asks for the controller of the level below among
the inputs. That controller is spent only beside one of the two outputs
it names. So a repair holds two or three controllers of the same script,
and the script fixes no input index. Nor does it fix an output index:
its successor is the one output bound to its input, wherever it stands
(`the_controller_stands_at_any_input_and_its_successor_at_any_output`
in `chain.rs`).

The repairs the tests run, as they lay them out. C1, C2 and C3 are the
controllers of the three levels. S2 and S3 are the spend controllers of
the second and the third level.

| Input | Repair 1: the second level repairs the first | Repair 2: the third level repairs the second and the first | Repair 3: the third level repairs the second, without the account |
| --- | --- | --- | --- |
| 0 | the account | the account | C3 on its spend path |
| 1 | C1 on its recovery path | C1 on its recovery path | C2 on its recovery path |
| 2 | S2 | C2 on its recovery path | S3 |
| 3 | C2 on its spend path | S3 | a coin that pays the fee |
| 4 | a coin at the account's address, which pays the fee | C3 on its spend path | |
| 5 | | a coin at the account's address, which pays the fee | |
| Size | 5 inputs, 1647 bytes | 6 inputs, 2098 bytes | 4 inputs, 1319 bytes |

The account stands right before the controller it names. A controller
on its spend path stands at input 0 or right after a covenant input
whose first authorized output holds the script it had: here its spend
controller. Every order of the inputs of the first two repairs is run
in `pairing.rs`, each with its outputs in several orders, and the
orders that pass are exactly those.

The tests, all in `chain.rs`:

- Repair 1 is `the_second_level_repairs_the_first`.
- Repair 2 is
  `the_last_level_repairs_every_level_above_it_in_one_transaction`.
- Repair 3 is `a_lower_level_is_repaired_without_the_account`.

What comes back for an input is the output bound to it; these tests
put it at the output of the same index, and any other order passes too.
The account and a controller on its spend path come back as they were. A
controller on its recovery path comes back naming a fresh spend
controller.

What else `chain.rs` shows:

- A level is opened only by the controller below it, and that one only
  beside an output it names
  (`a_level_is_opened_only_by_the_controller_below_it_and_that_one_only_beside_the_output_it_names`).
- Nothing repairs the last level, which names a closed policy
  (`the_last_level_names_the_placeholder_and_nothing_repairs_it`).
- Beside a controller on its spend path, the input right before it
  comes back with the script it had, whatever stands there: the first
  output it authorizes holds that script. An ordinary coin there
  authorizes no output, and the controller refuses
  (`beside_a_controller_on_its_spend_path_the_input_right_before_it_comes_back_with_the_script_it_had`).
  The account stands right before the level it names, not right before
  a lower level. So a repair through a lower level of this script moves
  the account in the same transaction
  (`a_repair_by_a_level_of_this_script_moves_the_account_in_the_same_transaction`).

Every spend controller in a chain is a key to the account, and a lower
one does everything a higher one does. See
[docs/security.md](docs/security.md).

## With a real signature scheme in the slots

The library of this package knows no sigscheme. Its tests and its
example take [`kaa-sigscheme-ots`](../sigscheme-ots/README.md) as a
dev-dependency: a one-time-signature sigscheme. It holds the guard of
a chain of one-time keys and is spent by one signature of the next key
over the whole transaction. It is a sigscheme. It names nobody and
knows nothing of this package. Below, a **key chain** is such a
chain of keys together with the controller that holds its guard.

Neither library depends on the other. A recovery policy hands
itself out as a `Policy`, on its spend path or on its recovery path
(`Recoverable::spend_policy` and `Recoverable::recovery_policy`, see
[`src/`](src/README.md)). The spend builder of kaa-account, which the
signing library uses, lays the policies out beside the account and the
controller that signs, and that controller signs all of it. A payment,
a repair and a move of the account are the same assembly with other
policies, and a repair has to be marked as one. Each library takes a kit
of its own over the same apps, and a script is the same bytes through
either
(`the_two_libraries_meet_over_the_same_scripts` in `signed_paths.rs`).

The one-time-signature sigscheme's script fixes no input index and, like
the recovery policy, no output index. So it stands wherever the
policies leave it:
right after the account when the account names it directly, at input 2
behind one level, and at inputs 3 and 4 in the two repairs of a chain
below. Two of them can stand in one transaction. That last point is shown in
[its own package](../sigscheme-ots/docs/security.md), not
here.

Everything in this section is execution in the script engine, as
everywhere in this package. The signature scheme is taken as it is.
What is and is not established about it is in
[kaa-sigscheme-ots's `docs/security.md`](../sigscheme-ots/docs/security.md).
No claim of post-quantum security is made for the composition.

### The spend path

All in `signed_paths.rs`. A recovery policy names one key chain
for spending and a second one for recovery.

- A payment has four inputs: the account, the recovery policy on
  its spend path, the controller that signs and a coin. Three scripts
  run beside the coin, and one of them checks a signature. The
  recovery policy's witness holds no secret and is the same
  bytes for every payment. The controller that signs runs more than 50
  times the script units of the recovery policy
  (`a_payment_runs_three_scripts_and_only_one_of_them_checks_a_signature`).
- With nobody who signs, the recovery policy refuses. The
  account and the coin have no objection
  (`without_the_controller_that_signs_the_account_is_not_spent`).
- Another key chain does not open the path, however good its signature
  is for its own controller
  (`another_key_chain_does_not_open_the_spend_path`).
- The key chain that spends cannot move the account
  (`the_key_chain_that_spends_cannot_move_the_account`), cannot change
  either name, take the controller's value or add to it
  (`the_key_chain_that_spends_cannot_change_the_two_names_or_take_the_controllers_value`),
  cannot give the controller a second successor or none
  (`a_payment_passes_in_every_order_of_its_outputs_and_the_controller_stays_one_output`)
  and does not open the recovery path
  (`the_key_chain_that_spends_does_not_open_the_recovery_path`). Its
  key signs each of those transactions exactly as it stands. The
  recovery policy refuses each.
- A payment passes in each of the 120 orders of its five outputs, signed
  by the key chain in that order, and the library finds every successor
  where it stands
  (`a_payment_passes_in_every_order_of_its_outputs_and_the_controller_stays_one_output`).
- Two accounts, each behind a recovery policy of its own, name
  one key chain for spending. A signature for a payment of the first
  does not spend the second: the signed message names the account, and
  the controller that signs refuses
  (`a_signature_for_one_account_is_not_good_for_another_behind_the_same_key_chain`).

### The recovery path

All in `signed_paths.rs`.

- The key chain named for recovery signs a repair: the recovery
  policy takes its recovery path and comes back naming a fresh key
  chain for spending. The account keeps its ID, and the fresh key chain
  pays from it. The key chain that was replaced opens nothing any more.
  Its own script still accepts its key, and the recovery policy
  no longer names it
  (`a_second_key_chain_named_for_recovery_repairs_a_stopped_account`).
- That key chain is a master key. With both names left as they are it
  pays the coin at the account's address to an ordinary address, and it moves the
  account to a controller of its choosing. It does not open the spend
  path (`the_key_chain_named_for_recovery_is_a_master_key`). It is a
  master key for every controller that names it for recovery, not only
  for the one of the account in the transaction: see
  [What the two libraries check](#what-the-two-libraries-check).
- A payment and a repair spend the same output of the account and the
  same output of the recovery policy, and each passes the script
  engine (`a_payment_signed_before_a_repair_is_void_after_it`). So at
  most one of the two confirms, and a payment signed before a repair is
  void after it. That last step is the rule of the UTXO set. No script
  run shows it.

### An account that names a key chain directly

An account can also name a one-time-signature sigscheme itself. Then
two scripts run beside a coin, and the key chain decides everything
the account does, including which controller the account names next.
Such an account has no recovery path: a stopped key chain is the end of
it. That follows from the account's own rule and is the subject of
[kaa-sigscheme-ots](../sigscheme-ots/README.md). No test here
shows it. A recovery path exists only behind a recovery policy.

Such an account gets one later, without a new address. A recovery
policy is opened that names the same key chain for spending and a
second one for recovery, and the key chain signs the account over to
it. The account keeps its ID, and its address is derived from the ID
alone. From then on the signing library refuses a payment by the key
chain alone. The key chain pays through the recovery policy as
before and cannot move the account back out, and the second key chain
repairs it
(`an_account_that_names_a_key_chain_directly_moves_behind_a_recoverable_controller`
in `signed_paths.rs`, and steps 2 to 5 of the walkthrough below).

### What the two libraries check

In `signed_paths.rs`, unless another file is given. These are checks
of two libraries, not rules of a script. The scripts carry no rule
against a developer's mistake; the libraries refuse every mistake they
can detect from what they are handed.

- This library makes a policy only of a controller that is the live
  output it claims to be. It refuses names that cannot be two
  controllers of it: a zero name, one output in both slots, and the
  controller's own ID, at an opening (`Recoverable::genesis`), at the
  check of an opening (`Recoverable::verify_genesis`) and in a repair
  (`recovery_policy`)
  (`a_policy_is_made_only_of_a_controller_that_is_what_it_says`, and in
  `paths.rs` `a_path_that_names_zero_opens_for_nothing`,
  `one_output_in_both_slots_opens_both_paths`,
  `a_recovery_that_installs_zero_closes_that_path_like_any_dead_name`
  and
  `a_recovery_that_installs_the_controllers_own_id_opens_that_path_to_anybody`).
  Those tests then build the transaction past the library to show what
  the script does with it.
- It does not know which account the controller serves. A repair that
  installs the account's own ID as the spend name gets its policy, and
  afterwards anybody pays from the account with no further controller
  in the transaction
  (`a_recovery_that_installs_the_accounts_id_opens_the_account_to_anybody`
  in `paths.rs`). The spend builder knows the accounts of a spend, and
  refuses to sign a policy that comes back naming one of them
  (`a_repair_that_names_an_account_of_the_spend_is_refused`).
- A policy of this library says which controller its path asks for, and
  which names its successor holds (`Policy::asks_for`, `Policy::names`).
  The spend builder follows each policy to the controller it asks for.
  It refuses an account that does not name the first policy of the path,
  a spend that moves the account while its controller takes the spend
  path, which holds the input before it
  (`the_key_chain_that_spends_cannot_move_the_account`), a policy that
  asks for a key chain the spend does not hold
  (`another_key_chain_does_not_open_the_spend_path`), and two policies
  that ask for each other
  (`a_way_that_goes_round_in_a_circle_is_refused`). A policy that does
  not say what it asks for passes that check. Its own script refuses,
  and the signing journal runs every input of the assembled
  transaction before it binds a key. So a path that does not lead to
  the journal's controller costs no key
  (`the_journal_runs_the_whole_path_before_it_binds_a_key`).
- The signing library signs for a policy that comes back changed only
  when the spend says that it is a repair, and only for a policy on the
  way from an account the caller named. A policy's script passes
  wherever the output it names is among the inputs, whether or not the
  account leads to it. So a transaction that pays from one account can
  carry, as a further policy, the controller of another account on its
  recovery path, if that controller names the same key chain for
  recovery. Every script of that transaction passes. The signing
  library refuses it as a payment (the field `repair` of its `Spend`),
  refuses it as a repair while the other account is not named, and
  signs it once the caller names that account as well
  (`Spend::beside`). So a journal that is asked for a payment changes
  no controller but its own, and the refusals bind no key
  (`a_payment_repairs_nothing_on_the_side`).
- One signature covers several accounts only when the caller names
  each. Two accounts whose controllers name one key chain for
  spending, and a second account whose controller names the paying key
  chain for recovery, are refused unless both accounts are named, and
  then pass
  (`one_key_chain_named_by_two_controllers_spends_from_both_accounts_in_one_transaction`
  and
  `a_key_chain_named_for_recovery_by_a_second_controller_moves_the_second_account_in_a_payment_of_the_first`
  in `pairing.rs`). A further account stands in the spend once, names
  a policy of the path that no other account names, and brings only its
  own coins, and no account of the spend comes back naming another
  (`a_further_account_is_signed_for_only_as_the_spend_names_it` in
  `pairing.rs`).
- A repair that has the account in it is the same assembly as a
  payment, marked as a repair. The journal of the key chain named for
  recovery runs the repair, checks its mass and the default relay fee
  floor, and binds a key only then. Asked for the same repair as a
  payment, it refuses and binds no key
  (`the_journal_assembles_a_repair_like_a_payment`).

With the mark, and with every account named, the signing library signs
for any policy that changes on the way from a named account. The last
part of `a_payment_repairs_nothing_on_the_side` shows it: the same
transaction, asked for as a repair with the other account named, is
signed, every input passes, and the other account then stands behind a
stranger's key chain. So whoever lets a key sign a repair has to read
it step by step: which policies change, which accounts are named, and
what each new name is the ID of. A key chain named for recovery is a
master key for every controller that names it.

The mark says that a controller changes, not which path it takes. A
key chain named for recovery that leaves both names as they are needs
no mark to pay out the coin at the account's address or to move the account
(`the_key_chain_named_for_recovery_is_a_master_key`: no policy changes
there, the test helper sets no mark, and the signing library signs).

The journal's own limits are not lifted by any of this. Never restore
an old copy of a journal and never run two: either can sign twice with
one key. A transaction that never confirms uses up its key. A repair
that is signed and then loses against a payment is such a transaction,
and so is a payment that loses against a repair. That follows from the
rule of the UTXO set and is not run here. See
[kaa-sigscheme-ots's `docs/wallet.md`](../sigscheme-ots/docs/wallet.md).

### A key chain at every level

![Three levels, each a recovery policy that names the controller of a key chain to spend and the level below to recover. The last level names a closed policy. Beside them, the inputs of two repairs: level 2 repairs level 1, and level 3 repairs levels 1 and 2. One signature covers each whole transaction, and only the controller of the key chain checks a signature.](docs/images/repair.svg)

All in `signed_chain.rs`. Three levels are chained. Level 1 is the one
the account names. Each level names a key chain of its own for spending
and the level below for recovery, and level 3 names a closed policy.

- **Level 2 repairs level 1.** Five inputs: level 2 on its spend path,
  the account, level 1 on its recovery path, the controller of key chain
  2 and a coin. Level 2 stands at input 0: it holds the input right
  before it, and level 1 comes back changed. Key chain 2 signs the whole
  transaction. Level 1
  comes back naming a fresh key chain, which then pays
  (`a_recovery_controller_that_is_itself_a_controller_repairs_the_level_above`).
- **A level is opened only by the level below it, and that one only by
  its own key chain.** Key chain 2 without level 2 among the inputs
  does not open level 1: the signature is good, and level 1 refuses.
  Level 2 beside key chain 3 lets level 1 pass and refuses itself
  (`a_level_is_opened_only_by_the_controller_below_it_and_that_one_only_by_its_own_key_chain`).
- **Level 3 repairs levels 1 and 2 in one transaction**, under one
  signature of key chain 3. Six inputs. Both fresh key chains work
  afterwards: the first pays, and the second repairs level 1 once more
  (`the_last_level_repairs_every_level_above_it_in_one_transaction`).
  Level 3 stands at input 0 and the account at input 1.
- **Level 2 is repaired without the account in the transaction.** Level
  3 stands at input 0 on its spend path, level 2 at input 1 on its
  recovery path, the controller of key chain 3 at input 2, and an
  ordinary coin pays the fee. The signed message names the covenant ID
  of the input the witness points at, input 0 here, level 3
  (`a_lower_level_is_repaired_without_the_account`). This transaction
  is built by hand and signed with a key held in memory, because the
  signing library starts a transaction at an account. So no journal
  runs such a repair before it binds a key.

Every key chain of a lower level is a key to the account, like a key
chain named for recovery itself. In one transaction it repairs every
level above its own, pays out the coin at the account's address and moves the
account. It does not reach its own level or a lower one
(`what_the_key_chain_of_each_level_does_in_one_transaction`). See
[docs/security.md](docs/security.md).

### What a level and a repair cost

`what_a_repair_costs` in `signed_chain.rs` prints the sizes below with
`--nocapture`, and the walkthrough prints them with the fee and the
relay fee floor. The table is the walkthrough's output. Transaction
bytes are the estimated serialized size. The fee is 0.05 KAS each time.

| Transaction | Inputs | Outputs | Bytes | Relay fee floor (sompi) | Script units of each input, in order |
| --- | ---: | ---: | ---: | ---: | --- |
| A payment of one coin by an account that names the key chain directly | 3 | 4 | 9,544 | 1,908,800 | `[1545, 376436, 192]` |
| The same payment behind one level | 4 | 5 | 9,929 | 1,985,800 | `[1545, 718, 376696, 192]` |
| Level 2 repairs level 1 | 5 | 5 | 10,328 | 2,065,600 | `[632, 1557, 2006, 376428, 192]` |
| Level 3 repairs levels 1 and 2 | 6 | 6 | 10,779 | 2,155,800 | `[632, 1557, 2006, 2006, 376555, 192]` |

One level adds 385 bytes to a payment: one input and one output, and a
script that checks no signature. That is the number
`what_the_controller_costs` in `chain.rs` measures with the fixture.
A level runs 718 script units on its spend path at input 1, 632 at
input 0, where it reads no input before it, and 2006 on its recovery
path. In the repairs the account stands at input 1 and runs 1557 units,
against 1545 at input 0. Nearly everything else is the controller that
signs. Its script is 6,533 bytes, and its script units differ from one
signature to the next: the test prints 376412 for the payment behind
one level, and the walkthrough 376696.

The test asserts the four byte counts. The relay fee floors are those
of the walkthrough, where the account and every controller hold 20 KAS.
In the tests they hold 2 KAS, and the test prints no floor.

### The walkthrough

`cargo run --example chain` goes through eight steps with a signing
journal for every key chain and prints what each one shows
([`examples/`](examples/README.md)). Every key in it is a public demo
value, and nothing is submitted anywhere.

1. **Compile the framework, the recovery policy and a sigscheme
   that signs.** The account is 147 bytes and the address 59
   (kaa-account), the recovery policy 237 (this package), the closed
   policy 30 (kaa-policy-closed), the one-time-signature sigscheme
   6,533 (kaa-sigscheme-ots). None of the three libraries depends on
   another.
2. **An account that names a key chain directly.** A payment of 10 KAS
   has 3 inputs and 4 outputs and is 9,544 bytes: the account, the
   controller that signs, and the coin. Nothing stands between the
   account and its key chain. If that journal is lost, so is the
   account.
3. **Open three levels of recovery.** Level 1 names key chain 1 to
   spend and level 2 to recover. Level 2 names key chain 2 and level 3.
   Level 3 names key chain 3 and a closed policy that refuses everything.
   Level 1 names the key chain the account already has. Nothing of the
   account has moved yet.
4. **Key chain 1 signs the account over to level 1.** 3 inputs, 3
   outputs, 9,492 bytes. The account names level 1 now. Its ID stayed,
   and so did its address.
5. **Pay through level 1.** 4 inputs, 5 outputs, 9,929 bytes: the same
   payment with one more input and output, level 1 on its spend path,
   which checks no signature. That level adds 385 bytes to the payment.
   Key chain 1 cannot take the account back out: its signing library
   refuses that transaction, because level 1 holds the account. No key
   was used for it.
6. **Key chain 1 is lost. Level 2 gives level 1 a fresh key chain.**
   The spend has to say that it is a repair. Asked for it as a payment,
   the journal refuses. 5 inputs, 5 outputs, 10,328 bytes: level 2 on
   its spend path, the account, level 1 on its recovery path, key chain
   2, the coin. Level 2 holds the input right before it. Level 1 comes
   back changed, so level 2 stands at input 0. Key chain 2 signed all
   of it. Its journal ran the
   repair in the script engine before it bound a key. If the lost
   journal turns up and is asked to pay, it runs the payment and
   refuses. The fresh key chain pays 10 KAS from the same account and
   the same address: 4 inputs, 5 outputs, 9,929 bytes.
7. **Key chains 1 and 2 are both lost. Level 3 repairs both levels in
   one transaction.** 6 inputs, 6 outputs, 10,779 bytes: level 3 on its
   spend path, the account, levels 1 and 2 on their recovery paths, key
   chain 3, the coin. Level 2 among the inputs is all that level
   1's recovery path asks for, so one signature repairs both.
8. **Nothing repairs the last level.** Level 3 takes its recovery path
   beside the closed policy it names. Its own script passes. The closed
   policy is refused by the script engine. One refused input makes the
   transaction invalid. If key chain 3 is lost, level 3 stays as it
   is.

Every transaction the example signs passes in the script engine under
the budget committed for each input. Step 8 is built by hand and runs
with no limit. All of it is local execution. See
[docs/security.md](docs/security.md) for what is and is not
established.

## What the tests establish, and what they do not

81 tests in eight files. Every transaction in them runs in Rusty Kaspa's
script engine with covenant rules on. [`tests/README.md`](tests/README.md)
describes the files and how a refusal is checked.

| File | Tests | What it establishes |
| --- | ---: | --- |
| [`paths.rs`](tests/paths.rs) | 22 | The two paths of one recovery policy, slots closed by the closed policy, and what the script does not refuse. |
| [`chain.rs`](tests/chain.rs) | 9 | Three levels, the repairs above, where a controller stands, and what the controller costs. |
| [`necessity.rs`](tests/necessity.rs) | 8 | Each of the seven `require`s of the script removed in a compiled copy, with the transaction the shipped script refuses and the copy accepts. |
| [`generated.rs`](tests/generated.rs) | 3 | The checked-in Silverscript is current, the app holds one actor with the expected entries, and the script has the recorded size. |
| [`signed_paths.rs`](tests/signed_paths.rs) | 19 | The two paths with a key chain in each slot: what the two scripts enforce together, an account that moves behind a recovery policy, and what the two libraries check. |
| [`signed_chain.rs`](tests/signed_chain.rs) | 6 | Three levels with a key chain at every level, the repairs, and what a repair costs. |
| [`pairing.rs`](tests/pairing.rs) | 7 | The inputs of a payment and of two repairs in every order, two accounts behind one key chain, and what the signing library asks of a further account. |
| [`relative.rs`](tests/relative.rs) | 7 | The design this one replaced, in compiled copies, and why the shipped scripts refuse what it let through. |

The first four establish what the recovery policy's script
enforces by itself. Wherever a slot names a live output in them, that
output is the fixture, a closed policy or a recovery policy. So
anybody can build every transaction. The next two establish what that
script and one signature scheme enforce together, for the transactions
they run. `pairing.rs` and `relative.rs` use the fixture or a key chain
test by test.

What they do not establish:

- **Acceptance by a node.** No node, no mempool and no relay is
  exercised. In the first four files every input runs with no limit on
  script units and no mass is computed. In the last two the signing
  library commits a compute budget for each input of a transaction it
  assembles, and its journal checks the mass limits and the default
  relay fee floor before it binds a key. That is the library's own
  arithmetic, not a node's.
- **Anything about the signature scheme itself, or about any other.**
  None lives here. The last two files take the one-time-signature
  sigscheme as it is. No recovery scheme but a second key chain is
  tested.
- **That no other transaction gets through.** The tests are concrete
  transactions, not a proof.
- **That only one of a payment and a repair confirms.** Each passes the
  script engine and both spend the controller's one output
  (`a_payment_and_a_recovery_spend_the_same_controller_output` in
  `paths.rs`, `a_payment_signed_before_a_repair_is_void_after_it` in
  `signed_paths.rs`). That an output is spent once is the rule of the
  UTXO set.
- **That the place of a successor guards nothing.** No script fixes it,
  and no transaction was found in which anybody gains by putting the
  controller's successor at another output
  (`the_successor_stands_at_any_output_and_every_rule_follows_it` in
  `necessity.rs`). That is a list of attempts.
- **A repair without the account, signed through a journal.** The one
  such repair with a real key chain is built by hand
  (`a_lower_level_is_repaired_without_the_account` in
  `signed_chain.rs`).
- **Chains of more than three levels, a recovery policy in a
  spend slot, tokens, and several accounts that name one recovery
  policy.** No test here covers them. kaa-sigscheme-ots moves a
  token from behind a policy in its
  [`tests/path.rs`](../sigscheme-ots/tests/path.rs). That policy
  is a fixture, not a recovery policy.

The tests also record what the script accepts and a reader might not
expect. The script does not judge a name. A repair may
install the controller's own covenant ID in a slot, which opens that
path to anybody
(`a_recovery_that_installs_the_controllers_own_id_opens_that_path_to_anybody`
in `paths.rs`). It may install the account's own covenant ID as the
spend name, which opens the account to anybody
(`a_recovery_that_installs_the_accounts_id_opens_the_account_to_anybody`
in `paths.rs`). It may install one output in both slots
(`one_output_in_both_slots_opens_both_paths` in `paths.rs`). It may
install zero or a name that no output carries, which closes that path
(`a_recovery_that_installs_zero_closes_that_path_like_any_dead_name` in
`paths.rs`). The library refuses to make the policy of a repair that
installs zero, the controller's own ID or one output in both slots, and
those tests build it past the library
(`a_policy_is_made_only_of_a_controller_that_is_what_it_says` in
`signed_paths.rs`). The spend builder refuses to sign a policy that
installs the ID of an account of the spend
(`a_repair_that_names_an_account_of_the_spend_is_refused` in
`signed_paths.rs`). No script looks at what a name leads to, and no
library can see it outside the spend.
[docs/security.md](docs/security.md) has the full list.

## What was measured

`what_the_controller_costs` in `chain.rs` prints these and fails if one
of them changes. Transaction bytes are the estimated serialized size.
Every spend controller and every recovery controller in them is the
fixture, whose witness is 76 bytes. So the totals say nothing about an
account behind a controller that verifies a signature. No mass is given:
a transaction built by hand commits no compute budget. The same
transactions with a key chain in the slots are in
[What a level and a repair cost](#what-a-level-and-a-repair-cost).

| What | Bytes |
| --- | ---: |
| Script of the recovery policy | 237 |
| Witness of the recovery policy on its spend path | 244 |
| Witness of the recovery policy on its recovery path | 310 |
| A payment of one coin through the controller, 4 inputs | 1195 |
| The same payment by an account that names the fixture directly, 3 inputs | 810 |
| A repair beside the fixture, without the account, 3 inputs | 934 |
| The second level repairs the first, beside the account, 5 inputs | 1647 |
| The third level repairs the second and the first, beside the account, 6 inputs | 2098 |
| The third level repairs the second, without the account, 4 inputs | 1319 |

The controller adds 385 bytes to a payment, and one more level adds 451
bytes to a repair.

## Try it

This package is one of six in the kaa workspace. The
[root README](../../README.md) says how to get the upstream submodules
and lists the pinned versions. The contract is written in
[Argent](https://github.com/argent-lang/argent), and the tests compile
it through this crate when they run.

The library depends on Argent and on kaa-account. kaa-policy-closed and
kaa-sigscheme-ots are dev-dependencies: only the tests and the example
use them, and the library knows no other policy and no sigscheme that
signs.

From this folder:

```sh
cargo test                                           # everything, 81 tests
cargo test --test necessity                          # one file
cargo test --test chain -- --nocapture               # prints the sizes it measures, with the fixture
cargo test --test signed_chain -- --nocapture        # prints the sizes with a key chain at every level
cargo test --test generated -- --nocapture           # prints the script size
KAA_UPDATE_GENERATED=1 cargo test --test generated   # rewrites contracts/generated/
cargo run --example chain                            # the walkthrough above
```

The first build takes several minutes: it compiles Rusty Kaspa's script
engine. `paths.rs`, `chain.rs` and `generated.rs` run in seconds. The
files that sign take longer, and `pairing.rs` the longest: it runs
every order of the inputs of four transactions. Every key and coin in the tests and in the
example is a public test value, and nothing is submitted anywhere.

The [root README](../../docs/building.md#pinned-versions) has the pinned
versions for the whole workspace. The generated Silverscript of the
script is checked in under [`contracts/generated/`](contracts/README.md),
and a test fails if it is not what the pinned compiler produces.

## Package layout

| Folder | What is in it |
| --- | --- |
| [`contracts/`](contracts/README.md) | The script, `policy.ag`, and its generated Silverscript. |
| [`src/`](src/README.md) | The Rust crate: the script's output, its witnesses, its opening, the check of an opening, and the controller as a policy for the library of whatever signs. |
| [`tests/`](tests/README.md) | The two paths, chains of recoveries, each rule removed, and the generated files, with a fixture in the slots. The two paths and a chain again with a real signature scheme in the slots. `tests/contracts/open.ag` is a test fixture: a controller that checks nothing. |
| [`examples/`](examples/README.md) | `chain.rs`, the walkthrough: an account that names a key chain directly moves behind three levels and is repaired by them. |
| [`docs/`](docs/README.md) | The script rule by rule, the security properties, and the figures. |

## Related packages

| Package | What it is |
| --- | --- |
| [`kaa-account`](../account/README.md) | The framework: the account and the address. Its [guide for type authors](../account/docs/types.md) says what a controller owes and what sigschemes and policies are. It holds `Policy`, the one type the two controller libraries share. |
| [`kaa-policy-closed`](../policy-closed/README.md) | The closed policy: a policy that names nothing and refuses every transaction. A slot that names it is closed, and the last level of the tests' chains names it for recovery. It does not build on this package. This package takes it as a dev-dependency for its tests and its example. |
| [`kaa-sigscheme-ots`](../sigscheme-ots/README.md) | The one-time-signature sigscheme. It signs the whole transaction. An account names it directly, or it stands behind a recovery policy. It does not build on this package. This package takes it as a dev-dependency for its tests and its example. |
