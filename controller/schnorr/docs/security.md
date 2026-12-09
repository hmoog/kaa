# Security properties

What was implemented, what the tests establish, on what assumptions,
what is not verified, and what the controller does not protect against.
Each claim names the test it rests on, with its file under
[`tests/`](../tests/README.md), or says that it is an argument.

Every transaction in the tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on (`kaspa-txscript` 2.2.0). That is not
acceptance by a node, and nothing here ran on a node or was submitted
to any network. Mempool policy, relay and reorganizations are not
exercised.

The framework's own properties (an asset leaves only beside its
account, the account is spent only beside the controller it names) are
established in [kaa-account](../../../account/docs/security.md). This
document is about the Schnorr controller. It is an endpoint: it names
nobody and decides by one signature check.

## What was implemented

| Part | Where | What it is |
| --- | --- | --- |
| The Schnorr controller | [contracts/schnorr_controller.ag](../contracts/schnorr_controller.ag) | One script of 143 bytes with one entry and three `require`s. Spent only under a BIP-340 signature by the key it holds over the engine's signing hash of its input, hash type "all". Its successor stands at the output with the same index, keeps its value and holds the key the witness names. |
| The library | [src/lib.rs](../src/lib.rs), [src/spend.rs](../src/spend.rs) | The compiled script, its output and opening, a deterministic signature by a key the caller holds, and what this controller adds to kaa-account's spend builder, which assembles a spend with a path of steps and token transfers. |
| Tests | [tests/](../tests/README.md) | 42 tests in nine files. |

Not implemented: a recovery path, any limit on what the key may sign,
and any record of which keys a controller held before.

## The claim

![One payment of an account that names the Schnorr controller: the account, the controller and an asset as inputs, the two successors, a payment and change as outputs, all covered by one signature.](images/payment.svg)

> A Schnorr controller accepts a transaction only under a BIP-340
> signature by the key it holds over the engine's signing hash of its
> own input with hash type "all": every input by its outpoint, every
> output by its value, its script and its covenant binding, and the
> transaction's lock time and other fields. Its successor stands at the
> output of its own index, keeps its value and holds the key that
> signature fixed.
>
> Where an account names it directly, an asset of the account leaves
> only as that key signed, and the account comes back as that key
> signed: as it was, or naming another controller.

What limits the claim:

- It rests on BIP-340 and on the engine's signing hash. Neither was
  reviewed here. The engine's hash leaves the amounts of the other
  inputs out: see [Assumptions](#assumptions).
- The key decides everything the account does. An account that names
  this controller directly has no recovery path and no second key. See
  [The key decides everything](#the-key-decides-everything).
- The key signs as often as its holder wants. Nothing in the script
  stops two signed transactions that spend the same outputs. Only one
  can confirm, by the rule of the UTXO set, which no test here exercises.
- The public key is public once it is used. The output script is a
  P2SH hash, but every spend shows the script with the key in its
  witness, and the spend that installs a key shows it as the next key.
  Whoever derives the secret key from a public key holds the controller
  while it holds that key. No claim of post-quantum security is made.
- It rests on openings that no script checks. See
  [Assumptions](#assumptions).

## Properties established

Unless a test says otherwise, the account names the controller
directly: the account is input 0, the controller is input 1 and the
asset is input 2. A test that changes a signed transaction names the
inputs that refuse it, and every other input passes (see
[How a refusal is checked](../tests/README.md#how-a-refusal-is-checked)).

### A signed transaction cannot be changed

The script pins no field of the transaction. The signing hash covers
them, and the signature is over the hash.

| Property | Tests in `refusals.rs` |
| --- | --- |
| The payee and the change are fixed. Either sent to another script after signing is refused by the controller alone. | `an_output_redirected_after_signing_is_refused` |
| Every amount is fixed, and with it the fee. One sompi more or less to the payee or the change, or 1 KAS less, is refused by the controller. One sompi moved out of the account's successor is refused by the account and the controller, out of the controller's successor by the controller. | `a_changed_amount_or_fee_is_refused` |
| Nothing is added or taken away. A coin a stranger appends, with or without an output that takes it back, an output paid out of the fee, the asset left out, and the asset swapped for another asset of the same account are each refused by the controller. The appended coin passes its own script. | `nothing_can_be_added_to_or_taken_from_the_signed_transaction` |
| The lock time is signed. A payment signed with one carries it, and with another the controller refuses. | `a_lock_time_is_signed_and_carried` in `spend.rs` |

So nobody but the key holder pays the fee of a spend, and nobody raises
it.

### No other signature takes its place

| Property | Tests in `refusals.rs` |
| --- | --- |
| Only the key the controller holds signs. A stranger's signature over the exact signing hash of the controller's input, of the owner's payment or of one redirected to the stranger, is refused, with the stranger's key or the owner's as the next key. | `a_signature_by_another_key_is_refused` |
| A signature is for one transaction. The owner's signature over one payment is refused in another payment of the same account and controller: one with another payee amount, and one that pays everything out. | `a_signature_made_for_another_transaction_is_refused` |
| The hash type is "all". The owner's signature under "none", "single", or any of the three with "anyone can pay", each good for the hash it signs, is refused with the redirected payment it was made for: as 64 bytes because the script appends the byte for "all", as 65 bytes with its own type byte because the script refuses that length. | `a_witness_cannot_choose_a_weaker_hash_type` |
| The signature is 64 bytes. None, 1, 63, 65 (the good signature with the type byte for "all" among them) and 128 bytes are refused on entry, before the signature check. | `signatures_of_the_wrong_length_are_refused` |

### The signature binds the account without the script reading it

The script reads no input but its own, names no covenant ID and has no
rule about input 0
(`the_script_reads_no_account_and_no_other_input_or_output` in
`generated.rs`). The signing hash covers the account's input by its
outpoint and the account's successor at output 0 like every output.
That alone ties a signature to one account, one controller and one
successor of the account.

| Property | Tests in `binding.rs` |
| --- | --- |
| A signature does not serve another account that names the same controller. In the same payment from the second account, with its own asset, the controller refuses and the second account and its asset pass. The witness is the same bytes in both transactions: it names neither account. The key signs for the second account when it is asked to. | `the_same_signature_beside_another_account_that_names_the_same_controller_is_refused` |
| A signature does not serve another controller that holds the same key: in the same payment of an account that names the other controller, that controller refuses. A controller the account does not name, beside it with a good signature, is refused by the account and not by this script. | `the_same_signature_does_not_serve_another_controller_with_the_same_key` |
| Only the key changes the account's successor, and with it the controller the account names. Changed in a signed payment, it is refused by the account and the controller, and with the account's witness changed to match, by the controller. Signed by the key, the account comes back naming another controller, that controller's key pays from it, and the old controller is refused by the library and, built by hand, by the account. | `only_the_key_changes_the_accounts_successor` |
| The script passes where no account is: at input 0 beside an ordinary coin, and at input 1 behind one. Nothing of an account moves there. An asset of the account in such a transaction refuses: the account's rules are the framework's. | `the_script_reads_no_account` |

The same holds behind a step: the signature covers the step's input and
output like any other (see [Composition](#composition)).

### The successor and the next key

The witness names the next key, the successor's script holds it, and
the signature covers that script like every output.

| Property | Tests in `successor.rs` |
| --- | --- |
| The next key is fixed by the signature. A third party who puts a key of their own into the witness is refused by the controller, because the successor's script holds the signed key. One who also puts it into the successor's script is refused, because the signature covers that script. | `the_next_key_is_fixed_by_the_signature_and_nobody_else_changes_it` |
| Replacing the key is allowed, not required. A payment that keeps the key passes and the same key signs the next. A payment that installs another key passes and that key signs the next. A payment can install a key the controller held before. | `the_key_may_stay_or_be_replaced` |
| After a new key is installed, the new key spends the controller and the old key does not: the library refuses to assemble, and built by hand the controller refuses. | `the_controller_is_spent_again_with_the_next_key_and_not_with_a_key_it_no_longer_holds` |
| A signature names the outputs it spends, not only the key. With the key unchanged, a signature over one payment is refused in the next payment of the same account and controller. | `a_signature_does_not_serve_the_controllers_next_state` |
| The script does not judge the next key, and the library does. 32 bytes of zero, which are no key on the curve: the library refuses to sign a spend that installs them, with a reason. Built past the library, the spend installs them, and after that the engine refuses every signature for the controller with an error about the key. | `a_next_key_that_is_no_key_is_installed_and_then_nothing_signs` |
| The library opens no controller for 32 bytes that are no x-only public key, and takes no opening of one, made past it, for a controller. | `a_controller_is_opened_only_for_an_x_only_key` |

The controller comes back as exactly one output of its own script with
the value it had
(`an_account_pays_by_one_schnorr_signature` in `spend.rs`), at the
output of its own index.

### Composition

kaa-controller-recoverable is a dev-dependency of the tests, not of the
library. Its controller is a step on the path, made by its own library.

| Property | Tests in `composition.rs` |
| --- | --- |
| As the spend controller behind a recoverable controller, the Schnorr controller signs a payment at input 2, and every input passes. The recoverable controller's witness holds nothing of the signature. A signature by the key named for recovery is refused when the library assembles the payment. | `a_payment_passes_with_the_controller_as_the_spend_controller` |
| As the recovery controller, it signs a repair: the recoverable controller takes its recovery path and comes back naming a fresh Schnorr controller for spending, and every input passes. The fresh controller then pays from the same account. The library signs for the changed step only in a spend that says it is a repair. | `a_repair_passes_with_the_controller_as_the_recovery_controller` |
| A second level repairs the first: its key, as the spend controller of a second recoverable controller, signs a repair in which the second level takes its spend path and the first its recovery path. The library puts the second level in front of the account, at input 0, the account at input 1, the first level at input 2 and the Schnorr controller at input 3. Every input passes, and the fresh controller the first level now names pays from the same account. | `a_repair_through_a_lower_level_passes` |

What a recoverable controller enforces on each of its paths is its own
package's subject: see
[kaa-controller-recoverable](../../recoverable/docs/security.md). The
first two tests have the account at input 0. The layout of the third is
the one kaa-account's spend builder gives every signing library.

### The library

| Property | Tests in `spend.rs` |
| --- | --- |
| An opening funds one output of this script holding the key. Its check refuses another state, a second bound output and an output of another script. | `the_controller_is_opened_as_one_output_that_holds_its_key` |
| An account is opened on the controller and checked. Any number of accounts can name one controller. | `an_account_is_opened_on_the_controller_and_verified` |
| The library refuses to sign for a controller the account does not name, a coin that is not an asset of the account and a controller that is not the output it claims to be. It refuses to assemble with a signature by another key or over another plan. | `the_library_signs_and_assembles_only_what_it_can_see_is_right` |
| A signature is the same bytes for the same key and plan, and the assembled transaction has the hash that was signed. | `signing_is_deterministic_and_the_hash_survives_assembly` |
| Change goes back to the account's address as a new asset, and the next payment spends it under the same key. | `a_payment_may_keep_part_of_the_asset_at_the_address` |
| The witness is the signature, the next key, the dispatch tag and the script, 248 bytes, with no hash type byte, no ID and no index. | `the_witness_holds_the_signature_the_next_key_and_the_script` |

The library refuses before anything is signed: a next key or an opening
key that is no x-only public key
(`a_next_key_that_is_no_key_is_installed_and_then_nothing_signs`,
`a_controller_is_opened_only_for_an_x_only_key`), a changed step in a
spend that does not say it is a repair
(`a_repair_passes_with_the_controller_as_the_recovery_controller`), and
a controller the account does not name, a coin that is not an asset of
the account and a controller that is not the output it claims to be
(`the_library_signs_and_assembles_only_what_it_can_see_is_right`). The
spend builder it shares with the other signing libraries refuses the
rest of what it can detect, each with its test in
[kaa-account](../../../account/docs/security.md#properties-established):
an account among the inputs that the caller did not name, a step that
asks for a controller the spend does not hold or stands on no account's
way to this controller, a name of an account of the spend, and an
output that continues a lineage or that nobody can spend.

### Tokens

| Property | Tests in `tokens.rs` |
| --- | --- |
| Tokens of the KCC-20 reference program, one lot held at the account's address and one by its covenant ID, move in one spend this controller signs, beside a payment in KAS. The token inputs follow the asset and the token outputs follow the payee and the change, and the first token input admits the token outputs to the token's lineage. Every input passes, the token's own included. What the account kept moves again in the next spend under the same key. | `one_signature_moves_kas_and_tokens` |

### The script is what the documents say

| Property | Tests in `generated.rs` |
| --- | --- |
| The checked-in Silverscript is what the pinned compiler produces, and nothing else lives beside it. | `checked_in_silverscript_is_current` |
| One actor with one entry, `authorize(signature, next_key)`, in an app of its own. | `the_app_holds_one_actor_with_one_entry` |
| The source reads nothing of the transaction but its own successor, names no covenant ID and spells the hash type byte once. | `the_script_reads_no_account_and_no_other_input_or_output` |
| One `OpCheckSig`, handed the signature with 0x01 appended and followed by `OpVerify`, no other signature opcode, and the length check of the signature before it. | `the_compiler_emits_one_signature_check_with_the_type_byte_appended` |
| The script is 143 bytes. | `the_script_size_is_the_recorded_one` |

## Each rule is necessary

A test of this kind compiles a copy of the script with one `require`
removed and builds one concrete transaction. The shipped script must
refuse it at the controller's input and nowhere else, and the copy must
accept every input of it. The copy's generated Silverscript must be the
shipped one without the one line the rule compiles to.

| Rule removed | What then gets through | Test in `necessity.rs` |
| --- | --- | --- |
| The signature check | A stranger with no key pays the account's asset to themselves and leaves the controller holding a key of their own. | `without_the_signature_check_anybody_pays_themselves_and_takes_the_controller` |
| The successor keeps the controller's value | The key signs a payment that takes 1 KAS out of the controller. | `without_the_value_rule_the_key_can_take_the_controllers_value` |
| The successor stands at the output of the controller's index | The key signs a payment whose successor stands at output 2. | `the_index_rule_fixes_one_layout_and_guards_nothing_else` |

`every_require_of_the_source_is_in_the_table` counts the three
`require`s of the source against the cuts.

**Two of the three guard against the key, not against a third party.**
Without the value rule or the index rule, only a transaction the key
signs gets through: the signature covers every output's value and place,
so the same change made to a payment the owner signed is refused by the
copy as well (both tests show that). Nobody without the key gains. They
are kept for these reasons:

- The value rule fixes the controller's reserve against its own key.
  The compiler refuses an entry that says nothing about its successor's
  value, so the choice is between this rule and
  `unrestricted(next.value)`, which leaves the reserve to the key
  (`without_the_value_rule_the_key_can_take_the_controllers_value`
  shows the compiler's refusal). The key can pay out everything the
  account holds anyway, so the rule protects no funds of the account.
  It keeps the controller's output as it was opened, as the other two
  controllers of this repository do.
- The index rule gives a transaction of this controller one layout,
  which kaa-account's
  [guide](../../../account/docs/types.md#endpoints-and-steps) gives an
  endpoint so that it holds at whatever input the endpoint stands. The
  library reads the successor there, and with the copy it does not find
  it (`the_index_rule_fixes_one_layout_and_guards_nothing_else`). That
  nobody gains by another layout is what was tried, not a proof.

**The hash type the script fixes.** Appending 0x01 is no `require`, so
no cut removes it. One further case changes the signature check to take
its type byte from the witness, as an ordinary pay-to-public-key script
does. With one signature by the owner under "none", which covers no
output, anybody then sends the payee's and the change's KAS elsewhere,
and every input passes. The shipped script refuses the same signature
with and without its type byte
(`without_the_fixed_hash_type_a_signature_that_leaves_out_the_outputs_lets_anybody_redirect_them`).
The library signs under "all" only, so such a signature exists only if
the key signs one by other means.

**Rules the script does not have, on purpose.**

- No rule about input 0 or the account. The signing hash binds the
  account. A rule like the one-time-signature controller's `account !=
  zero` would stop a key from signing a transaction with no account in
  it. For a key that signs once that saves the key. For this key it
  saves nothing: such a transaction moves the controller and nothing of
  an account (`the_script_reads_no_account`).
- No check of the next key: not zero, not on the curve, not different
  from the current key. The design allows the same key. A key that no
  secret signs for freezes the controller
  (`a_next_key_that_is_no_key_is_installed_and_then_nothing_signs`),
  and so does a key whose secret is lost, which no script can tell
  apart. The library refuses bytes that are no x-only public key before
  anything is signed; a lost secret it cannot see either. See
  [A wrong name is not caught](../../../account/docs/types.md#a-wrong-name-is-not-caught).
- No check that the controller's own input carries a covenant ID, which
  the one-time-signature controller has. An output of this script
  outside every covenant has no successor the engine counts, so the
  compiled check for exactly one successor refuses it. That is an
  argument. The one-time-signature controller's test
  `a_copy_outside_every_covenant_cannot_be_spent_anyway` shows it for
  its own script, whose entry emits a successor the same way. No test
  here builds such an input for this script. An account names a
  covenant ID, so such an output is no controller of any account.

What [kaa-account's guide](../../../account/docs/types.md#what-a-type-owes)
requires of every controller, and where it is:

| Rule of the guide | Where |
| --- | --- |
| 1. Every entry authenticates everything the transaction does with what the account holds | The signature check over the engine's signing hash, hash type "all". The tables above. |
| 2. Every entry returns exactly one successor of the same type | `emits next: SchnorrController` in an app with one actor (`the_app_holds_one_actor_with_one_entry`) |
| 3. The lineage starts as one output of this type | Off chain: `SchnorrController::verify_genesis` (`the_controller_is_opened_as_one_output_that_holds_its_key`) |

The guide also asks that the signed message names the account and the
controller. Here the signing hash does: the account's outpoint and the
controller's outpoint, and the controller's successor with its covenant
ID (`the_same_signature_beside_another_account_that_names_the_same_controller_is_refused`,
`the_same_signature_does_not_serve_another_controller_with_the_same_key`).

## The key decides everything

The script has no rule about output 0 beyond signing it. Where the
account names this controller directly, nothing else has a say. The key
can pay out everything the account holds and can point the account at
another controller, of this script or another
(`only_the_key_changes_the_accounts_successor`). The account ID and the
address stay.

Whoever holds the key therefore holds the account. A thief with the key
takes the account for good, and no script here lets anybody take it
back. A lost key is the end of the account. Behind a recoverable
controller this is different: the controller named for recovery can
replace the spend controller
(`a_repair_passes_with_the_controller_as_the_recovery_controller`), and
it is a master key in turn (see
[kaa-controller-recoverable](../../recoverable/docs/security.md)).

Replacing the key in a spend is the owner's choice and is not
enforced. A secret key that leaked stays good until a spend replaces
it.

## Assumptions

- **The framework holds** as documented in kaa-account.
- **Every step on a path holds** as its own documents say. An account
  that names this controller directly has none.
- **Every opening was verified**: the account's and the controller's
  (`Account::verify_genesis` in kaa-account,
  `SchnorrController::verify_genesis` here), and that of every step and
  of every output a step names. Nothing on chain checks what a named ID
  is the ID of. Each check also needs the transaction to have been
  accepted on the intended network, which the caller establishes.
- **BIP-340 signatures are unforgeable** under a key whose secret is
  kept, and the pinned script engine verifies them as BIP-340 says.
- **The engine's signing hash is collision resistant**, and the pinned
  engine computes it as `kaspa-consensus-core` 2.1.0 does.
- **The key is the caller's, generated and kept well.** The library
  takes a key pair and holds none. The tests use public keys from fixed
  seeds.
- **The wallet shows the owner what is signed.** The signature covers
  the transaction the wallet built. An owner misled about what that
  transaction does signs away whatever it does, the controller the
  account names afterwards included.
- **The wallet knows the amount of every input.** The signing hash
  covers the controller's own amount and only the outpoints of the
  other inputs. A wallet told a wrong amount for an asset computes the
  same hash, and the signature passes
  (`the_signing_hash_leaves_out_the_amounts_of_the_other_inputs` in
  `spend.rs`). Every output is signed, so nobody else is paid. What
  changes is the fee the owner thinks the transaction pays. A signer
  protects itself by taking each amount from the transaction that
  created the outpoint.
- **The pinned script engine and compiler** behave as the checked-in
  Silverscript shows.

## Not verified

- **Acceptance by a node.** Mempool policy, fee relay and
  reorganizations are not exercised. The relay fee floor the library
  applies (`Spend::prove`) is computed locally.
- **That one of two transactions that spend the same outputs
  confirms.** The key can sign both, and each passes the script engine.
- **Tokens beyond one test.** One spend moves tokens and the next moves
  what the account kept (`one_signature_moves_kas_and_tokens`). The ways
  around the signature, an appended token input or a token output sent
  elsewhere, are tried in kaa-controller-ots's tests, not here for this
  controller. The signing hash covers every input by its outpoint and
  every output, a token's included, so a signature binds them. That is
  an argument from what the hash covers.
- **The composition beyond three tests.** One payment behind a
  recoverable controller, one repair by this controller named for
  recovery, and one repair through a lower level. A chain of more
  levels, a repair without the account and a recoverable controller in
  front of this one with real keys at every level are not run here.
- **Several accounts or several controllers in one transaction** beyond
  the cases above.
- **The composition of the scripts.** It was tested with concrete
  transactions, not proven. That no other transaction gets through is
  not shown.
- **Any independent review** of the script or the library.
- **Post-quantum security.** Not claimed. The script checks an
  elliptic-curve signature under a public key that every spend shows.

## What this controller does not protect against

- whoever holds the key, who can pay out everything and point the
  account at another controller;
- a lost key, which is the end of an account that names this controller
  directly;
- a secret key that leaked and was not replaced, and anybody who
  derives the secret key from the public key, which every spend shows;
- a next key that nobody can sign for, which freezes the controller and
  its account: the library refuses only bytes that are no x-only public
  key;
- a signer misled about the transaction or about the amount of an
  input;
- a relying party that does not verify every opening;
- a fee that turns out too low, or a signed input that disappears. The
  key can sign again, but the transaction that was signed is void.
