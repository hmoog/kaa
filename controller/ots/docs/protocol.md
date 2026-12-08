# Protocol: the witness and the bytes one signature covers

This is the exact encoding. The script is
[`contracts/ots_controller.ag`](../contracts/ots_controller.ag) with
[`contracts/effects.ag`](../contracts/effects.ag). It rebuilds the
signed bytes from transaction introspection, and
[`src/message.rs`](../src/message.rs) reproduces them off chain.
`the_message_is_the_bytes_the_protocol_document_gives` in
[`tests/spend.rs`](../tests/spend.rs) checks the layout of the message
field by field.

A step in front of this controller verifies no signature and hashes
nothing. This package ships no step. The witnesses and rules of the
recoverable controller and of the placeholder are in
[kaa-controller-recoverable's `docs/controller.md`](../../recoverable/docs/controller.md).

Integers are unsigned little-endian in eight bytes ("LE8") unless said
otherwise. `||` is concatenation. Tags are ASCII without a terminator.

## The witness

The script is a P2SH script with one entry. A witness is the signature
script of the input. It holds, in this order:

```
push(previous) || push(salt) || push(proof) || push(dispatch tag) || push(script)
```

`push(x)` is the script engine's canonical data push of `x`. The
dispatch tag is four bytes by which a compiled script tells its entries
apart. The compiler assigns it, and it is part of the compiled script.
The script is the compiled script with its state.
`OtsKit::ots_controller_unlock` in
[`src/scripts.rs`](../src/scripts.rs) builds the witness.

```
authorize(previous, salt, proof)
```

| Argument | Type | Meaning |
| --- | --- | --- |
| `previous` | 32 bytes, nonzero, not the current guard | The guard the controller holds afterwards. The name is kaspa-ots-chain's: the chain is built from its last key backwards, so the guard that signs *next* is the one built *before*. |
| `salt` | 32 bytes | The signer's salt, as in kaspa-ots-chain. |
| `proof` | 2,048 bytes | 64 chain values of 32 bytes, as in kaspa-ots-chain. |

The witness holds no count of inputs or outputs and no index. The
signature covers as many inputs and outputs as the transaction has, and
the script reads its own place from the input it runs at. With the
7,604-byte script the witness is 9,729 bytes.

## The message

170 bytes, fixed length:

```
"KOA1/spend" || controller ID || ID at input 0 || guard || previous || effects
     10              32               32            32        32         32
```

| Bytes | Field | Source on chain |
| --- | --- | --- |
| 0 to 9 | `KOA1/spend` | A constant of the script. |
| 10 to 41 | controller ID | The covenant ID of the active input: the one-time-signature controller that signs, at whatever input it stands. Nonzero. |
| 42 to 73 | ID at input 0 | The covenant ID of whatever stands at input 0. Nonzero. In a spend of an account that is the account ID. |
| 74 to 105 | guard | The controller's state. |
| 106 to 137 | previous | The witness. |
| 138 to 169 | effects | The commitment below. |

The tag says "spend" whatever the transaction does: the script has one
entry and one message.

In the library the message is `SpendMessage`, and its fields for bytes
10 to 41 and 42 to 73 are called `controller_id` and `account_id`. The
second name fits a spend of an account, which is all that `Spend`
builds. The script reads input 0 and does not know what an account is.
In `the_account_cannot_be_left_out`
([`tests/adversarial.rs`](../tests/adversarial.rs)) the controller
itself is input 0, and its own covenant ID stands in both fields.

No step has a field of its own in the message. The effects cover each
one: its outpoint is the record of its input, and its successor's
covenant ID and script are in the record of its output
(`the_signature_covers_every_step` in
[`tests/path.rs`](../tests/path.rs)).

## The effects commitment

```
effects = BLAKE3( "KOA1/fx" || lock time LE8 || BLAKE3(inputs) || BLAKE3(outputs) )
                      7              8                32                32

inputs  = "KOA1/in"  || record(input 0)  || ... || record(input k-1)
outputs = "KOA1/out" || record(output 0) || ... || record(output m-1)
```

k and m are the numbers of inputs and outputs the transaction has. All
of them are in the commitment, the controller that signs and its
successor like every other input and output.

An input record is 56 bytes:

```
previous transaction ID || output index LE8 || value in sompi LE8 || sequence LE8
          32                     8                    8                  8
```

The outpoint fixes the spent output. The value is repeated so that a
signer who was misled about an amount produces a signature the chain
rejects. The library builds every input with sequence zero.

An output record has a variable length:

```
value in sompi LE8 || covenant ID || script length LE8 || script
        8                32               8             length
```

- The covenant ID is 32 zero bytes for an output that belongs to no
  covenant.
- The script is the node's serialization: two big-endian version bytes,
  then the program. The length counts both.
- The length field is what keeps two different lists of outputs from
  having the same bytes (`the_script_length_frames_the_outputs` in
  [`tests/necessity.rs`](../tests/necessity.rs)).

Three things are not signed, because the script language has no way to
read them:

- Which input of a covenant admits an output. That is the covenant's own
  rule (`which_token_input_admits_the_outputs_is_the_tokens_rule` in
  [`tests/tokens.rs`](../tests/tokens.rs)).
- The compute budget of each input.
- The transaction's storage mass commitment.

Neither of the last two moves value
(`fields_outside_the_message_are_documented_not_protected` in
[`tests/adversarial.rs`](../tests/adversarial.rs)). The witnesses are
not signed either.

## The signature

The signature is kaspa-ots-chain's KOC2 signature, unchanged:

```
digest = BLAKE3( "KOC2/msg" || salt || message )
pk     = recover_key(digest, proof)          kaspa-ots-chain's contracts/ots.ag
```

`recover_key` is imported from the kaspa-ots-chain checkout, not copied
(`the_verifier_is_upstreams_file_imported_and_not_copied` in
[`tests/generated.rs`](../tests/generated.rs)). It refuses a proof
that is not 2,048 bytes long (`an_altered_proof_or_salt_is_refused` in
[`tests/adversarial.rs`](../tests/adversarial.rs)). Its other rules are
upstream's and are not restated here. Off chain the same bytes are
produced by that project's `SigningKey::sign_v2(message)` and checked
by `verify_v2`.

The digest domain is upstream's on purpose: it lets both the signer and
the verifier be used as they are. A message of this controller cannot
be taken for one of upstream's, because upstream's vault intent starts
with `"KOC2/pay"` and this one with `"KOA1/spend"`
(`the_tags_separate_domains_and_nothing_else` in
[`tests/necessity.rs`](../tests/necessity.rs)). A one-time key must in
any case be dedicated to one one-time-signature controller. A key fits
every controller that holds its guard, and only the journal keeps it
from signing for two
(`a_signature_cannot_be_used_on_another_controller_with_the_same_guard`
in [`tests/replay.rs`](../tests/replay.rs)).

## The guard

```
link(a, pk) = BLAKE3( "KOC1/link" || a || pk )        kaspa-ots-chain's rule

accept if  link(previous, pk) == guard
       or  link(zero, pk)     == guard                the chain's last key
```

The controller's successor holds `previous` as its guard. With the last
key of a chain, `previous` is free: it is the head of a fresh chain,
and it is part of the signed message
(`each_branch_of_the_link_rule_admits_one_kind_of_key` in
[`tests/necessity.rs`](../tests/necessity.rs)).

## What the script fixes

| Rule | Value |
| --- | --- |
| Transaction version | 1 |
| Subnetwork | native: 20 zero bytes |
| Gas | 0 |
| Payload | empty |
| The controller | any input. Its covenant ID is nonzero. |
| Its successor | exactly one, at the output with the index of the controller's input |
| The successor's value | the controller's own |
| The successor's script | this script with the guard `previous` |
| `previous` | nonzero, and not the current guard |
| Input 0 | carries a nonzero covenant ID |
| Inputs | at most 16 |
| Outputs | at most 8 |
| The proof | 2,048 bytes |
| The one-time key recovered from the proof | opens the guard by the link rule above |

There is one rule about position, and it is relative: the successor
stands at the output with the index the controller is spent at
(`the_controllers_successor_stands_at_its_own_index` in
[`tests/necessity.rs`](../tests/necessity.rs) and in
[`tests/adversarial.rs`](../tests/adversarial.rs)). The script has no
rule about the input it stands at. So it passes at input 1 beside an
account that names it, further back behind steps, at input 2 beside
another one-time-signature controller at input 1
(`a_second_controller_may_sign_along`), and at input 0 with no account
in the transaction (`the_account_cannot_be_left_out`).

The script fixes nothing else about where things stand. It signs every
input and every output in the order they have. What stands where is
fixed by the scripts that stand there:

- The account's script, which is the framework's, puts the account at
  input 0, the controller it names at input 1 and its successor at
  output 0 with the same value
  (`the_account_is_input_zero_and_its_controller_input_one`,
  `outputs_cannot_be_added_removed_or_reordered` and
  `amounts_cannot_be_changed` in
  [`tests/adversarial.rs`](../tests/adversarial.rs)).
- A step's script says what it asks for and where its successor
  stands. The fixture of [`tests/path.rs`](../tests/path.rs) asks for
  the output it names among the inputs and puts its successor at the
  output with the index it is spent at, with the same value. For the
  recoverable controller see
  [its `docs/controller.md`](../../recoverable/docs/controller.md).

## The order the library uses

The scripts fix few positions. Everything else is in the order the
signer chose, and the signature covers it in that order.
[`src/spend.rs`](../src/spend.rs) builds a `Spend` like this, with n
steps in its `path`. n is 0 when the account names the controller.

| Inputs | |
| --- | --- |
| 0 | the account |
| 1 to n | the steps of the path, in order: the one the account names first |
| 1 + n | the one-time-signature controller that signs (`Spend::signer_index`) |
| 2 + n and on | the account's KAS assets (`Spend::first_free`) |
| then | KCC-20 token outputs the account holds: one transfer after another, the input that leads each transfer first |

| Outputs | |
| --- | --- |
| 0 | the account's successor, with the value it had. Its script names the controller the account named, or `next_controller` where the spend gives one. |
| 1 to n | each step's successor at the index of its input, with the value it had and the script the step gives |
| 1 + n | the one-time-signature controller's successor, with the value it had and the guard `previous` |
| 2 + n and on | payments and change |
| then | the token outputs of each transfer, in the same order as the transfers |

The layout of this package's tests, demo and benchmark is the one
with no step: the account at input 0, the controller at input 1, the
assets from input 2, and the two successors at outputs 0 and 1
(`an_account_receives_at_its_address_and_pays_by_one_signature` in
[`tests/spend.rs`](../tests/spend.rs)).

The library's smallest spend has two inputs and two outputs: the
account, the controller and their successors. Below that
`Effects::commitment` refuses with `MessageError::Empty`
(`the_smallest_spend_is_the_account_and_its_controller` in
[`tests/spend.rs`](../tests/spend.rs)).

**Tokens change nothing in the message.** A token input is an input
record like any other: its outpoint, the sompi it carries, sequence
zero. A token output is an output record like any other: the sompi it
carries, the token's covenant ID, and the token's script, which holds
the KCC-20 state of the output, its amount and its owner among it. That
is how one signature fixes where tokens go.

A token that names the account ID asks for an input of the account's
lineage, and the account at input 0 is one. A token held at the
account's address names, in its own witness, the index of an input
locked to the address. The library points it at the first asset: input
2 when the account names the controller. That witness is not signed and
holds no secret.

## Behind steps

[`tests/path.rs`](../tests/path.rs) runs these layouts with a test
fixture as the step. The controller that signs comes back at the output
with the index of its input, and so does every step.

| Test | Inputs, in order |
| --- | --- |
| `the_controller_signs_from_behind_a_step_it_does_not_know` | the account, the step, the one-time-signature controller, an asset |
| `the_controller_signs_from_behind_two_steps` | the account, the step the account names, the step that one names, the one-time-signature controller, an asset |
| `a_token_moves_from_behind_a_step` | the account, the step, the one-time-signature controller, an asset, a token |

The account asks for the first step at input 1. Behind that the order
is the library's. Neither the fixture nor this controller has a rule
about the input it stands at. With the two steps exchanged, the account
refuses and every other input passes
(`the_controller_signs_from_behind_two_steps`).

A repair that has the account in it is such a spend, with a recoverable
controller on its recovery path among the steps. Such a step comes back
under another script, and the library signs for one only when the spend
says `repair: true`. Its layouts are the
sibling package's subject: see
[its `docs/controller.md`](../../recoverable/docs/controller.md),
its
[`tests/signed_paths.rs`](../../recoverable/tests/signed_paths.rs)
and its
[`tests/signed_chain.rs`](../../recoverable/tests/signed_chain.rs).

## Bounds

The loops in `contracts/effects.ag` are unrolled by the compiler, so the
bounds are part of the script. The shipped script covers:

| | Limit | Always there when the account names the controller | Left for the signer |
| --- | ---: | --- | ---: |
| Inputs | 16 | the account, the one-time-signature controller | 14 |
| Outputs | 8 | their two successors | 6 |

Each step in front of the controller takes one input and one output
more. Token inputs and outputs count like any others
(`tokens_count_against_the_bounds` in
[`tests/tokens.rs`](../tests/tokens.rs)). The script checks both
counts itself and refuses a transaction past either
(`the_largest_spend_the_bounds_allow_passes`,
`one_asset_more_than_the_bound_is_refused`,
`one_output_more_than_the_bound_is_refused` in
[`tests/bounds.rs`](../tests/bounds.rs)). Nothing beyond a bound goes
unlooked at, and the signature covers the whole transaction, so the
same numbers bound the transaction.

Other bounds give another script, and an output of the one is none of
the other (`other_bounds_are_another_type`). The account and its
address are the framework's and do not depend on them. See
[measurements.md](measurements.md) for what the bounds cost.

## Domain tags

| Tag | Used for | Defined by |
| --- | --- | --- |
| `KOA1/spend` | The signed message | `contracts/ots_controller.ag` |
| `KOA1/fx` | The effects commitment | `contracts/effects.ag` |
| `KOA1/in`, `KOA1/out` | The input and output lists | `contracts/effects.ag` |
| `KOC2/msg` | The signature digest | kaspa-ots-chain |
| `KOC1/link` | The guard | kaspa-ots-chain |
| `KOC1/pk`, `KOC1/start`, `KOC1/nonce`, `KOC1/trial` | Key and signature internals | kaspa-ots-chain |
| `KOA1/wallet/slot` | The seed of each one-time key, from the journal's master and the slot number | the signing journal, [`src/wallet.rs`](../src/wallet.rs) |
| `KOA1/wallet/table`, `KOA1/wallet/record`, `KOA1/wallet/plan` | The keyed tags over the journal's guard table, its records and its stored plans | the signing journal |

The journal's tags never appear on chain. Its file starts with the
magic `KOAWLT01`. See [wallet.md](wallet.md).
