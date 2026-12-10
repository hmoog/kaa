# Security properties

What was implemented, what it establishes, on what assumptions, what is
not verified, and the performance limits that were observed. Each claim
names the tests or the argument it rests on, so that it can be checked.

Every transaction in the tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on (`kaspa-txscript` 2.2.0). That is not
acceptance by a node, and nothing here ran on a node or was submitted
to any network. Mempool policy, relay and reorganizations are not
exercised.

The framework's own properties (a coin leaves only beside its account,
the account is spent only beside the controller it names) are
established in [kaa-account](../../account/docs/security.md). This
document is about the one-time-signature sigscheme. It is a sigscheme:
it names nobody and decides by one signature check. In the tests, the
demo and the benchmark of this package the account names it
directly.

A policy can stand between the account and this
one. What a recovery policy there enforces (a spend path that
returns the account as it was, a recovery path, chains of levels and
their repairs) is established in
[kaa-policy-recovery](../../policy-recovery/docs/security.md).
The tests of the two controllers together, with real keys, are in that
package:
[`tests/signed_paths.rs`](../../policy-recovery/tests/signed_paths.rs)
and
[`tests/signed_chain.rs`](../../policy-recovery/tests/signed_chain.rs).

## What was implemented

| Part | Where | What it is |
| --- | --- | --- |
| The one-time-signature sigscheme | [contracts/sigscheme.ag](../contracts/sigscheme.ag) | One script of 6,533 bytes with one entry. Spent only under one signature of the next key of its chain over a message that holds `m`, the engine's signing hash of its input, which a helper signature ties to the transaction, and the ID of the account at the input its witness names. It may stand at any input. Its successor is the one output bound to its input, at any output. |
| The one-time signature | [src/ots.rs](../src/ots.rs), [contracts/ots.ag](../contracts/ots.ag) | A copy of kaspa-ots-chain's signature at commit `1ceab42`: the signer and its key chain in Rust, the verifier and the tagged hashes the script computes in Argent. The structure is kaspa-ots-chain's, the tags are one byte each of this package's own. See [The one-time signature](#the-one-time-signature). |
| The signed bytes | [src/message.rs](../src/message.rs) | The message and the helper signature, off chain. `m` is computed with the engine's own function by kaa-account's `spend::signing_hash`. |
| The assembly of a spend | [src/spend.rs](../src/spend.rs) | What this controller adds to kaa-account's spend builder ([`crates/account/src/spend.rs`](../../account/src/spend.rs)): the message its key signs, the arguments of its witness, and its own refusals. The builder goes from a plan to an assembled and executed transaction: the account, a path of policies (empty when the account names the controller), further accounts the caller names, the controller that signs, coins and tokens. |
| The signing journal | [src/wallet.rs](../src/wallet.rs) | One local file that binds each one-time key to one message. It signs a checked spend and no bare message. |
| Tests, demo, benchmark | [tests/](../tests/README.md), `cargo run --bin demo`, `cargo run --bin bench` | 124 tests in eleven files, a walkthrough of nine steps, and the tables of [measurements.md](measurements.md). |

Not implemented: a recovery path, and any limit on what the key chain
may do. This package ships no policy: the one in
[tests/path.rs](../tests/path.rs) is a test fixture. The library
assembles no transaction without an account. See
[open-questions.md](open-questions.md).

## The claim

![Where the one-time-signature sigscheme stands: right after the account when the account names it, or one input further back for each policy between the account and it.](images/composition.svg)

> A one-time-signature sigscheme accepts a transaction only under one
> signature of the next key of its chain, over the engine's signing
> hash of its input: every input by its outpoint and sequence, every
> output, the lock time and the transaction's other fields. Its
> successor is the one output bound to its input, where the key signed
> it. Each key opens it once.
>
> Where an account names it directly, a coin or a token of the
> account leaves only as that key signed. The account comes back as
> that key signed: as it was, or naming another controller.
>
> Where policies stand between the account and it, its signature covers
> every policy like every other input and output.

Five things limit the claim.

It rests on a step that is argued and not reviewed: that the `m` in a
signed message is the engine's signing hash of the transaction it is
spent in. See [The binding step](#the-binding-step). The engine's hash
also leaves the amounts of the other inputs out. See
[What the signing hash covers](#what-the-signing-hash-covers).

It promises no recovery and no limit on the key chain. An account that
names this controller directly belongs to its key chain altogether. The
key chain can pay out everything the account holds and can point the
account at another controller. If the chain stops, nothing else spends
the account. No second key, no delay and no veto exists in any script
here, and none was reviewed. A recovery path exists only behind a
recovery policy, and that is the subject of
[kaa-policy-recovery](../../policy-recovery/README.md).

It rests on openings that no script checks. The account names a
controller by ID. Nothing on chain says what a named ID is the ID of.
See [Assumptions](#assumptions).

Behind a policy it rests on the policy's own rules, which are another
script's. The signature covers the policy's input and its output. It does
not make the policy ask for this controller, and the library cannot read
what a policy names. Here that layout is exercised with a test fixture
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
names the controller directly in every test. Outside
[tests/layouts.rs](../tests/layouts.rs) the account is input 0, the
controller is input 1, and the coins follow from input 2. Test
names say "controller" for the one-time-signature sigscheme.

### The binding step

The one-time key signs a message that ends in `m`. The script takes `m`
from the witness. What ties it to the transaction is one 64-byte
signature `helper` by the helper key, which the script checks twice
([protocol.md](protocol.md#the-helper-signature)):

1. with `OpCheckSig` against the engine's signing hash of the
   controller's input, hash type "all";
2. with `OpCheckSigFromStack` against `m`.

The step, stated plainly: a BIP-340 signature `(r, s)` that verifies
under one key `P` for two messages fixes the same point `R` in both
checks, with `s·G = R + e·P`, so the two challenges `e` are equal modulo
the group order. A challenge is the BIP-340 challenge hash of `r`, `P`
and the message, taken modulo the group order. So one signature passes
both checks only if `m` is the engine's signing hash, or the challenge
hash, taken modulo the group order, collides on two inputs that differ
only in the message. It does not matter that anybody can sign with the
helper key: the step uses no secret.

**This is an argument, not a reviewed result.** No test can show that
no collision exists. The tests show the cases the step is for: a
changed transaction with the owner's witness, with a fresh helper
signature beside the signed `m`, with the new hash as `m`, with a
helper signature by another key, of another length or over the hash
under another hash type. Each is refused, and the input that refuses is
the controller.

From `m` on, the signature is the one-time signature this package
copied from kaspa-ots-chain, over a message that holds `m`. The engine's signing hash is a BLAKE2b-256 hash keyed with
`TransactionSigningHash`. That a signature over `m` fixes the
transaction rests on that hash as well.

### What the signing hash covers

[protocol.md](protocol.md#m-the-engines-signing-hash) lists the parts.
At version 1 and hash type "all", the hash covers every input by its
outpoint and its sequence, the controller's own input by its outpoint,
the script it spends, its amount and its sequence, every output by its
value, its script and its covenant binding with the authorizing input,
and the version, lock time, subnetwork, gas and payload.

It leaves out:

- **The amounts of the other inputs.** A signer that is told a wrong
  amount for a coin computes the same `m`, and the signature passes
  (`the_hash_leaves_out_the_amounts_of_the_other_inputs` in
  [tests/adversarial.rs](../tests/adversarial.rs)). Every output is
  signed, so no output can be made to pay anybody else. What the wrong
  amount changes is the fee. Told less than an input holds, the signer
  pays a larger fee than intended, and the difference goes to whoever
  mines the transaction, which may be the party that misled the signer.
  Told more, the signer signs a transaction that pays less fee than
  intended, which may not be relayed, or that spends more than its
  inputs hold, which no node accepts. Either way the key is bound to a
  transaction that may never confirm. The loop-built commitment
  this script replaced repeated every input's value, so a signer that
  was misled produced a signature the chain refused. A signer protects
  itself by taking each amount from the transaction that created the
  outpoint: the outpoint names that transaction by its ID, and the ID
  commits to the amount.
- **The witnesses, the compute budgets and the storage mass
  commitment.** None of them moves value
  (`fields_outside_the_message_are_documented_not_protected`). The
  library takes `m` before any of the three is in the transaction, and
  the assembled transaction has the same `m`
  (`the_signing_hash_is_the_same_after_budgets_and_storage_mass_are_committed`
  in [tests/spend.rs](../tests/spend.rs)).

### A signed transaction cannot be changed

The message holds `m`, and the helper signature ties `m` to the
engine's signing hash of the transaction the controller is spent in.
The script pins no field of the transaction itself: the hash covers
them.

[tests/adversarial.rs](../tests/adversarial.rs) takes a validly signed
payment, changes one thing, and checks that the one-time-signature
sigscheme refuses. Where the account has a rule of its own against the
change, the test asserts on that input as well. Where the owner's key
signs the changed layout itself, the test says what still refuses then.

| Property | Tests |
| --- | --- |
| The payee, the change and every amount are fixed, the values of the two successors included. The account and the controller each refuse to hold more or less, also when the owner's key signs the shifted values. | `the_payee_cannot_be_changed`, `the_change_cannot_be_sent_elsewhere`, `amounts_cannot_be_changed` |
| No output is added, removed or reordered. No coin is swapped, added or removed. | `outputs_cannot_be_added_removed_or_reordered`, `coins_cannot_be_swapped_added_or_removed` |
| Nobody who holds a signed spend changes the account's successor, and with it the controller the account names. Another account witness beside the signed spend is refused by the account. With the successor changed to match, the controller refuses. Only a signature of the key changes it: see [The key chain decides everything the account does](#the-key-chain-decides-everything-the-account-does). | `only_the_key_changes_the_accounts_successor` |
| The controller's successor and its next guard are fixed, and so is where it stands. | `the_controllers_successor_cannot_be_changed`, `the_controllers_successor_stands_where_the_key_signed_it` |
| Lock time, sequences, payload, gas, subnetwork and version are fixed. A payment signed with a lock time carries it. | `transaction_metadata_cannot_be_changed`, `a_lock_time_is_signed_and_carried` in [tests/spend.rs](../tests/spend.rs) |
| A changed transaction is refused however its witness is rewritten. With the owner's witness, the check against the engine's hash refuses. With a fresh helper signature beside the signed `m`, the check against `m` refuses. With the new hash as `m` and a helper signature over it, both helper checks pass and the one-time signature refuses. | `a_redirected_payee_with_the_original_witness_is_refused_by_the_check_against_the_engine`, `a_fresh_helper_signature_with_the_signed_m_is_refused`, `a_fresh_helper_signature_with_the_new_hash_as_m_is_refused_by_the_one_time_signature` |
| A helper signature by another key is refused. So is one of 63 or 65 bytes, or none: the compiled script checks the length of the argument before either check. A helper signature over the hash under hash type "none", which leaves the outputs out, is refused, with or without a type byte of the witness's own. | `a_helper_signature_by_another_key_is_refused`, `a_helper_signature_of_another_length_is_refused`, `a_witness_cannot_choose_a_weaker_hash_type` |
| A covenant binding cannot be added to a signed output or taken from one. The account and the controller each refuse a second output under their own ID, also when the owner's key signs it. | `covenant_bindings_cannot_be_added_or_removed` |
| Only the chain's next key signs. An altered proof or salt is refused, and the chain values a signature reveals do not serve another salt. | `a_signature_needs_the_chains_next_key`, `an_altered_proof_or_salt_is_refused`, `a_reground_salt_cannot_reuse_the_revealed_chain_values` |
| Nothing of the account leaves without the account. With the account left out, or with an ordinary coin in its place, the coins refuse, whatever the owner's key signs. With an ordinary coin where its witness says the account stands, the controller refuses as well. | `the_account_cannot_be_left_out`, `an_ordinary_coin_cannot_stand_in_for_the_account` |
| A coin follows only its own account, even in a transaction the owner signed. | `a_coin_at_an_address_follows_only_its_own_account_even_when_the_owner_signs` |

`the_transaction_the_owner_signed_passes` ties the hand-built
transaction these tests bend to the one the library assembles: the same
message, the same witnesses, the same outputs. Every change these tests
make is also tried with a fresh helper signature, with the signed `m`
and with the new hash, and each is refused all the same.

`fields_outside_the_message_are_documented_not_protected` records what
the signing hash does *not* cover: an input's compute budget and the
transaction's storage-mass commitment. Neither moves value.
`the_hash_leaves_out_the_amounts_of_the_other_inputs` records the
third: see [What the signing hash covers](#what-the-signing-hash-covers).

### Nothing can be appended

The witness holds the next guard, the signature, `m` and the helper
signature. It holds no count of what was signed. The signing hash
covers as many inputs and outputs as the transaction has, so a
transaction has no part after the signed part. An input or an output
that somebody adds changes the hash, and with it the `m` the signature
would have to be over.

| Property | Tests |
| --- | --- |
| A key-locked coin appended by a stranger is refused, with or without an output that takes it back. So is an output paid out of the fee. | `nothing_can_be_appended_to_the_signed_transaction` in [tests/adversarial.rs](../tests/adversarial.rs) |
| In a spend of 17 inputs and 9 outputs, a token input or a token output that the signature left out does not ride along. | `a_spend_with_tokens_has_no_bound` in [tests/tokens.rs](../tests/tokens.rs) |
| A token of the account appended to a signed spend is refused. | `no_token_rides_along_unsigned` in [tests/tokens.rs](../tests/tokens.rs) |
| Nobody raises the fee of a signed transaction. A coin added by somebody else makes another transaction. The same payment with a higher fee is another message, and a bound key signs one. | `a_spend_pays_its_own_fee_and_nobody_raises_it_afterwards` in [tests/wallet_journal.rs](../tests/wallet_journal.rs) |

So nobody but the owner pays the fee of a spend, and nobody raises it.
kaspa-ots-chain lets somebody else pay the fee of a signed payment.
This controller does not.

### A signature is for one transaction

The message names the controller that signs, the covenant ID at input
0, the guard the key opens and the guard the controller holds
afterwards. The signing hash covers the outpoint of every input, those
of the account and of the one-time-signature sigscheme included.

[tests/replay.rs](../tests/replay.rs).

| Property | Tests |
| --- | --- |
| A signature is useless once the guard has moved. | `a_signature_is_useless_after_the_guard_moves` |
| It does not serve another one-time-signature sigscheme that holds the same guard. The key itself fits both guards: only the journal keeps it from signing for both. | `a_signature_cannot_be_used_on_another_controller_with_the_same_guard`, `the_controller_id_alone_separates_otherwise_identical_transactions` |
| It does not serve another account that names the same one-time-signature sigscheme. | `a_signature_cannot_be_used_for_another_account_that_names_the_same_controller`, `the_account_id_alone_separates_otherwise_identical_transactions` |
| It names the outputs it spends, not only the guard. | `a_signature_names_the_outputs_it_spends_and_not_only_the_guard` |
| The guard must move, and never to zero. | `the_guard_must_move` |
| The last key installs the head it signs and no other. An earlier key installs only its chain's next guard. Keys sign in chain order. | `the_last_key_installs_the_head_it_signs_and_no_other`, `a_key_before_the_last_installs_only_its_chains_next_guard`, `keys_sign_in_chain_order` |

Behind a recovery policy a signature does not serve another
account whose own recovery policy names the same key chain
either. That is shown in the other package:
`a_signature_for_one_account_is_not_good_for_another_behind_the_same_key_chain`
in its
[`tests/signed_paths.rs`](../../policy-recovery/tests/signed_paths.rs).

### The key chain decides everything the account does

The script has no rule about the account's successor beyond signing it. The account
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
| The owner's key signs a spend in which the account comes back naming another one-time-signature sigscheme. Every input passes, and the account ID stays. Afterwards the library of the old chain refuses to sign for the account, the account's script refuses such a transaction built by hand, and the new controller signs. The library points an account neither at zero, which the account's script refuses as well, nor at the account's own ID, which the account's script takes and which would freeze the account. | `the_key_points_the_account_at_another_controller` in [tests/spend.rs](../tests/spend.rs), `only_the_key_changes_the_accounts_successor` in [tests/adversarial.rs](../tests/adversarial.rs), demo step 9 |
| The journal signs such a move like any other spend and binds its key to it. Afterwards it refuses to sign for the account it gave away, and uses no key for that. | `a_key_of_the_chain_can_move_the_account` in [tests/wallet_journal.rs](../tests/wallet_journal.rs) |
| The tokens that name the account go with it. After the move the old chain does not move them, and the new controller does. | `tokens_follow_the_account_wherever_the_key_moves_it` in [tests/tokens.rs](../tests/tokens.rs) |
| A stopped chain is the end of such an account. The transaction that would repair it is built in full: a controller on a fresh key chain stands right after the account and signs for the account to name it. The account refuses, and no other input does. | `a_stuck_chain_stays_stuck` in [tests/wallet_journal.rs](../tests/wallet_journal.rs) |

Behind a recovery policy this is different, and the other
package shows it with real keys in its
[`tests/signed_paths.rs`](../../policy-recovery/tests/signed_paths.rs).
The key chain that spends cannot move the account
(`the_key_chain_that_spends_cannot_move_the_account`). A second key
chain named for recovery replaces a stopped one
(`a_second_key_chain_named_for_recovery_repairs_a_stopped_account`).
That second key chain is a master key: it also pays out what the
account holds (`the_key_chain_named_for_recovery_is_a_master_key`).

### Where the controller stands

The script fixes no input index and no output index. Its successor is
the one output bound to its input, wherever the key signed it
([contracts/sigscheme.ag](../contracts/sigscheme.ag)). Its
witness says where the account stands, and it signs the account ID it
reads there. What a reader finds at an input is therefore not by
position the controller of some account. The account's own state says
which controller it names, and the account's own script asks for that
one at the input right after its own.

| Consequence | Who gains or loses | Tests |
| --- | --- | --- |
| Beside its account the controller stands right after it, by the account's rule and not by this script's. The two exchanged, or either of them behind a coin, is refused. When the owner's key signs the controller at input 2 with its successor at output 2, the controller and both coins pass, and the account alone refuses. | Nobody gains. The rule that keeps the two side by side is the framework's. | `the_account_and_its_controller_stand_together` in [tests/adversarial.rs](../tests/adversarial.rs) |
| The witness says at which input the account stands. With the account at input 1 behind a coin, the signature holds it there: the same signature with the witness pointing at the coin, at the coin, at the controller itself or past the last input is refused by the controller, and only by it. At minus one the engine stops the controller's script. The key may sign for the controller's own input as the account: then the account ID in the message is the controller's own, and the account right before the controller still asks for it and passes. | Nobody gains. What is signed is what the script reads, and every signature covers the whole transaction. | `the_witness_says_where_the_account_stands_and_the_signature_holds_it_there` in [tests/layouts.rs](../tests/layouts.rs) |
| Two accounts, each right before a controller of its own, pay in one transaction. Each signature is needed. A witness of either controller that points at the other account fails the signature, unless that key signed for the other account. | Nobody gains: each key chain signs the whole transaction, and each account moves only beside its own controller. | `two_accounts_with_controllers_of_their_own_pay_in_one_transaction` in [tests/layouts.rs](../tests/layouts.rs) |
| Two accounts that name one controller never act in one transaction. In every one of 120 orders of their inputs, at least one of the two accounts refuses, and kaa-account's `Account::check_paired` refuses the two accounts before it looks at the order. | Nobody gains. One signature acts for one account. | `two_accounts_that_name_one_controller_never_act_in_one_transaction` in [tests/layouts.rs](../tests/layouts.rs) |
| The library refuses a witness index that does not point at the account it acts for, before anything is signed (`Account::check_input`): the coin in front of the account, the controller itself, the coin and past the last input. With two accounts, each index points at its own account. `Spend::message` runs the check on every spend, beside `Account::check_paired`. | Nobody gains: the script refuses each of these too, so the check gives a reason before a key is used. | `the_library_refuses_a_witness_index_that_does_not_point_at_the_account` in [tests/layouts.rs](../tests/layouts.rs) |
| The successor stands where the key signed it. Moved behind the payee or the change after signing, it is refused. When the owner's key signs it behind the payee, every input passes and the library finds it there. An earlier version required it at the output with the controller's index. | Nobody gains: the signature covers where every output stands. Wallets find the successor by its binding to the controller's input. | `the_controllers_successor_stands_where_the_key_signed_it` in [tests/adversarial.rs](../tests/adversarial.rs) |
| Two one-time-signature sigschemes can stand in one transaction: the one the account names right after it and a second one behind that. Each signs the signing hash of its own input under its own ID, and every input passes the shipped script. With the two exchanged the account refuses. | Nobody gains. Each signature covers the whole transaction, so the second adds nothing and takes nothing, and it decides nothing for the account. The owner of the second chain loses one key. | `a_second_controller_may_sign_along` in [tests/necessity.rs](../tests/necessity.rs) |
| The controller can stand at input 0 with no account in the transaction. With its witness pointing at input 0, its key then signs with the controller's own ID where the account ID stands, because the message names the covenant ID of whatever that input carries. The controller's script passes. The coins in the same transaction refuse: no input carries their account's ID. | Nobody gains: nothing of an account moves that way. The owner of the chain loses one key. The library's `Spend` does not build such a transaction. | `the_account_cannot_be_left_out` in [tests/adversarial.rs](../tests/adversarial.rs) |
| A controller that the account does not name is refused by the account, not by this script. Its own signature is good and its own script passes. | Nobody gains: a key chain the account does not name moves nothing of the account. The protection is the framework's rule that the account is spent only beside the controller it names. | `the_controller_id_alone_separates_otherwise_identical_transactions` in [tests/replay.rs](../tests/replay.rs), `a_signature_is_for_one_controller_by_more_than_the_field` in [tests/necessity.rs](../tests/necessity.rs), `tokens_follow_the_account_wherever_the_key_moves_it` in [tests/tokens.rs](../tests/tokens.rs), `a_stuck_chain_stays_stuck` in [tests/wallet_journal.rs](../tests/wallet_journal.rs) |
| The controller signs for whatever account stands at the input its witness names. A second account that names the same controller passes beside it when the owner's key signs that. The first account's coins refuse. | Nobody gains. Coins follow only their own account. | `a_coin_at_an_address_follows_only_its_own_account_even_when_the_owner_signs` in [tests/adversarial.rs](../tests/adversarial.rs) |

The test with the controller at input 0 runs two transactions. In the
first the controller passes and the two coins beside it refuse. The
second holds the controller and an ordinary coin that pays the fee, and
every input passes: a whole transaction with no account in it, which
uses up a key and moves nothing of any account.

The same holds for two outputs opened under one covenant ID. The engine
accepts such an opening. The script fixes no input, so both can stand
in one transaction, and each comes back as the output bound to its input.
One signature does not spend both: `m` is the signing hash of one
input, and the other input has another. A second message under the
same key spends the other as well. With the two successors admitted
crosswise, and each input signed for that, both pass: each successor is
the output bound to its input, wherever it stands. With both bound to
the first input, both refuse: that input authorizes two outputs and
the other none. Nothing is gained by it, and the library opens
and accepts one output only: `Ots::verify_genesis` refuses
the opening (`the_controller_genesis_is_one_output_of_this_script` in
[tests/spend.rs](../tests/spend.rs)).

### Behind a policy

Other controllers can stand between the account and this one. The
account names the first, each names the next, and the last names this
controller. Such a controller is a policy: it holds no key, checks no
signature and asks for the output it names among the inputs. This
controller then stands one input further back for each policy, and so
does everything behind it.

This package ships no policy, and its library knows none. A spend
takes policies as a path: for each one its output, the script that spends
it, the script of its successor, and what the policy's crate says it asks
for and names, made by whoever wrote the policy.
[tests/path.rs](../tests/path.rs) uses the fixture in
[tests/contracts/pass.ag](../tests/contracts/pass.ag), which names one
output, asks for it among the inputs and comes back as it is. Its policy
says so. It has no rule about the account. It is not a shipped type.

| Property | Tests |
| --- | --- |
| The controller signs from behind one policy and from behind two. Each of the account, the policies and the controller comes back as the output bound to its input, in the builder's order at the output with the index of its input. The policy's witness holds no signature. The next key signs from behind the same policy. | `the_controller_signs_from_behind_a_policy_it_does_not_know`, `the_controller_signs_from_behind_two_policies` |
| The signature covers every policy. A policy's successor with another script or another value, or another output of the policy's script in the policy's place, is refused by the controller that signs. It does not rely on the policy's own rules for that. | `the_signature_covers_every_policy` |
| A token of the account moves from behind a policy. | `a_token_moves_from_behind_a_policy` |

What the key chain can do to an account behind a policy is what the
policy's script allows. The fixture has no rule about the account, so it
would allow whatever the key signs. No test here moves an account from
behind it. A recovery policy on its spend path returns the
account as it was: see
[kaa-policy-recovery](../../policy-recovery/docs/security.md).

### What the library can and cannot check about a path

The library checks what it can see before it signs. The account names
the first policy of the path, or the controller that signs when the path
is empty. Every policy carries the covenant ID it claims. No controller
stands in the transaction twice. The coins and the tokens are the
account's.

The library does not know a policy's type. It reads what the policy's
crate says of it: the controller its script asks for among the inputs
(`Policy::asks_for`) and the covenant IDs its successor names
(`Policy::names`). It follows each policy to the one it asks for, and
refuses a policy that asks for a controller the spend does not hold,
before anything is signed. A policy that does not say what it asks for is
no error to `Spend::check` or `Spend::message`. Its own script refuses
the transaction.

So it matters which function signs:

- `Wallet::authorize` signs in memory, runs every input in the script
  engine and only then binds the key. A path that does not lead to this
  controller costs no key.
- `Spend::message` and `Wallet::sign` run every check of the library and
  no script. A key that `Wallet::sign` binds to a transaction a policy
  refuses is used up. `Wallet::sign` takes a spend, not a message, so
  the journal signs nothing the library has not checked.
- `Spend::assemble` refuses to build such a transaction, because it
  runs what it builds.

Nobody takes anything in any of these cases. The owner who signs
without running the transaction loses one key of the chain.

A policy's script passes wherever the output it names is among the
inputs, whether or not the account leads to it. That is a second thing
the library cannot see, and here every script passes. Take a key chain
that one controller names for spending and another account's
controller names for recovery. A plan pays from the first account and
carries the second controller as a further policy, on its recovery path,
coming back with other names. The engine accepts it. The journal would
have signed a payment that also replaced the names of somebody else's
controller. A review during this work found that, and the library now
refuses it by what it can read: a policy that comes back
under another script than it has is refused unless the spend says
`repair: true`. Said to be a repair, the plan is refused as well: the
second controller is on no way from an account of the spend to the
signing controller. The library signs it only when the caller names the
second account too (`Spend::beside`).

| Property | Test |
| --- | --- |
| A spend that does not say it is a repair changes no policy. The refusal names the reason and binds no key. | `the_library_refuses_what_it_can_see_is_wrong_with_a_path` in [tests/path.rs](../tests/path.rs), with a fixture policy |
| The plan above is refused as a payment and binds no key. Said to be a repair, it is refused as a policy on no account's way to the signing controller, and binds no key. With the second account named as well, it is signed, and the second account stands behind other names. | `a_payment_repairs_nothing_on_the_side` in the other package's [`tests/signed_paths.rs`](../../policy-recovery/tests/signed_paths.rs) |

What this does not give: with `repair: true` the library signs for
every changed policy of the path that leads from an account of the spend
to the signing controller, whichever of those accounts it belongs to. The
flag says that a change is meant. It does not say which. A wallet that
lets a key sign a repair has to read each changed policy and show it.

| Property | Tests |
| --- | --- |
| The library refuses a spend with no path although the account names a policy, a path that starts with a controller the account does not name, the same controller twice, a policy whose output is not of the covenant it claims, and a path in front of a controller the account names itself. With two policies exchanged it refuses as well. | `the_library_refuses_what_it_can_see_is_wrong_with_a_path`, `the_controller_signs_from_behind_two_policies` in [tests/path.rs](../tests/path.rs) |
| A policy that says it holds the input before it (`Policy::holds_input_before`, as the spend path of a recovery policy says) is refused right after an account that moves. The same plan without the flag is signed and passes, because the fixture asks nothing. In a repair the library puts such a policy at input 0, where nothing is asked, and signs. | `the_library_refuses_a_policy_that_holds_the_input_before_it_behind_an_input_that_changes` in [tests/path.rs](../tests/path.rs) |
| The account names a policy that names a stranger's controller. The policy says what it asks for, and `Spend::message` refuses: the stranger's controller is not in the spend. The same policy handed over without saying it: `Spend::message` has no objection, `Wallet::authorize` refuses, and the key stays free. A copy of the journal signs that spend through `Wallet::sign` all the same. `Spend::assemble` then refuses to build the transaction, and built by hand the policy is the one input that refuses. Behind a policy that names this controller the journal signs. | `the_journal_runs_a_path_before_it_binds_a_key` in [tests/path.rs](../tests/path.rs) |
| Without any path: the library signs only where the account names the controller and each of the two is the live output it claims to be. A controller on the journal's own chain that the account does not name, and an account that names another controller, leave the key free. | `a_spend_that_cannot_be_valid_leaves_the_key_free` in [tests/wallet_journal.rs](../tests/wallet_journal.rs) |

The same with a real policy is shown in the other package:
`a_policy_is_made_only_of_a_controller_that_is_what_it_says` and
`the_journal_runs_the_whole_path_before_it_binds_a_key` in its
[`tests/signed_paths.rs`](../../policy-recovery/tests/signed_paths.rs).

### What the library refuses

The library refuses every mistake it can detect from what it is handed,
before a key signs. The scripts refuse many of the same transactions,
and the library gives a reason first. Some they take, such as an output
nobody can spend or an account pointed at itself, and there the library
is the only check. Most of the checks are kaa-account's spend builder,
which the three signing libraries share. Its full list is in
[crates/account/docs/security.md](../../account/docs/security.md#properties-established).
This controller adds its own through `SigScheme::check_spend`: the guard
moves on and is not zero, and no token input or kept token output is
open to borrowed receive. The journal signs nothing but a spend that
passed all of it.

| The library refuses | Tests |
| --- | --- |
| A spend whose account or signing controller is not the live output it claims, whose account does not name the first policy or the controller, a policy without its covenant ID, a controller twice, and a coin that is not the account's. | `the_library_refuses_what_it_can_see_is_wrong_with_a_path` in [tests/path.rs](../tests/path.rs), `a_spend_that_cannot_be_valid_leaves_the_key_free` in [tests/wallet_journal.rs](../tests/wallet_journal.rs) |
| A policy that comes back changed, in a spend that does not say it is a repair. | `the_library_refuses_what_it_can_see_is_wrong_with_a_path` in [tests/path.rs](../tests/path.rs), and `a_payment_repairs_nothing_on_the_side` in the other package's [`tests/signed_paths.rs`](../../policy-recovery/tests/signed_paths.rs) |
| A policy that asks for a controller the spend does not hold. | `the_journal_runs_a_path_before_it_binds_a_key` in [tests/path.rs](../tests/path.rs) |
| A policy that holds the input before it behind an input that changes. | `the_library_refuses_a_policy_that_holds_the_input_before_it_behind_an_input_that_changes` in [tests/path.rs](../tests/path.rs) |
| A witness index that does not point at the account, and two accounts that name one controller. | `the_library_refuses_a_witness_index_that_does_not_point_at_the_account`, `two_accounts_that_name_one_controller_never_act_in_one_transaction` in [tests/layouts.rs](../tests/layouts.rs) |
| An account pointed at zero or at its own ID. | `the_key_points_the_account_at_another_controller` in [tests/spend.rs](../tests/spend.rs) |
| An output of the caller's that pays to a script no transaction can spend: one that starts with OP_RETURN, one that does not parse, or the receive script of account ID zero. Each passes the scripts. And an output of the caller's that continues the lineage of the account or of the signing controller, whose successors the library makes itself. | `the_library_pays_no_output_that_nobody_can_spend_and_makes_every_successor_itself` in [tests/spend.rs](../tests/spend.rs) |
| A guard that stays in place or becomes zero. | `the_guard_must_move` in [tests/replay.rs](../tests/replay.rs) |
| A token input or a kept token output open to borrowed receive. | `a_top_up_voids_a_signature_over_an_open_token_output` in [tests/tokens.rs](../tests/tokens.rs) |
| A transfer the token's own rules refuse, with the reason first. | `the_token_keeps_its_own_rules` in [tests/tokens.rs](../tests/tokens.rs) |

### Tokens move only as signed

The script has no rule for tokens. The signing hash covers every input
and every output, each output with its covenant binding, and the
transaction holds nothing else.

[tests/tokens.rs](../tests/tokens.rs). The token is the KCC-20 reference
implementation's public-mint program, compiled from its checkout and
taken only if the result is the published program. Its own script runs
in every test.

| Property | Tests |
| --- | --- |
| Tokens reach the account by an ordinary KCC-20 transfer to its account ID or to its address. None of the account's keys signs. | `tokens_reach_an_account_without_its_keys` |
| One signature moves KAS and tokens together: by account ID, at the address, several outputs merged, two tokens in one spend. | `tokens_held_by_covenant_id_move_beside_the_account`, `one_signature_moves_kas_and_tokens`, `several_token_outputs_merge_under_one_signature`, `two_tokens_move_in_one_spend` |
| Where the tokens go is signed. Another owner, another split, changed borrow fields, one sompi moved, a binding removed: each is refused by the one-time-signature sigscheme, also where the token itself accepts it. | `where_the_tokens_go_is_signed` |
| No token rides along unsigned. A token of the account added to a signed payment is refused by the one-time-signature sigscheme while every other input passes. | `no_token_rides_along_unsigned` |
| Tokens follow the account. A fresh chain installed by the last key moves them. A controller the account does not name does not: the library refuses, and built by hand the account refuses. The key that signs for the account can hand it, with the tokens that name it, to another controller. | `tokens_follow_the_account_wherever_the_key_moves_it` |
| The token keeps its own rules. Where the library is wrong about them, the token's script decides and the journal binds no key. | `the_token_keeps_its_own_rules` |
| Tokens at the address move only beside a coin at the account's address. Any KAS paid to the address by anybody is enough. | `tokens_at_the_address_need_a_coin_there_and_any_deposit_will_do` |
| A top-up by a stranger voids a signature over a token output open to borrowed receive. The library does not sign for one. | `a_top_up_voids_a_signature_over_an_open_token_output` |
| The journal binds one key to one spend with its transfers. | `the_journal_signs_a_spend_with_tokens_once` |
| A spend with tokens has no bound either: 12 coins and 3 token inputs to 4 payees and 3 token outputs pass, and a token input or output the signature left out is refused. | `a_spend_with_tokens_has_no_bound` |

A signature fixes the covenant binding of every output: the covenant ID
and the input that admits the output. A binding rewritten to name
another token input is refused by the controller, and by the token,
because the input that leads a transfer counts the outputs it admits
itself (`which_token_input_admits_the_outputs_is_signed_and_the_tokens_rule`).

A token moves from behind the fixture policy
(`a_token_moves_from_behind_a_policy` in
[tests/path.rs](../tests/path.rs)). No test moves tokens behind a
recovery policy or in a repair, here or in the other package.

### There is no bound

The script reads no input and no output by index but its own successor,
and the signing hash covers however many there are. So a signature has
no bound on the inputs and outputs it covers: the mass limits of a
transaction bound it.

[tests/bounds.rs](../tests/bounds.rs).

| Property | Tests |
| --- | --- |
| A spend of 30 coins, 32 inputs, passes under committed budgets and the relay fee floor. So does a spend of 12 payees, 14 outputs. The script this one replaced signed at most 16 inputs and 8 outputs. | `a_spend_of_more_than_sixteen_inputs_passes`, `a_spend_of_more_than_eight_outputs_passes` |
| The controller runs about the same script units however large the spend. | `the_controller_runs_about_the_same_units_however_large_the_spend` |
| The smallest spend is the account and its controller with their two successors: 2 inputs and 2 outputs. The scripts accept it. It pays no fee, and `Spend::prove` refuses it. | `the_smallest_spend_is_the_account_and_its_controller` in [tests/spend.rs](../tests/spend.rs) |

### The script is what the documents say

[tests/generated.rs](../tests/generated.rs).

| Property | Tests |
| --- | --- |
| The checked-in Silverscript is what the pinned compiler produces, and nothing else lives beside it. | `checked_in_silverscript_is_current` |
| The app holds one actor with one entry, `authorize(previous, salt, proof, m, helper)`. | `the_app_holds_one_actor_with_one_entry` |
| The script has no bound. Its two loops are the verifier's, over the 64 chain values of the proof, with fixed bounds. It spells the helper key once, and that key is the public key of the private key 1, which the library signs with. | `the_script_has_no_bound_and_holds_the_public_helper_key` |
| The compiled script holds one `OpCheckSig`, handed the helper with the type byte 0x01 appended, and one `OpCheckSigFromStack`, each followed by `OpVerify`. The helper key is pushed once. The length of the helper is checked on entry, before either check. | `the_compiler_emits_one_check_against_the_engine_and_one_against_the_stack` |
| The verifier is a file of this package, `ots.ag`, which `sigscheme.ag` imports. `sigscheme.ag` defines no function, and `ots.ag` holds nothing but functions. | `the_verifier_is_imported_from_its_own_file` |
| Every tag of the package is a private one-byte constant of `src/ots.rs`, no two alike, spelled once, in the Rust function that makes its hash. The three hashes the script computes have the same byte, spelled once, in the function of `ots.ag` for that hash. `sigscheme.ag` writes each out as the body of that function with its own arguments, and hashes nothing else. | `every_tag_is_one_private_byte_spelled_in_its_two_functions_and_in_the_packages_script` in [tests/tags.rs](../tests/tags.rs) |
| The Argent function of each of those three hashes, and the script's own expression of each, give the bytes of its Rust function: the digest a key signs, a guard over a successor and over zero, and the public key recovered from a signature. Each refuses other bytes. | `each_tagged_hash_gives_the_same_bytes_in_rust_in_its_argent_function_and_in_the_script` in [tests/tags.rs](../tests/tags.rs) |
| The script has the recorded size: 6,533 bytes. | `the_script_size_is_the_recorded_one` |

## Each rule is necessary

A test of this kind compiles a copy of the script with one rule removed
and builds one concrete transaction. The shipped script must refuse it,
and the weakened copy must accept every input of it. If the copy still
refused, the rule would be redundant, or the transaction would be
failing for an unrelated reason and showing nothing.

[tests/necessity.rs](../tests/necessity.rs), over
[contracts/sigscheme.ag](../contracts/sigscheme.ag). In every
case the account names the controller directly: the account at input 0
stands there as it is shipped, and the controller stands right after it
at input 1. Two cases
differ and say so. One has no account in its transaction. The other
cuts a rule of the account as well.
`the_test_message_is_the_shipped_message` ties the test's own message
builder to the library's.

The rules of a recovery policy are removed one by one in its own
package: see
[its `docs/security.md`](../../policy-recovery/docs/security.md).

| Rule removed | What then gets through | Test |
| --- | --- | --- |
| The guard a signature installs is not zero | The last key of a chain installs a zero guard, which no key opens. Nothing signs for the account again. An account that names this controller directly is then frozen with everything it holds. | `a_zero_guard_cannot_be_installed` |
| The guard a signature installs is not the guard it opened | The last key of a chain leaves its guard in place and signs a second transaction on chain. | `a_guard_left_in_place_lets_its_key_sign_twice` |
| The input the witness names for the account carries a covenant ID | A key signs with an ordinary coin at input 0, where its witness points. The key is used up, and nothing of an account moves. | `a_controller_acts_for_an_account_in_front_of_it` |
| The link rule: the key that signs is the one the guard commits to | A stranger's key signs, pays itself and installs its own chain. | `the_one_time_key_must_open_the_guard`, `each_branch_of_the_link_rule_admits_one_kind_of_key` |
| The successor holds the value the controller held | The fee is taken out of the controller's own value. | `the_controller_keeps_its_reserve` |
| The check of the helper signature against the engine's signing hash | Somebody with no key sends the payee's output elsewhere and keeps the owner's witness. `m` is then whatever the witness says. | `without_the_check_against_the_engine_a_redirected_payee_passes` |
| The check of the helper signature against `m` | The same, with a helper signature made afresh over the changed transaction beside the `m` the owner signed. | `without_the_check_against_m_a_fresh_helper_signature_with_the_signed_m_passes` |
| `m` in the message | The one-time signature says nothing about the transaction. Whoever holds it builds another transaction, puts its hash and a helper signature in the witness, and pays itself. | `the_signing_hash_in_the_message_ties_the_signature_to_the_transaction` |

One more case cuts the check of the one-time signature as a whole, the
digest, the key it recovers and the link rule: with the new hash as `m`
and a fresh helper signature over it, both helper checks pass, and that
check alone refuses
(`a_fresh_helper_signature_with_the_new_hash_passes_both_helper_checks`).

No rule says at which input the controller stands, so no case removes
one. `a_second_controller_may_sign_along` builds the transaction such a
rule would refuse, against the shipped script with nothing cut: see
[Where the controller stands](#where-the-controller-stands).

Rules for which no transaction was found, and what covers for each:

| Rule | Why nothing gets through without it | Test |
| --- | --- | --- |
| The controller's own input carries a covenant ID | The entry returns a successor, and the engine counts none for an input outside every covenant. | `a_copy_outside_every_covenant_cannot_be_spent_anyway` |
| The controller's own ID in the message | The signing hash covers its outpoint and its successor's covenant ID. And the account names one controller and refuses any other right after it. The field, the hash in the message or that rule would each do alone. With all three gone, a signature passes with another one-time-signature sigscheme that holds the same guard. That one copy cuts a rule of the account too. | `a_signature_is_for_one_controller_by_more_than_the_field` |
| The account ID in the message | The signing hash covers the outpoint of the account's input and its successor's covenant ID. Either the field or the hash in the message would do alone. With both gone, a signature for one account pays from another that names the same controller. | `a_signature_is_for_one_account_twice_over` |
| The guard in the message | The signing hash covers the controller's outpoint and the script it spends, which holds the guard. Only a fabricated twin with the same outpoint and another guard shows what the field would be for. | `the_guard_in_the_message_is_covered_by_the_signing_hash` |
| The guard the controller holds afterwards, in the message | The successor's script holds it, and the signing hash covers the successor like every output. With the hash out of the message too, whoever sees the signature installs its own chain. | `the_successor_guard_is_covered_by_the_signed_output` |
| The spend tag in the digest a key signs | It keeps that digest apart from the other hashes of this package: a guard, the public key, a chain step. Cut out, it lets nothing through that could be built here, and a signature over the digest of one format does not pass the script of the other. | `the_tag_separates_domains_and_nothing_else` |

These are kept on purpose. The four message fields make the message say
what it authorizes without reference to a transaction, and the hash in
the message is something a signer cannot read. A variant that signed
less than the whole transaction would need them.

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
a spend from behind policies
(`the_journal_runs_a_path_before_it_binds_a_key` in
[tests/path.rs](../tests/path.rs)). A repair with the account in it is
such a spend, with a recovery policy's recovery policy in the
path and `repair: true`. The other package shows it:
`the_journal_assembles_a_repair_like_a_payment` in its
[`tests/signed_paths.rs`](../../policy-recovery/tests/signed_paths.rs).

`Wallet::sign` binds the key before any script has run. It takes a
spend, as `Wallet::authorize` does, and runs every check of the library
first, so the journal signs no bare message: a message carries the
signing hash of a transaction the journal cannot see, which could hold
an account the caller did not name. A transaction without an account is
therefore not signed through the journal at all
([open-questions.md](open-questions.md), question 4).

## The one-time signature

The signature, its verifier, the key chain and its link rule are a copy
of kaspa-ots-chain's at commit `1ceab42`
([src/ots.rs](../src/ots.rs), [contracts/ots.ag](../contracts/ots.ag)).
When the copy was made, with kaspa-ots-chain's tags still in it, it
reproduced that project's published test vector for the profile it
calls KOC2 byte for byte, and the compiled script was byte for byte the
one that imported that project's file. That was checked once, as the
commit that made the copy records (`d1d7f6a`). No test here compares
with kaspa-ots-chain.

What differs is the tags ([protocol.md](protocol.md#tags)). Each string
tag is a byte of this package's own, and what a key signs carries one
tag, `SPEND || salt || message`, where kaspa-ots-chain's digest tag and
this controller's message tag stood. The fields of the message and
their order are unchanged. Every other hash, the chain steps, the
parameters (64 chains, chain end 15, digit sum 480, a 32-byte salt and
a 2,048-byte proof) and the order of each hash's inputs are
kaspa-ots-chain's.

That project's `docs/cryptography.md` argues that a forgery under one
honestly generated key, after at most one signature, yields one of
three things: a distinguisher for keyed BLAKE3 under the seed, a BLAKE3
collision, or a preimage of a chain step at one of the first fifteen
depths. The note says it was written and reviewed by AI models, and
that a human cryptographic review is pending. Its argument was written
for its own tags. It has not been redone for these, and nobody has
reviewed it for them. Read against this package's encoding, each step
uses a property the one-byte tags appear to keep. This is a reading,
not a proof:

- **Keyed derivation.** The note needs the chain starts and the nonce
  key, both keyed under the seed, to have different encodings. Here a
  start hashes `START || index`, two bytes, and the nonce key
  `NONCE || message`, with another first byte.
- **The guard and the public key.** The note turns two different
  openings of one guard, or two different lists of chain ends under one
  public key, into a collision. That needs only a fixed framing: here
  `LINK || previous || pk`, 65 bytes, and `KEY ||` 64 chain ends,
  2,049 bytes.
- **The digest.** The note turns two different messages with the same
  digits into a collision, because the tag is fixed and the salt is 32
  bytes. Both hold for `SPEND || salt || message`.
- **The chains.** Untagged in kaspa-ots-chain and here.

Not established:

- That the reduction holds for these tags and this message format. It
  is argued above and not proved.
- Anything the note leaves open: concrete security levels, many keys
  attacked at once, and keys derived from one master. The journal
  derives every seed from one master under
  `kaa-sigscheme-ots/v1/wallet/slot` ([wallet.md](wallet.md#file-layout)).
- Separation from the hashes of other packages. Tags are numbered by
  each package for itself: the masked Schnorr sigscheme also tags with
  the byte 0x01. Its one tagged hash takes 33 bytes, and none of this
  package's tagged hashes does. That is an observation about lengths,
  not a test.
- Separation from kaspa-ots-chain. The same seed gives another public
  key here than there. A seed used in both would still sign twice, and
  only a journal keeps a key to one message.

No claim of post-quantum security is made.

## Assumptions

- **The framework holds** as documented in kaa-account.
- **Every policy on a path holds** as its own documents say. An account
  that names this controller directly has none. For a recovery
  policy, see kaa-policy-recovery, and for the closed policy,
  kaa-policy-closed.
- **Every opening was verified**: the account's and the
  one-time-signature sigscheme's (`Account::verify_genesis` in
  kaa-account, `Ots::verify_genesis` here), and that of every
  policy and of every output a policy names. Nothing on chain checks what a
  named ID is the ID of. Each check also needs the transaction to have
  been accepted on the intended network, which the caller establishes.
- **The one-time signature is unforgeable for a key used once.** Its
  structure, parameters and verifier are a copy of kaspa-ots-chain's,
  with tags of this package's own. Neither was reviewed here, and the
  argument kaspa-ots-chain gives for its own tags has not been redone
  for these. See [The one-time signature](#the-one-time-signature).
- **BLAKE3** is collision and preimage resistant.
- **The BIP-340 challenge hash and the engine's signing hash are
  collision resistant**, and the pinned script engine computes the
  signing hash as `kaspa-consensus-core` 2.1.0 does. The binding step
  rests on both. See [The binding step](#the-binding-step).
- **One journal file, never restored, never copied**, on a filesystem
  that honors locks and durable writes.
- **The pinned script engine and compiler** behave as consensus and as
  the checked-in Silverscript show.
- **The wallet shows the owner what is signed.** The signature covers
  exactly the bytes in [protocol.md](protocol.md), and through `m` the
  transaction the wallet built. An owner misled about what that
  transaction does signs away whatever it does. That includes the
  controller the account names afterwards: a signature that names
  another one gives the account away.
- **The wallet knows the amount of every input.** The signing hash does
  not cover the amounts of the other inputs. A wallet told a wrong one
  pays another fee than it intends. See
  [What the signing hash covers](#what-the-signing-hash-covers).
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
  [`tests/signed_paths.rs`](../../policy-recovery/tests/signed_paths.rs)).
  That an output is spent once is the rule of the UTXO set. No script
  run shows which of the two confirms.
- **A recovery path.** An account that names this controller directly
  has none, and this package runs no recovery policy. What
  the two enforce together is tested in the other package and
  stated in
  [its `docs/security.md`](../../policy-recovery/docs/security.md).
  A controller that limits what a key chain may do does not exist
  there either, and none was reviewed. What was run for recovery
  there is a closed policy, a key chain, and a chain of levels. Each of
  the last two is a master key. Its tests with real keys run no repair
  without the account by a key chain that is itself named for recovery
  (the one that was run is that of a lower level, built by hand and
  signed with no journal). They neither pay out nor move the account
  through a lower level.
- **A real policy in this package.** The path is exercised here with
  a fixture that has no rule about the account.
- **Which policies a repair changes.** With `repair: true` the library
  signs for every changed policy on an account's way to the signing
  controller. It reads what a policy says its successor names
  (`Policy::names`) only to refuse a name of an account of the spend.
  Nothing here checks what the other names lead to.
- **Tokens behind a recovery policy or in a repair.**
- **The binding step.** That one helper signature passes both checks
  only if `m` is the engine's signing hash is an argument, written in
  [The binding step](#the-binding-step), and nobody has reviewed it.
- **The composition of the scripts.** It was tested with concrete
  transactions, not proven. That no other transaction gets through is
  not shown.
- **Any independent review** of the script, the journal or the reused
  signature construction.
- **Post-quantum security.** Not claimed. The script checks two
  elliptic-curve signatures, by a key whose secret is public, and they
  authorize nothing. The binding step that uses them rests on the
  collision resistance of a hash, not on a secret key. The framework's
  two scripts verify no signature. These are observations, not
  reviewed results.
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
| Script | 6,533 bytes. It travels in the witness of every transaction it signs: 8,757 bytes with the proof, the salt, the account's input, `m` and the helper signature. | bench |
| A payment of one coin to one payee with change | 9,544 bytes, compute mass 14,714, transient mass 38,176. 26 fit in an otherwise empty block, by mass alone. | bench |
| The one-time-signature sigscheme's script units | 376,605 in that payment, of which the two checks of the helper signature are about 200,000. Between 376,330 and 376,626 in every payment the benchmark measures, from 3 to 32 inputs and from 4 to 32 outputs. The count depends on the signature. | bench, `the_controller_runs_about_the_same_units_however_large_the_spend` |
| Inputs and outputs per signature | No bound in the script. A spend of 32 inputs and one of 14 outputs pass. The mass limits bound a transaction. | `a_spend_of_more_than_sixteen_inputs_passes`, `a_spend_of_more_than_eight_outputs_passes` |
| The same payment behind one recovery policy | 9,929 bytes with 4 inputs and 5 outputs: 385 bytes more. | `what_a_repair_costs` in the other package's [`tests/signed_chain.rs`](../../policy-recovery/tests/signed_chain.rs) |
| Small reserves | With 1 KAS in each of the two outputs a payment recreates, storage mass sets a relay fee floor of 7,796,600 sompi, and 6 such payments fill a block. | bench |
| One transaction at a time | A signature names the outpoints of the account and of the one-time-signature sigscheme. The next payment spends the two outputs this one creates. | `a_signature_names_the_outputs_it_spends_and_not_only_the_guard` in [tests/replay.rs](../tests/replay.rs) |
| One key per transaction | A transaction that never confirms has used up its key, and the chain stops. For an account that names this controller directly that is the end of the account. | reasoned, not tested on a node. `a_stuck_chain_stays_stuck` in [tests/wallet_journal.rs](../tests/wallet_journal.rs) shows what a stopped chain means |

## What this controller does not protect against

The list of limits is in [type.md](type.md#limits). In short, this
controller does not protect against:

- a stopped chain, which is the end of an account that names it
  directly;
- whoever holds the next key, who can pay everything out and point the
  account at another controller;
- a fee that turns out too low, or a signed input that disappears;
- a wallet told a wrong amount for an input other than the
  controller's, which the signature does not cover;
- a key bound to a transaction that was not run first and turns out
  invalid;
- a relying party that does not verify every opening;
- two signatures under one key if the journal's assumptions fail;
- tokens the library does not sign for.
