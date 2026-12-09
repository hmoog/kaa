# Security properties

What was implemented, what the tests establish, on what assumptions,
what is not verified, and what the controller does not protect
against. Each claim names the test that shows it, or says that it is an
argument.

Every transaction in the tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on (`kaspa-txscript` 2.2.0). That is not
acceptance by a node, and nothing here ran on a node or was submitted
to any network. Mempool policy, relay and reorganizations are not
exercised. Every key is a public test value derived from a fixed byte.

The framework's own properties (a coin leaves only beside its
account, the account is spent only beside the controller it names) are
established in [kaa-account](../../account/docs/security.md). This
document is about the masked Schnorr sigscheme. It is a sigscheme: it
names nobody and decides by one signature check.

## What was implemented

| Part | Where | What it is |
| --- | --- | --- |
| The masked Schnorr sigscheme | [contracts/sigscheme.ag](../contracts/sigscheme.ag) | One script of 174 bytes with one entry. It holds a BLAKE3 commitment to a BIP-340 x-only public key, under a one-byte tag of this package's own that [contracts/commitment.ag](../contracts/commitment.ag) spells. It is spent by a witness that gives the key, a signature by it over the engine's signing hash of its input with hash type "all", and the commitment its successor holds, which must differ from the current one. Its successor stands at the output of its own index with its value. |
| The signed bytes | [src/signing.rs](../src/signing.rs) | The commitment of a key, a public key from a secret key, and a deterministic BIP-340 signature over the engine's signing hash, which kaa-account computes with the engine's own function. |
| The assembly of a spend | [src/spend.rs](../src/spend.rs) | What this controller adds to kaa-account's spend builder, which takes a plan to an assembled and executed transaction: the account, a path of policies (empty when the account names the controller), the controller, the coins and token transfers. |
| Tests | [tests/](../tests/README.md) | 45 tests in seven files, and the numbers of [measurements.md](measurements.md). |

Not implemented: a policy of this package's own, a recovery path, and any
limit on what the key may sign.

## The claim

![One spend of a masked Schnorr sigscheme: what the output holds, what the witness shows, how long a key is exposed, and the rules of the script in words.](images/lifecycle.svg)

> A masked Schnorr sigscheme accepts a transaction only with a key
> whose commitment it holds and a BIP-340 signature by that key over
> the engine's signing hash of its input under hash type "all": every
> input by its outpoint and sequence, its own amount, every output by
> its value, script and covenant binding, and the transaction's other
> fields. Its successor stands at the output of its own index, keeps its
> value and holds a commitment that differs from the one it held.
>
> While it sits unspent, the key is on no output and in no witness. The
> spend that uses the key reveals it in a witness. Once that spend
> confirms, the key opens the controller no more, unless a wallet
> installs its commitment again.

What limits the claim:

- It rests on the unforgeability of BIP-340 signatures as the engine
  checks them and on the preimage resistance of BLAKE3. Neither was
  reviewed here. See [Assumptions](#assumptions).
- The masking hides the key only until the key is used. From the moment
  a spend is broadcast until it confirms, the key stands in a witness
  and still controls the controller. See
  [What the masking protects, and what it does not](#what-the-masking-protects-and-what-it-does-not).
- The script holds no history. It refuses the commitment it holds now
  and no other. See [The script holds no history](#the-script-holds-no-history).
- An account that names this controller directly belongs to its key
  altogether. The key can pay out everything the account holds and
  point the account at another controller
  (`the_key_points_the_account_at_another_controller` in
  [tests/spend.rs](../tests/spend.rs)).
- No claim of post-quantum security is made, and nothing here is
  claimed to be secure. The tests show what they show, and the rest is
  argued.

## What the masking protects, and what it does not

| When | What the chain holds | What the key can do | Test |
| --- | --- | --- | --- |
| The controller sits unspent | The hash of the controller's script with the commitment in it. The key is in no byte of the controller's opening, of the opening of an account that names it, or of a deposit to the account. | Open the controller. | `the_opening_holds_the_commitment_and_not_the_key` in [tests/spend.rs](../tests/spend.rs) |
| A spend is broadcast and not yet confirmed | The key, the signature and the next commitment in the spend's witness. The next key is named only by its commitment. | Still open the controller: its commitment is still the one in force. | `the_installing_witness_carries_the_commitment_and_the_spending_witness_the_key` in [tests/spend.rs](../tests/spend.rs), `whoever_derives_the_secret_of_a_revealed_key_before_the_spend_confirms_can_spend_in_its_place` in [tests/adversarial.rs](../tests/adversarial.rs) |
| The spend confirms | The successor holds the next commitment. | Nothing. The key the spend revealed opens the successor no more, whatever it signs. | `the_controller_is_spent_again_with_the_next_key_and_not_with_a_key_it_no_longer_holds` in [tests/spend.rs](../tests/spend.rs) |
| The spend never confirms | The key, in a witness that was broadcast. | Still open the controller, for as long as the spend stays unconfirmed. | argued from the rows above, not run against a node |

So the masking protects one thing: whoever sees only the chain does not
see the key while the controller sits unspent. It protects nothing once
the key is used and before the spend that uses it confirms.

Whoever derives the secret key from the revealed public key within that
window can sign another transaction that spends the same account, the
same controller and the same coin, pays itself and installs a
commitment of its own. Every input of it passes
(`whoever_derives_the_secret_of_a_revealed_key_before_the_spend_confirms_can_spend_in_its_place`
in [tests/adversarial.rs](../tests/adversarial.rs)). The test holds the
owner's secret key in place of a derived one. Which of the two
transactions confirms is decided by no script, and no test here decides
it. If the owner's spend never confirms, the window does not close.

The same test shows a second thing. The key is a Schnorr key, not a
one-time key: it signs as many transactions as its holder likes while
its commitment is in force. An owner whose spend does not confirm can
sign another spend of the same outputs with the same key. Nothing in
the script limits that, and nothing has to: the rotation rule bars the
key from the successor, whichever spend confirms.

The commitment is a deterministic function of the key. Two controllers
that hold the commitment to one key hold the same commitment, and a
spend of either reveals the key of both. A signature for one does not
spend the other
(`a_second_controller_with_the_same_key_does_not_take_the_signature` in
[tests/adversarial.rs](../tests/adversarial.rs)), but whoever derives
the secret key from what a spend of one reveals can open the other as
well. That is argued, not run. Using one key for one controller only is
the wallet's job.

## What the signing hash binds

The script reads no account, no coin and no other output. It checks
one signature against the engine's signing hash of its own input
(`the_script_reads_no_account_and_no_other_input` in
[tests/generated.rs](../tests/generated.rs)), and that hash covers the
rest. [protocol.md](protocol.md#what-is-signed) lists its parts.

[tests/adversarial.rs](../tests/adversarial.rs) takes a payment the
owner's key really signed, assembled by the library, and changes one
thing. The key is revealed in the witness of that payment, so whoever
holds the payment holds the key and may put it in any witness. What it
cannot make is a signature.

| Property | Tests |
| --- | --- |
| The payee and the change are fixed. Redirected after signing, the payment is refused by the controller and by nothing else. The owner's key signs the redirected layout itself and it passes, so what refuses is the signature. | `an_output_redirected_after_signing_is_refused` |
| Every amount is fixed, and with it the fee. | `a_changed_amount_or_fee_is_refused` |
| The account's successor and the controller's successor are fixed. The account comes back naming another controller only if the key signs that. | `the_successors_cannot_be_changed` |
| The next commitment is fixed. With only the witness changed, the successor does not hold what the witness says. With the successor changed to match, the signature no longer covers the transaction. | `the_next_commitment_is_fixed_by_the_signature` in [tests/spend.rs](../tests/spend.rs) |
| Nothing can be appended: an ordinary coin with an output that takes it back, or an output paid out of the fee. | `nothing_can_be_appended_to_the_signed_transaction` |
| A signature by another key over exactly this transaction, beside the revealed key, is refused. | `a_signature_by_another_key_is_refused` |
| A signature made for another payment from the same account and controller is refused. So is one by the owner's key over the signing hash of another input of this transaction. | `a_signature_made_for_another_transaction_is_refused` |
| The same signature beside another account that names the same controller is refused. The script reads no account, and the signing hash covers the outpoint of input 0. | `the_same_signature_beside_another_account_that_names_the_same_controller_is_refused` |
| A signature for one controller does not spend another that holds the commitment to the same key. | `a_second_controller_with_the_same_key_does_not_take_the_signature` |
| The witness cannot choose a weaker hash type. A signature over the hash under "none", "single" or any "anyone can pay" type is refused. With a type byte of the witness's own the signature is 65 bytes, which is refused on entry. | `a_witness_cannot_choose_a_weaker_hash_type` |
| A signature of 0, 63, 65 or 128 bytes is refused. | `signatures_of_the_wrong_length_are_refused` |
| The signing hash is taken before the witnesses, the compute budgets and the storage mass are in the transaction, and it is the same after. | `the_signing_hash_is_the_same_after_budgets_and_storage_mass_are_committed` in [tests/spend.rs](../tests/spend.rs) |

Tests without a file named are in
[tests/adversarial.rs](../tests/adversarial.rs).

What the hash leaves out:

- **The amounts of the other inputs.** A signer told another amount for
  the account or for a coin computes the same hash. Told another
  amount for the controller, it computes another
  (`the_signing_hash_leaves_out_the_amounts_of_the_other_inputs` in
  [tests/adversarial.rs](../tests/adversarial.rs)). Every output is
  signed, so a wrong amount changes the fee the signer means to pay, not
  where anything goes. Told less than an input holds, the signer pays a
  larger fee. Told more, it signs a transaction that may not be relayed
  or that spends more than its inputs hold. That second half is
  argued, not run against a node. A wallet takes each amount from the
  transaction that created the outpoint: the outpoint names that
  transaction by its ID, and the ID commits to the amount.
- **The witnesses, the compute budgets and the storage mass
  commitment.** None of them moves value. The library takes the hash
  before any of them is in the transaction.

### Where the controller stands

The script fixes no input. Its one rule about position puts its
successor at the output of the index it is spent at. It passes at input
0 with no account in the transaction: an ordinary coin pays the fee,
the key is revealed and the controller holds the next commitment.
Nothing of an account moves that way, because a coin at the account's address
beside it refuses
(`the_controller_reads_no_account_and_signs_with_none_in_the_transaction`
in [tests/spend.rs](../tests/spend.rs)). Only the key holder can make
such a transaction. The library's `Spend` does not build one.

Behind a recoverable policy of kaa-policy-recoverable the
controller stands at input 2, and its signature covers the policy at
input 1 like every other input. A payment passes. When the key signs a
payment in which the account comes back naming another controller, the
library refuses to sign it and says why, and built by hand the
recoverable policy refuses it and no other input does
(`as_the_spend_controller_of_a_recoverable_controller_a_payment_passes`
in [tests/composition.rs](../tests/composition.rs)). As the recovery
controller its key signs a repair that names a fresh spend controller,
which then pays. The library refuses to sign for the spend controller
it replaced, because the recoverable policy's `Policy` asks for the
fresh one, and built by hand the recoverable policy refuses it
(`as_the_recovery_controller_of_a_recoverable_controller_a_repair_passes`
in [tests/composition.rs](../tests/composition.rs)). A second level
repairs the first: this controller's key, as the spend controller of a
second recoverable policy, signs a repair in which the second level
takes its spend path and the first its recovery path. The library puts
the second level in front of the account, at input 0, the account at
input 1, the first level at input 2 and the controller at input 3, and
every input passes
(`a_repair_through_a_lower_level_passes` in
[tests/composition.rs](../tests/composition.rs)). What a recoverable
policy enforces is established in
[its own documents](../../policy-recoverable/docs/security.md).

### Tokens

Tokens of the KCC-20 reference program, one lot held at the account's
address and one by its covenant ID, move in one spend this controller
signs, beside a payment in KAS. The token inputs follow the coin and
the token outputs follow the payee and the change. Every input passes,
the token's own included, and what the account kept moves again in the
next spend, signed by the next key
(`one_signature_moves_kas_and_tokens` in
[tests/tokens.rs](../tests/tokens.rs)).

## Each rule and what it stops

[tests/necessity.rs](../tests/necessity.rs) compiles a copy of the
contract with one `require` taken out, lays out one transaction, and
checks that the shipped script refuses it at the controller's input and
nowhere else and that the copy accepts every input of it. The copy's
Silverscript must be the shipped one without the one line the rule
compiles to. `every_require_of_the_source_is_in_the_table` counts the
`require`s of the source against the cases.

| # | Rule | Test | What gets through without it |
| ---: | --- | --- | --- |
| 1 | The key is the one the commitment was made of. | `without_the_commitment_check_a_strangers_key_pays_itself` | A stranger's key, with a good signature of its own, pays the coin at the account's address to the stranger and installs the stranger's commitment. |
| 2 | The signature is by that key over the signing hash under "all". | `without_the_signature_check_whoever_sees_the_key_pays_itself` | Whoever reads the key in the witness of a spend sends the coin at the account's address elsewhere with 64 zero bytes for a signature. |
| 3 | The next commitment differs from the current one. | `without_the_rotation_rule_a_revealed_key_keeps_the_controller` | A spend leaves its commitment in place, and the key, now in a witness, opens the controller again in a second payment. Whoever derives its secret key at any later time could sign that. |
| 4 | The successor stands at the output of the controller's own index. | `without_the_index_rule_the_successor_stands_elsewhere_and_nobody_gains` | A payment the key signs with the successor behind the payee. Nothing else: no transaction was found in which anybody but the key holder gains. |
| 5 | The successor keeps the controller's value. | `without_the_value_rule_the_key_pays_out_the_controllers_value` | A payment the key signs that pays part of the controller's own value out. Only the key holder can make it. |

Rules 1, 2 and 3 have an attack that the tests show. Rules 4 and 5 do
not, and they are kept for these reasons, which are arguments:

- **The index rule.** A sigscheme's script must not fix the input it
  stands at, and
  [kaa-account's guide for type authors](../../account/docs/types.md#controllers-sigschemes-and-policies)
  names a rule that puts the successor at the output with the index of
  the controller's own input as one that holds in every place. With it
  a transaction of this controller has one layout, which the library
  and whoever reads a transaction rely on:
  `SchnorrMasked::successor` looks for the successor at the
  index the controller was spent at, and without the rule it finds the
  payee there, as the test shows. The test records what was tried
  against the copy: the payee redirected, and the successor holding a
  stranger's commitment with the witness changed to match. Each is
  refused by the signature. That is a list of attempts, not a proof.
- **The value rule.** The controller's value is its reserve against
  storage mass, not money the account spends. Without the rule the key
  can take from it at each spend. What a smaller reserve costs in
  storage mass is measured for the one-time-signature sigscheme in
  [its measurements](../../sigscheme-ots/docs/measurements.md#the-reserve-what-small-outputs-cost),
  not here. The compiler does not let the rule simply go: an entry must
  say something about the value of what it emits, so the copy says
  `unrestricted(next.value);` in its place. The bare removal is refused
  by the compiler with the message "must reference output value
  `next.value`", which the test checks.

What the compiler adds for `emits next: SigScheme` is no
`require` of the source and cannot be taken out here: the controller
comes back as exactly one output, and that output holds this script
with the commitment the witness gives. Those two rules give what
[kaa-account's guide](../../account/docs/types.md) asks of every
type: one successor of the same lineage, and a lineage that holds this
script only (`the_app_holds_one_actor_with_one_entry` in
[tests/generated.rs](../tests/generated.rs)). The compiler also checks
the length of each argument on entry
(`the_compiler_checks_each_argument_and_hands_the_signature_check_the_type_byte_all`
in [tests/generated.rs](../tests/generated.rs)).

The script holds no rule about the account, the covenant ID or input 0.
None is needed for what the guide asks: the signature authenticates
everything the transaction does with what the account holds, because
the signing hash covers every outpoint and every output. The tests of
[What the signing hash binds](#what-the-signing-hash-binds) are the
evidence for that, not a proof.

## The script holds no history

The rotation rule compares the next commitment with the current one
and with nothing else. Key 1 spends and installs key 2. Key 2 spends and
installs key 1 again, whose public key stands in the witness of the
first spend. Every input passes, and key 1 then opens the controller
once more
(`the_script_holds_no_history_so_a_wallet_can_reinstall_a_key_revealed_earlier`
in [tests/spend.rs](../tests/spend.rs)). The library assembled each of
those spends. It refuses the current commitment and zero
([What the library refuses](#what-the-library-refuses)), and an older
one it cannot tell: it holds no history either.

So "a key revealed in a spend never controls the controller again"
holds for the spend's own successor, by the script, and for every later
one only if the wallet never installs a key that has signed before.
Keeping that list is the wallet's job. A script that refused every
earlier commitment would have to carry them, and nothing here does.

## What the library refuses

The library refuses every mistake it can detect from what it is handed,
before anything is signed:

| The library refuses | Test |
| --- | --- |
| A next commitment equal to the current one. The script refuses it too, also when the key signs exactly that transaction. | `the_same_commitment_again_is_refused` in [tests/spend.rs](../tests/spend.rs) |
| A commitment of zero, which no key anybody holds is the commitment of: as the next commitment, and in the opening of a controller. | `the_library_checks_what_it_is_handed` in [tests/spend.rs](../tests/spend.rs) |
| An account that does not name the controller, a controller that is not the live output it claims to be, and a coin of another account. | `the_library_checks_what_it_is_handed` in [tests/spend.rs](../tests/spend.rs) |
| A policy that comes back changed, in a spend that does not say it is a repair, and a policy that asks for a controller the spend does not hold. | `as_the_recovery_controller_of_a_recoverable_controller_a_repair_passes` in [tests/composition.rs](../tests/composition.rs) |

The spend builder it shares with the other signing libraries refuses
the rest of what it can detect, each with its test in
[kaa-account](../../account/docs/security.md#properties-established):
an account among the inputs that the caller did not name, a policy on no
account's way to this controller, a name of an account of the spend,
and an output that continues a lineage or that nobody can spend.

## Assumptions

- **The framework holds** as documented in kaa-account.
- **Every policy on a path holds** as its own documents say. An account
  that names this controller directly has none.
- **Every opening was verified**: the account's and the controller's
  (`Account::verify_genesis` in kaa-account,
  `SchnorrMasked::verify_genesis` here), and that of every
  policy and of every output a policy names.
  Nothing on chain checks what a named ID is the ID of. Each check also
  needs the funding transaction to have been accepted on the intended
  network, which the caller establishes.
- **BIP-340 signatures over secp256k1 cannot be forged without the
  secret key**, as `OpCheckSig` of the pinned engine checks them.
- **BLAKE3 is preimage and second-preimage resistant.** The commitment
  then neither reveals the key nor matches another key.
- **The engine's signing hash is collision resistant**, and the pinned
  script engine computes it as `kaspa-consensus-core` 2.1.0 does.
- **The pinned script engine and compiler** behave as consensus and as
  the checked-in Silverscript show.
- **The caller's keys are secret and fresh.** The library takes every
  secret key from the caller and generates none. Each key is used for
  one commitment of one controller, and a key that has signed is never
  installed again.
- **The wallet shows the owner what is signed**, and knows the amount
  of every input.

## Not verified

- **Acceptance by a node.** Nothing here ran on a node. Mempool policy,
  fee relay and reorganizations are not exercised. The relay fee floor
  the library applies is computed locally.
- **Which of two transactions that spend the same outputs confirms.**
  The owner's payment and a competing spend signed with the same key
  each pass the script engine. That an output is spent once is the
  rule of the UTXO set, which no script run shows.
- **How long a revealed key stays exposed.** That depends on when the
  spend confirms, which no test here measures, and on how long it takes
  to derive a secret key from a public key, about which nothing here
  makes a claim.
- **The composition of the scripts.** It was tested with concrete
  transactions, not proven. That no other transaction gets through is
  not shown.
- **Tokens beyond one test.** One spend moves tokens and the next moves
  what the account kept (`one_signature_moves_kas_and_tokens` in
  [tests/tokens.rs](../tests/tokens.rs)). The ways around the signature
  are tried in kaa-sigscheme-ots's tests, not here for this
  controller. A token input or output is covered by the signing hash
  like any other, which is an argument.
- **Behind a recoverable policy**, one payment and one repair with
  the account at input 0, and one repair through a lower level, were
  run. Longer chains were not.
- **Any independent review** of the script or the library.
- **Post-quantum security.** Not claimed.

## Observed costs

Offline measurements with the pinned mainnet mass parameters, from
`what_the_reference_payment_costs` in
[tests/measure.rs](../tests/measure.rs).
[measurements.md](measurements.md) has the tables and the command.

| What | Observed |
| --- | --- |
| Script | 174 bytes. It travels in the witness of every spend: 312 bytes with the key, the signature, the next commitment and the dispatch tag. |
| The benchmark's reference payment: one coin, a payee and change | 1,105 bytes, compute mass 3,575, transient mass 4,420, storage mass 2,631. 139 fit in an otherwise empty block, by mass alone. |
| The controller's script units in that payment | 101,953 |

## What this controller does not protect against

- whoever derives the secret key from a revealed public key before the
  spend that revealed it confirms, or at any time while that spend
  stays unconfirmed;
- a wallet that installs the commitment of a key that has signed
  before, or that uses one key for two controllers;
- whoever holds the key, who can pay everything out and point an
  account that names the controller directly at another controller;
- a wallet told a wrong amount for an input other than the
  controller's, which the signature does not cover;
- a relying party that does not verify every opening;
- a fee that turns out too low, or a signed input that disappears.
