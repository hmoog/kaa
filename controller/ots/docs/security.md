# Security properties

What was implemented, what it establishes, on what assumptions, what is
not verified, and the performance limits that were observed. Each claim
names the tests or the argument it rests on, so that it can be checked.

Every transaction in the tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on (`kaspa-txscript` 2.2.0). That is not
acceptance by a node, and nothing here ran on a node or was submitted
to any network. Mempool policy, relay and reorganizations are not
exercised.

The framework's own properties (an asset leaves only beside its account,
the account is spent only beside the controller it names) are
established in [kaa-account](../../../account/docs/security.md). This
document is about the one-time-signature controller. It is an endpoint:
it names nobody and decides by one signature check. In the tests, the
demo and the benchmark of this package the account names it
directly.

A controller that holds no key can stand between the account and this
one. What a recoverable controller there enforces (a spend path that
returns the account as it was, a recovery path, chains of levels and
their repairs) is established in
[kaa-controller-recoverable](../../recoverable/docs/security.md).
The tests of the two controllers together, with real keys, are in that
package:
[`tests/signed_paths.rs`](../../recoverable/tests/signed_paths.rs)
and
[`tests/signed_chain.rs`](../../recoverable/tests/signed_chain.rs).

## What was implemented

| Part | Where | What it is |
| --- | --- | --- |
| The one-time-signature controller | [contracts/ots_controller.ag](../contracts/ots_controller.ag), [contracts/effects.ag](../contracts/effects.ag) | One script of 7,604 bytes with one entry. Spent only under one signature of the next key of its chain, over the whole transaction. It may stand at any input. Its successor stands at the output with the same index. |
| The signed bytes | [src/message.rs](../src/message.rs) | The message and the commitment the script rebuilds, reproduced off chain. |
| The assembly of a spend | [src/spend.rs](../src/spend.rs) | From a plan to an assembled and executed transaction: the account, a path of steps (empty when the account names the controller), the controller that signs, assets and tokens. |
| The signing journal | [src/wallet.rs](../src/wallet.rs) | One local file that binds each one-time key to one message. |
| Tests, demo, benchmark | [tests/](../tests/README.md), `cargo run --bin demo`, `cargo run --bin bench` | 110 tests in nine files, a walkthrough of nine steps, and the tables of [measurements.md](measurements.md). |

Not implemented: a recovery path, and any limit on what the key chain
may do. This package ships no step: the one in
[tests/path.rs](../tests/path.rs) is a test fixture. The library
assembles no transaction without an account. See
[open-questions.md](open-questions.md).

## The claim

![Where the one-time-signature controller stands: at input 1 when the account names it, or one input further back for each step between the account and it.](images/composition.svg)

> A one-time-signature controller accepts a transaction only under one
> signature of the next key of its chain, over every input, every
> output and the lock time, with its successor at the output of its own
> index. Each key opens it once.
>
> Where an account names it directly, an asset or a token of the
> account leaves only as that key signed. The account comes back as
> that key signed: as it was, or naming another controller.
>
> Where steps stand between the account and it, its signature covers
> every step like every other input and output.

Four things limit the claim.

It promises no recovery and no limit on the key chain. An account that
names this controller directly belongs to its key chain altogether. The
key chain can pay out everything the account holds and can point the
account at another controller. If the chain stops, nothing else spends
the account. No second key, no delay and no veto exists in any script
here, and none was reviewed. A recovery path exists only behind a
recoverable controller, and that is the subject of
[kaa-controller-recoverable](../../recoverable/README.md).

It rests on openings that no script checks. The account names a
controller by ID. Nothing on chain says what a named ID is the ID of.
See [Assumptions](#assumptions).

Behind a step it rests on the step's own rules, which are another
script's. The signature covers the step's input and its output. It does
not make the step ask for this controller, and the library cannot read
what a step names. Here that layout is exercised with a test fixture
only.

The script does not fix where the controller stands. Two of them can
stand in one transaction, and one can stand at input 0 with no account
in the transaction. Neither moves anything of an account, and each
uses up a key. See
[Where the controller stands](#where-the-controller-stands).

## Properties established

Each property is stated with the reason it holds and the tests that
show it. Unless another file is named, a test is in the file its
section names. Outside [tests/path.rs](../tests/path.rs) the account
names the controller directly in every test: the account is input 0,
the controller is input 1, and the assets follow from input 2. Test
names say "controller" for the one-time-signature controller.

### A signed transaction cannot be changed

The script rebuilds the signed bytes from the transaction it is spent
in: every input by outpoint, value and sequence, every output by value,
covenant ID and script, and the lock time. It pins the version, the
subnetwork, gas and the payload
([contracts/effects.ag](../contracts/effects.ag)).

[tests/adversarial.rs](../tests/adversarial.rs) takes a validly signed
payment, changes one thing, and checks that the one-time-signature
controller refuses. Where the account has a rule of its own against the
change, the test asserts on that input as well. Where the owner's key
signs the changed layout itself, the test says what still refuses then.

| Property | Tests |
| --- | --- |
| The payee, the change and every amount are fixed, the values of the two successors included. The account and the controller each refuse to hold more or less, also when the owner's key signs the shifted values. | `the_payee_cannot_be_changed`, `the_change_cannot_be_sent_elsewhere`, `amounts_cannot_be_changed` |
| No output is added, removed or reordered. No asset is swapped, added or removed. | `outputs_cannot_be_added_removed_or_reordered`, `assets_cannot_be_swapped_added_or_removed` |
| Nobody who holds a signed spend changes the account's successor, and with it the controller the account names. Another account witness beside the signed spend is refused by the account. With the successor changed to match, the controller refuses. Only a signature of the key changes it: see [The key chain decides everything the account does](#the-key-chain-decides-everything-the-account-does). | `only_the_key_changes_the_accounts_successor` |
| The controller's successor and its next guard are fixed. | `the_controllers_successor_cannot_be_changed`, `the_controllers_successor_stands_at_its_own_index` |
| Lock time, sequences, payload, gas, subnetwork and version are fixed. A payment signed with a lock time carries it. | `transaction_metadata_cannot_be_changed`, `a_lock_time_is_signed_and_carried` in [tests/spend.rs](../tests/spend.rs) |
| A covenant binding cannot be added to a signed output or taken from one. The account and the controller each refuse a second output under their own ID, also when the owner's key signs it. | `covenant_bindings_cannot_be_added_or_removed` |
| Only the chain's next key signs. An altered proof or salt is refused, and the chain values a signature reveals do not serve another salt. | `a_signature_needs_the_chains_next_key`, `an_altered_proof_or_salt_is_refused`, `a_reground_salt_cannot_reuse_the_revealed_chain_values` |
| Nothing of the account leaves without the account. With the account left out, or with an ordinary coin in its place, the assets refuse, whatever the owner's key signs. With an ordinary coin at input 0 the controller refuses as well. | `the_account_cannot_be_left_out`, `an_ordinary_coin_cannot_stand_in_for_the_account` |
| An asset follows only its own account, even in a transaction the owner signed. | `an_asset_follows_only_its_own_account_even_when_the_owner_signs` |

`the_transaction_the_owner_signed_passes` ties the hand-built
transaction these tests bend to the one the library assembles: the same
message, the same witnesses, the same outputs.

`fields_outside_the_message_are_documented_not_protected` records what
the signature does *not* cover: an input's compute budget and the
transaction's storage-mass commitment. The script cannot read either.
Neither moves value.

### Nothing can be appended

The witness holds the next guard and the signature. It holds no count
of what was signed. The script signs as many inputs and outputs as the
transaction has, so a transaction has no part after the signed part. An
input or an output that somebody adds is one the signature does not
cover.

| Property | Tests |
| --- | --- |
| A key-locked coin appended by a stranger is refused, with or without an output that takes it back. So is an output paid out of the fee. | `nothing_can_be_appended_to_the_signed_transaction` in [tests/adversarial.rs](../tests/adversarial.rs) |
| A further asset of the account is refused after a signed spend that fills the input bound, and a further output after one that fills the output bound. | `one_asset_more_than_the_bound_is_refused`, `one_output_more_than_the_bound_is_refused` in [tests/bounds.rs](../tests/bounds.rs) |
| A token of the account appended to a signed spend is refused. | `no_token_rides_along_unsigned` in [tests/tokens.rs](../tests/tokens.rs) |
| Nobody raises the fee of a signed transaction. A coin added by somebody else makes another transaction. The same payment with a higher fee is another message, and a bound key signs one. | `a_spend_pays_its_own_fee_and_nobody_raises_it_afterwards` in [tests/wallet_journal.rs](../tests/wallet_journal.rs) |

So nobody but the owner pays the fee of a spend, and nobody raises it.
kaspa-ots-chain lets somebody else pay the fee of a signed payment.
This controller does not.

### A signature is for one transaction

The message names the controller that signs, the covenant ID at input
0, the guard the key opens and the guard the controller holds
afterwards. The effects name the outpoint of every input, those of the
account and of the one-time-signature controller included.

[tests/replay.rs](../tests/replay.rs).

| Property | Tests |
| --- | --- |
| A signature is useless once the guard has moved. | `a_signature_is_useless_after_the_guard_moves` |
| It does not serve another one-time-signature controller that holds the same guard. The key itself fits both guards: only the journal keeps it from signing for both. | `a_signature_cannot_be_used_on_another_controller_with_the_same_guard`, `the_controller_id_alone_separates_otherwise_identical_transactions` |
| It does not serve another account that names the same one-time-signature controller. | `a_signature_cannot_be_used_for_another_account_that_names_the_same_controller`, `the_account_id_alone_separates_otherwise_identical_transactions` |
| It names the outputs it spends, not only the guard. | `a_signature_names_the_outputs_it_spends_and_not_only_the_guard` |
| The guard must move, and never to zero. | `the_guard_must_move` |
| The last key installs the head it signs and no other. An earlier key installs only its chain's next guard. Keys sign in chain order. | `the_last_key_installs_the_head_it_signs_and_no_other`, `a_key_before_the_last_installs_only_its_chains_next_guard`, `keys_sign_in_chain_order` |

Behind a recoverable controller a signature does not serve another
account whose own recoverable controller names the same key chain
either. That is shown in the other package:
`a_signature_for_one_account_is_not_good_for_another_behind_the_same_key_chain`
in its
[`tests/signed_paths.rs`](../../recoverable/tests/signed_paths.rs).

### The key chain decides everything the account does

The script has no rule about output 0 beyond signing it. The account
follows whatever the controller beside it approves. Where the account
names this controller directly, nothing else has a say. So the key
chain can point the account at another controller: another key chain,
another signature scheme, or a controller with a recovery path. The
account ID and the address stay.

Whoever holds the next key therefore holds the account, not only what
is in it. The owner gains a way to change keys and schemes without
moving funds. The owner loses any hold a second party could have had: a
thief with the next key takes the account for good, and no script lets
anybody take it back. An account that names this controller directly
has no recovery path.

| Property | Tests |
| --- | --- |
| The owner's key signs a spend in which the account comes back naming another one-time-signature controller. Every input passes, and the account ID stays. Afterwards the library of the old chain refuses to sign for the account, the account's script refuses such a transaction built by hand, and the new controller signs. The library does not point an account at zero, which the account's script refuses as well. | `the_key_points_the_account_at_another_controller` in [tests/spend.rs](../tests/spend.rs), `only_the_key_changes_the_accounts_successor` in [tests/adversarial.rs](../tests/adversarial.rs), demo step 9 |
| The journal signs such a move like any other spend and binds its key to it. Afterwards it refuses to sign for the account it gave away, and uses no key for that. | `a_key_of_the_chain_can_move_the_account` in [tests/wallet_journal.rs](../tests/wallet_journal.rs) |
| The tokens that name the account go with it. After the move the old chain does not move them, and the new controller does. | `tokens_follow_the_account_wherever_the_key_moves_it` in [tests/tokens.rs](../tests/tokens.rs) |
| A stopped chain is the end of such an account. The transaction that would repair it is built in full: a controller on a fresh key chain stands at input 1 and signs for the account to name it. The account refuses, and no other input does. | `a_stuck_chain_stays_stuck` in [tests/wallet_journal.rs](../tests/wallet_journal.rs) |

Behind a recoverable controller this is different, and the other
package shows it with real keys in its
[`tests/signed_paths.rs`](../../recoverable/tests/signed_paths.rs).
The key chain that spends cannot move the account
(`the_key_chain_that_spends_cannot_move_the_account`). A second key
chain named for recovery replaces a stopped one
(`a_second_key_chain_named_for_recovery_repairs_a_stopped_account`).
That second key chain is a master key: it also pays out what the
account holds (`the_key_chain_named_for_recovery_is_a_master_key`).

### Where the controller stands

The script fixes no input index. It requires its successor at the
output with the index the controller is spent at
([contracts/effects.ag](../contracts/effects.ag)). What a reader finds
at an input is therefore not by position the controller of the account
at input 0. The account's own state says which controller it names, and
the account's own script asks for that one at input 1.

| Consequence | Who gains or loses | Tests |
| --- | --- | --- |
| Beside its account the controller is input 1, by the account's rule and not by this script's. The two exchanged, or either of them behind an asset, is refused. When the owner's key signs the controller at input 2 with its successor at output 2, the controller and both assets pass, and the account alone refuses. | Nobody gains. The rule that keeps the two side by side is the framework's. | `the_account_is_input_zero_and_its_controller_input_one` in [tests/adversarial.rs](../tests/adversarial.rs) |
| The successor stands at the output with the controller's own index. Behind the payee or the change it is refused, also when the owner's key signs that order. Without the rule the successor sits behind the payee. | Nobody is robbed without the rule. Wallets read the successor at that output. | `the_controllers_successor_stands_at_its_own_index` in [tests/adversarial.rs](../tests/adversarial.rs) and in [tests/necessity.rs](../tests/necessity.rs) |
| Two one-time-signature controllers can stand in one transaction: the one the account names at input 1 and a second one at input 2. Each signs the whole transaction under its own ID, and every input passes the shipped script. With the two exchanged the account refuses. | Nobody gains. Each signature covers the whole transaction, so the second adds nothing and takes nothing, and it decides nothing for the account. The owner of the second chain loses one key. | `a_second_controller_may_sign_along` in [tests/necessity.rs](../tests/necessity.rs) |
| The controller can stand at input 0 with no account in the transaction. Its key then signs with the controller's own ID where the account ID stands, because the message names the covenant ID of whatever input 0 carries. The controller's script passes. The assets in the same transaction refuse: no input carries their account's ID. | Nobody gains: nothing of an account moves that way. The owner of the chain loses one key. The library's `Spend` does not build such a transaction. | `the_account_cannot_be_left_out` in [tests/adversarial.rs](../tests/adversarial.rs) |
| A controller that the account does not name is refused by the account, not by this script. Its own signature is good and its own script passes. | Nobody gains: a key chain the account does not name moves nothing of the account. The protection is the framework's rule that the account is spent only beside the controller it names. | `the_controller_id_alone_separates_otherwise_identical_transactions` in [tests/replay.rs](../tests/replay.rs), `a_signature_is_for_one_controller_by_more_than_the_field` in [tests/necessity.rs](../tests/necessity.rs), `tokens_follow_the_account_wherever_the_key_moves_it` in [tests/tokens.rs](../tests/tokens.rs), `a_stuck_chain_stays_stuck` in [tests/wallet_journal.rs](../tests/wallet_journal.rs) |
| The controller signs for whatever account stands at input 0. A second account that names the same controller passes beside it when the owner's key signs that. The first account's assets refuse. | Nobody gains. Assets follow only their own account. | `an_asset_follows_only_its_own_account_even_when_the_owner_signs` in [tests/adversarial.rs](../tests/adversarial.rs) |

The test with the controller at input 0 runs two transactions. In the
first the controller passes and the two assets beside it refuse. The
second holds the controller and an ordinary coin that pays the fee, and
every input passes: a whole transaction with no account in it, which
uses up a key and moves nothing of any account.

The same holds for two outputs opened under one covenant ID. The engine
accepts such an opening. The script fixes no input, so one signature
spends both in one transaction, each at its own index, and both come
back there. With the two successors admitted crosswise both refuse.
Nothing is gained by it, and the library opens and accepts one output
only: `verify_ots_controller_genesis` refuses the opening
(`the_controller_genesis_is_one_output_of_this_script` in
[tests/spend.rs](../tests/spend.rs)).

### Behind a step

Other controllers can stand between the account and this one. The
account names the first, each names the next, and the last names this
controller. Such a controller is a step: it holds no key, checks no
signature and asks for the output it names among the inputs. This
controller then stands one input further back for each step, and so
does everything behind it.

This package ships no step, and its library knows none. A spend
takes steps as a path: for each one its output, the script that spends
it and the script of its successor, made by whoever wrote the step.
[tests/path.rs](../tests/path.rs) uses the fixture in
[tests/contracts/pass.ag](../tests/contracts/pass.ag), which names one
output, asks for it among the inputs and comes back as it is. It has no
rule about the account. It is not a shipped type.

| Property | Tests |
| --- | --- |
| The controller signs from behind one step and from behind two. Each of the account, the steps and the controller comes back at the output with the index of its input. The step's witness holds no signature. The next key signs from behind the same step. | `the_controller_signs_from_behind_a_step_it_does_not_know`, `the_controller_signs_from_behind_two_steps` |
| The signature covers every step. A step's successor with another script or another value, or another output of the step's script in the step's place, is refused by the controller that signs. It does not rely on the step's own rules for that. | `the_signature_covers_every_step` |
| A token of the account moves from behind a step. | `a_token_moves_from_behind_a_step` |

What the key chain can do to an account behind a step is what the
step's script allows. The fixture has no rule about the account, so it
would allow whatever the key signs. No test here moves an account from
behind it. A recoverable controller on its spend path returns the
account as it was: see
[kaa-controller-recoverable](../../recoverable/docs/security.md).

### What the library can and cannot check about a path

The library checks what it can see before it signs. The account names
the first step of the path, or the controller that signs when the path
is empty. Every step carries the covenant ID it claims. No controller
stands in the transaction twice. The assets and the tokens are the
account's.

The library cannot read what a step names, because it does not know a
step's type. A path whose step names another controller is no error to
`Spend::check` or `Spend::message`. The step's own script refuses the
transaction.

So it matters which function signs:

- `Wallet::authorize` signs in memory, runs every input in the script
  engine and only then binds the key. A path that does not lead to this
  controller costs no key.
- `Spend::message` and `Wallet::sign` run nothing. A key that
  `Wallet::sign` binds to a transaction a step refuses is used up.
- `Spend::assemble` refuses to build such a transaction, because it
  runs what it builds.

Nobody takes anything in any of these cases. The owner who signs
without running the transaction loses one key of the chain.

A step's script passes wherever the output it names is among the
inputs, whether or not the account leads to it. That is a second thing
the library cannot see, and here every script passes. Take a key chain
that one controller names for spending and another account's
controller names for recovery. A plan pays from the first account and
carries the second controller as a further step, on its recovery path,
coming back with other names. The engine accepts it. The journal would
have signed a payment that also replaced the names of somebody else's
controller. A review during this work found that, and the library now
refuses it by what it can read: a step that comes back
under another script than it has is refused unless the spend says
`repair: true`.

| Property | Test |
| --- | --- |
| A spend that does not say it is a repair changes no step. The refusal names the reason and binds no key. | `the_library_refuses_what_it_can_see_is_wrong_with_a_path` in [tests/path.rs](../tests/path.rs), with a fixture step |
| The plan above is refused as a payment and binds no key. Said to be a repair, it is signed, and the second account stands behind other names. | `a_payment_repairs_nothing_on_the_side` in the other package's [`tests/signed_paths.rs`](../../recoverable/tests/signed_paths.rs) |

What this does not give: with `repair: true` the library signs for
every changed step of the path, whichever account it belongs to. The
flag says that a change is meant. It does not say which. A wallet that
lets a key sign a repair has to read each changed step and show it.

| Property | Tests |
| --- | --- |
| The library refuses a spend with no path although the account names a step, a path that starts with a controller the account does not name, the same controller twice, a step whose output is not of the covenant it claims, and a path in front of a controller the account names itself. With two steps exchanged it refuses as well. | `the_library_refuses_what_it_can_see_is_wrong_with_a_path`, `the_controller_signs_from_behind_two_steps` in [tests/path.rs](../tests/path.rs) |
| The account names a step that names a stranger's controller. `Spend::message` has no objection. `Wallet::authorize` refuses, and the key stays free. A copy of the journal signs through `Wallet::sign` all the same. `Spend::assemble` then refuses to build the transaction, and built by hand the step is the one input that refuses. Behind a step that names this controller the journal signs. | `the_journal_runs_a_path_before_it_binds_a_key` in [tests/path.rs](../tests/path.rs) |
| Without any path: the library signs only where the account names the controller and each of the two is the live output it claims to be. A controller on the journal's own chain that the account does not name, and an account that names another controller, leave the key free. | `a_spend_that_cannot_be_valid_leaves_the_key_free` in [tests/wallet_journal.rs](../tests/wallet_journal.rs) |

The same with a real step is shown in the other package:
`a_step_is_made_only_of_a_controller_that_is_what_it_says` and
`the_journal_runs_the_whole_path_before_it_binds_a_key` in its
[`tests/signed_paths.rs`](../../recoverable/tests/signed_paths.rs).

### Tokens move only as signed

The script has no rule for tokens. It signs every input and every
output, each output with the covenant ID it carries, and the
transaction holds nothing else.

[tests/tokens.rs](../tests/tokens.rs). The token is the KCC-20 reference
implementation's public-mint program, compiled from its checkout and
taken only if the result is the published program. Its own script runs
in every test.

| Property | Tests |
| --- | --- |
| Tokens reach the account by an ordinary KCC-20 transfer to its account ID or to its address. None of the account's keys signs. | `tokens_reach_an_account_without_its_keys` |
| One signature moves KAS and tokens together: by account ID, at the address, several outputs merged, two tokens in one spend. | `tokens_held_by_covenant_id_move_beside_the_account`, `one_signature_moves_kas_and_tokens`, `several_token_outputs_merge_under_one_signature`, `two_tokens_move_in_one_spend` |
| Where the tokens go is signed. Another owner, another split, changed borrow fields, one sompi moved, a binding removed: each is refused by the one-time-signature controller, also where the token itself accepts it. | `where_the_tokens_go_is_signed` |
| No token rides along unsigned. A token of the account added to a signed payment is refused by the one-time-signature controller while every other input passes. | `no_token_rides_along_unsigned` |
| Tokens follow the account. A fresh chain installed by the last key moves them. A controller the account does not name does not: the library refuses, and built by hand the account refuses. The key that signs for the account can hand it, with the tokens that name it, to another controller. | `tokens_follow_the_account_wherever_the_key_moves_it` |
| The token keeps its own rules. Where the library is wrong about them, the token's script decides and the journal binds no key. | `the_token_keeps_its_own_rules` |
| Tokens at the address move only beside an asset of the account. Any KAS paid to the address by anybody is enough. | `tokens_at_the_address_need_an_asset_and_any_deposit_will_do` |
| A top-up by a stranger voids a signature over a token output open to borrowed receive. The library does not sign for one. | `a_top_up_voids_a_signature_over_an_open_token_output` |
| The journal binds one key to one spend with its transfers. Token inputs and outputs count against the bounds. | `the_journal_signs_a_spend_with_tokens_once`, `tokens_count_against_the_bounds` |

A signature fixes the covenant ID of every output and not which input
of that covenant admits it: the script language cannot read that. For
this token it changes nothing, because the input that leads a transfer
counts the outputs it admits itself
(`which_token_input_admits_the_outputs_is_the_tokens_rule`). Another
token program could differ.

A token moves from behind the fixture step
(`a_token_moves_from_behind_a_step` in
[tests/path.rs](../tests/path.rs)). No test moves tokens behind a
recoverable controller or in a repair, here or in the other package.

### The bounds are exact

One signature covers at most 16 inputs and 8 outputs. Where the account
names the controller directly, that is 14 assets after the account and
the controller, and 6 outputs after their two successors. Each step of
a path takes one more of each. The loops that rebuild the signed bytes
are unrolled by the compiler, so the numbers are part of the script.

[tests/bounds.rs](../tests/bounds.rs).

| Property | Tests |
| --- | --- |
| The largest payment the shipped script allows passes under committed budgets and the relay fee floor. | `the_largest_spend_the_bounds_allow_passes` |
| One asset or one output more is refused by the library before a key is used, and by the script when the owner signs it by hand. The one-time-signature controller is the only input that refuses. | `one_asset_more_than_the_bound_is_refused`, `one_output_more_than_the_bound_is_refused` |
| A copy compiled with other bounds is another script. An output of the one is none of the other. The account's script and the address are the same under both. | `other_bounds_are_another_type` |
| The smallest spend is the account and its controller with their two successors: 2 inputs and 2 outputs. The scripts accept it. It pays no fee, and `Spend::prove` refuses it. With less there is nothing for the library to sign. | `the_smallest_spend_is_the_account_and_its_controller` in [tests/spend.rs](../tests/spend.rs) |

### The script is what the documents say

[tests/generated.rs](../tests/generated.rs).

| Property | Tests |
| --- | --- |
| The checked-in Silverscript is what the pinned compiler produces, and nothing else lives beside it. | `checked_in_silverscript_is_current` |
| The app holds one actor with one entry, `authorize`, which authenticates what `checked_effects` returns. `effects.ag` is a function and no app. | `the_app_holds_one_actor_with_one_entry` |
| The bounds in the contract equal the library's, and each domain tag is spelled once. | `the_bounds_in_the_contract_are_the_shipped_bounds` |
| The verifier is imported from the kaspa-ots-chain checkout. No file here defines it, and that file's hash equals a recorded value. | `the_verifier_is_upstreams_file_imported_and_not_copied` |
| The script has the recorded size: 7,604 bytes. | `the_script_size_is_the_recorded_one` |

## Each rule is necessary

A test of this kind compiles a copy of the script with one rule removed
and builds one concrete transaction. The shipped script must refuse it,
and the weakened copy must accept every input of it. If the copy still
refused, the rule would be redundant, or the transaction would be
failing for an unrelated reason and showing nothing.

[tests/necessity.rs](../tests/necessity.rs), over
[contracts/ots_controller.ag](../contracts/ots_controller.ag) and
[contracts/effects.ag](../contracts/effects.ag). In every case the
account names the controller directly: the account at input 0 stands
there as it is shipped, and the controller is input 1. Two cases differ
and say so. One has no account in its transaction. The other cuts a
rule of the account as well.
`the_test_message_is_the_shipped_message` ties the test's own message
builder to the library's.

The rules of a recoverable controller are removed one by one in its own
package: see
[its `docs/security.md`](../../recoverable/docs/security.md).

| Rule removed | What then gets through | Test |
| --- | --- | --- |
| The guard a signature installs is not zero | The last key of a chain installs a zero guard, which no key opens. Nothing signs for the account again. An account that names this controller directly is then frozen with everything it holds. | `a_zero_guard_cannot_be_installed` |
| The guard a signature installs is not the guard it opened | The last key of a chain leaves its guard in place and signs a second transaction on chain. | `a_guard_left_in_place_lets_its_key_sign_twice` |
| Input 0 carries a covenant ID | A key signs with an ordinary coin at input 0. The key is used up, and nothing of an account moves. | `a_controller_acts_for_an_account_in_front_of_it` |
| The link rule: the key that signs is the one the guard commits to | A stranger's key signs, pays itself and installs its own chain. | `the_one_time_key_must_open_the_guard`, `each_branch_of_the_link_rule_admits_one_kind_of_key` |
| The successor holds the value the controller held | The fee is taken out of the controller's own value. | `the_controller_keeps_its_reserve` |
| Version, subnetwork, gas and payload are pinned | A relayer changes a field nobody signed. This is shown at script level. A node's own transaction rules may refuse some of these first. That validator is not part of these tests. | `version_subnetwork_gas_and_payload_are_pinned` |
| The successor stands at the output with the index the controller is spent at | The controller's successor sits behind the payee. Nobody is robbed. Wallets read the successor at the output with the controller's index. | `the_controllers_successor_stands_at_its_own_index` |
| The outpoint (transaction ID and index), the value and the sequence of an input are signed | A coin of the same value is swapped in, from another transaction or from the same one. The signer is misled about an amount. The sequence is changed after signing. | `an_input_is_signed_by_its_outpoint_value_and_sequence` |
| The value, covenant ID and script of an output are signed | One payee takes another's money, a binding is attached to a payment, or the payee is replaced. | `an_output_is_signed_by_its_value_binding_and_script` |
| The script length of an output is signed | Two signed outputs are folded into one with the same bytes, and the change becomes fee. | `the_script_length_frames_the_outputs` |
| The lock time is signed | A relayer sets a lock time on a spend that was signed without one. | `the_lock_time_is_signed` |

No rule says at which input the controller stands, so no case removes
one. `a_second_controller_may_sign_along` builds the transaction such a
rule would refuse, against the shipped script with nothing cut: see
[Where the controller stands](#where-the-controller-stands).

Rules for which no transaction was found, and what covers for each:

| Rule | Why nothing gets through without it | Test |
| --- | --- | --- |
| The controller's own input carries a covenant ID | The entry returns a successor, and the engine counts none for an input outside every covenant. | `a_copy_outside_every_covenant_cannot_be_spent_anyway` |
| The controller's own ID in the message | Its outpoint and its successor's covenant ID are in the effects. And the account names one controller and refuses any other at input 1. The field, the effects or that rule would each do alone. With all three gone, a signature passes with another one-time-signature controller that holds the same guard. That one copy cuts a rule of the account too. | `a_signature_is_for_one_controller_by_more_than_the_field` |
| The ID at input 0 in the message | The outpoint of input 0 and its successor's covenant ID are in the effects. Either the field or those two would do alone. | `a_signature_is_for_one_account_twice_over` |
| The guard in the message | The controller's outpoint is in the effects, and an outpoint holds one guard. | `the_guard_in_the_message_is_covered_by_the_controllers_outpoint` |
| The guard the controller holds afterwards, in the message | The successor's script holds it, and the successor is signed like every output. | `the_successor_guard_is_covered_by_the_signed_output` |
| The `KOA1/*` tags | They separate these bytes from anything else the same key might sign. Nothing here signs anything else. | `the_tags_separate_domains_and_nothing_else` |
| The two explicit bounds on the number of inputs and of outputs | The pinned compiler writes a range check of its own for every loop over a range read at run time. | `the_explicit_bounds_repeat_what_the_compiler_checks` |

These are kept on purpose. The four message fields make the message say
what it authorizes without reference to a transaction, and a variant
that signs less than every outpoint would need them.

The explicit bounds are kept because the compiler's range check is
marked in its source as one that may move to debug builds. Without it
an input or an output past a bound would be one that nobody signed. The
case shows this with copies whose loops are written out the way the
compiler would unroll them without its check: an asset nobody signed
for leaves as fee, an appended output pockets the fee, and with both
bounds gone the asset goes to whoever appends it.

## The journal

[tests/wallet_journal.rs](../tests/wallet_journal.rs), 23 tests.
[wallet.md](wallet.md) has the guarantees, the limits and a table of
the tests. The property the chain cannot give is shown from both sides:

- `the_script_accepts_two_transactions_under_one_key_and_only_the_journal_prevents_them`
  ([tests/replay.rs](../tests/replay.rs)): the script accepts either of
  two transactions signed by the same key. Only one can confirm, but
  both signatures exist.
- `a_bound_key_refuses_every_other_message`,
  `two_processes_racing_for_one_key_release_one_message`: the journal
  releases one.
- `a_restored_snapshot_can_sign_twice_and_the_journal_cannot_know`: and
  where it stops.

A spend that fails in the script engine, or under the relay fee floor,
uses no key (`a_spend_the_script_would_refuse_is_never_released`,
`a_spend_that_cannot_be_valid_leaves_the_key_free`). That holds for
every spend `Wallet::authorize` takes: a payment, a move of the account
to another controller (`a_key_of_the_chain_can_move_the_account`), and
a spend from behind steps
(`the_journal_runs_a_path_before_it_binds_a_key` in
[tests/path.rs](../tests/path.rs)). A repair with the account in it is
such a spend, with a recoverable controller's recovery step in the
path and `repair: true`. The other package shows it:
`the_journal_assembles_a_repair_like_a_payment` in its
[`tests/signed_paths.rs`](../../recoverable/tests/signed_paths.rs).

`Wallet::sign` binds the key before any script has run. A transaction
without an account is none that `Wallet::authorize` takes, so it would
be signed that way. No test signs one through a journal.

## Assumptions

- **The framework holds** as documented in kaa-account.
- **Every step on a path holds** as its own documents say. An account
  that names this controller directly has none. For a recoverable
  controller and its placeholder, see kaa-controller-recoverable.
- **Every opening was verified**: the account's and the
  one-time-signature controller's (`verify_account_genesis` in
  kaa-account, `verify_ots_controller_genesis` here), and that of every
  step and of every output a step names. Nothing on chain checks what a
  named ID is the ID of. Each check also needs the transaction to have
  been accepted on the intended network, which the caller establishes.
- **kaspa-ots-chain's signature is unforgeable for a key used once.**
  The scheme, its parameters and its verifier are used unchanged and
  were not reviewed here.
- **BLAKE3** is collision and preimage resistant.
- **One journal file, never restored, never copied**, on a filesystem
  that honors locks and durable writes.
- **The pinned script engine and compiler** behave as consensus and as
  the checked-in Silverscript show.
- **The wallet shows the owner what is signed.** The signature covers
  exactly the bytes in [protocol.md](protocol.md). An owner misled about
  what those bytes mean signs away whatever they describe. That
  includes the controller the account names afterwards: a signature
  that names another one gives the account away.
- **A token program is what its publisher says**, and asks for its
  owner and for nothing weaker. A covenant ID does not say which script
  runs under it. The script signs where tokens go. It cannot make a
  token refuse a spend that the token would allow without the account.
  The one program used here is the reference implementation's, at
  commit `27f8403`. It was not reviewed for this project, and KCC-20 is
  a draft.

## Not verified

- **Acceptance by a node.** Nothing here ran on a node. Mempool policy,
  fee relay and reorganizations are not exercised. The relay fee floor
  the library applies is computed locally.
- **That one of two transactions that spend the same outputs
  confirms.** Each passes the script engine: two payments under one
  key here, a payment and a repair in the other package
  (`a_payment_signed_before_a_repair_is_void_after_it` in its
  [`tests/signed_paths.rs`](../../recoverable/tests/signed_paths.rs)).
  That an output is spent once is the rule of the UTXO set. No script
  run shows which of the two confirms.
- **A recovery path.** An account that names this controller directly
  has none, and this package runs no recoverable controller. What
  the two enforce together is tested in the other package and
  stated in
  [its `docs/security.md`](../../recoverable/docs/security.md).
  A controller that limits what a key chain may do does not exist
  there either, and none was reviewed. What was run for recovery
  there is a placeholder, a key chain, and a chain of levels. Each of
  the last two is a master key. Its tests with real keys run no repair
  without the account by a key chain that is itself named for recovery
  (the one that was run is that of a lower level, built by hand and
  signed with no journal). They neither pay out nor move the account
  through a lower level.
- **A real step in this package.** The path is exercised here with
  a fixture that has no rule about the account.
- **Which steps a repair changes.** With `repair: true` the library
  signs for every changed step. Nothing here reads what a step names
  before or after.
- **Tokens behind a recoverable controller or in a repair.**
- **The composition of the scripts.** It was tested with concrete
  transactions, not proven. That no other transaction gets through is
  not shown.
- **Any independent review** of the script, the journal or the reused
  signature construction.
- **Post-quantum security.** Not claimed. The script contains no
  elliptic-curve signature check, and the framework's two scripts
  verify no signature. That is an observation, not a reviewed result.
- Any token program but the reference implementation's public-mint
  token, any other covenant in the same transaction, and KCC-20's
  borrowed receive beyond the amount-threshold scheme.
- Whether a signed transaction stays valid across a reorganization that
  restores an earlier state. Reasoned about, not tested against a node.

## Observed performance limits

Offline measurements with the pinned mainnet mass parameters, from
`cargo run --bin bench`, `cargo run --bin demo` and the tests
that print sizes. [measurements.md](measurements.md) has the tables.

| What | Observed | Source |
| --- | --- | --- |
| Script | 7,604 bytes. It travels in the witness of every transaction it signs: 9,729 bytes with the proof and the salt. | bench |
| A payment of one asset to one payee with change | 10,524 bytes, compute mass 13,894, transient mass 42,096. 23 fit in an otherwise empty block, by mass alone. | bench |
| The one-time-signature controller's script units | 192,234 in that payment. 241,579 in the largest payment the bounds allow, 14 assets and 6 payees. The count depends on the signature. | bench, `the_largest_spend_the_bounds_allow_passes` |
| Inputs and outputs per signature | 16 and 8, fixed in the script. | `one_asset_more_than_the_bound_is_refused`, `one_output_more_than_the_bound_is_refused` |
| The same payment behind one recoverable controller | 10,910 bytes with 4 inputs and 5 outputs: 386 bytes more. | `what_a_repair_costs` in the other package's [`tests/signed_chain.rs`](../../recoverable/tests/signed_chain.rs) |
| Small reserves | With 1 KAS in each of the two outputs a payment recreates, storage mass sets a relay fee floor of 7,796,600 sompi, and 6 such payments fill a block. | bench |
| One transaction at a time | A signature names the outpoints of the account and of the one-time-signature controller. The next payment spends the two outputs this one creates. | `a_signature_names_the_outputs_it_spends_and_not_only_the_guard` in [tests/replay.rs](../tests/replay.rs) |
| One key per transaction | A transaction that never confirms has used up its key, and the chain stops. For an account that names this controller directly that is the end of the account. | reasoned, not tested on a node. `a_stuck_chain_stays_stuck` in [tests/wallet_journal.rs](../tests/wallet_journal.rs) shows what a stopped chain means |

## What this controller does not protect against

The list of limits is in [type.md](type.md#limits). In short, this
controller does not protect against:

- a stopped chain, which is the end of an account that names it
  directly;
- whoever holds the next key, who can pay everything out and point the
  account at another controller;
- a fee that turns out too low, or a signed input that disappears;
- a key bound to a transaction that was not run first and turns out
  invalid;
- a relying party that does not verify every opening;
- two signatures under one key if the journal's assumptions fail;
- tokens the library does not sign for.
