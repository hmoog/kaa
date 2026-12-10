# Protocol: the witness and the bytes one signature covers

This is the exact encoding. The script is
[`contracts/sigscheme.ag`](../contracts/sigscheme.ag). It
builds the signed message from transaction introspection and from `m`,
the engine's own signing hash of its input, which it takes from the
witness and checks against the engine.
[`src/message.rs`](../src/message.rs) builds the same bytes off chain.
`the_message_is_the_bytes_the_protocol_document_gives` in
[`tests/spend.rs`](../tests/spend.rs) checks the layout of the message
field by field.

A policy in front of this controller verifies no signature and hashes
nothing. This package ships no policy. The witnesses and rules of the
recovery policy are in
[kaa-policy-recovery's `docs/controller.md`](../../policy-recovery/docs/controller.md),
and those of the closed policy in
[kaa-policy-closed's `contracts/README.md`](../../policy-closed/contracts/README.md).

`||` is concatenation. A tag of this package is one byte, written as
its name in capitals: `SPEND` is the byte 0x01. [Tags](#tags) lists
them.

## The witness

The script is a P2SH script with one entry. A witness is the signature
script of the input. It holds, in this order:

```
push(account_input) || push(previous) || push(salt) || push(proof) || push(m) || push(helper) || push(dispatch tag) || push(script)
```

`push(x)` is the script engine's canonical data push of `x`. The
dispatch tag is four bytes by which a compiled script tells its entries
apart. The compiler assigns it, and it is part of the compiled script.
The script is the compiled script with its state.
`Ots::unlock` in
[`src/scripts.rs`](../src/scripts.rs) builds the witness.

```
authorize(account_input, previous, salt, proof, m, helper)
```

| Argument | Type | Meaning |
| --- | --- | --- |
| `account_input` | integer | The input at which the account stands. The covenant ID read there goes into the message. |
| `previous` | 32 bytes, nonzero, not the current guard | The guard the controller holds afterwards. The name is kaspa-ots-chain's: the chain is built from its last key backwards, so the guard that signs *next* is the one built *before*. |
| `salt` | 32 bytes | The signer's salt, as in kaspa-ots-chain. |
| `proof` | 2,048 bytes | 64 chain values of 32 bytes, as in kaspa-ots-chain. |
| `m` | 32 bytes | The engine's signing hash of this input, hash type "all". See [`m`](#m-the-engines-signing-hash). |
| `helper` | 64 bytes | A BIP-340 signature of `m` by the helper key. See [The helper signature](#the-helper-signature). |

The compiled script checks the length of each fixed-size argument on
entry, `helper` included: a helper of 63 or 65 bytes, or none, is
refused before either signature check runs
(`a_helper_signature_of_another_length_is_refused` in
[`tests/adversarial.rs`](../tests/adversarial.rs), and
`the_compiler_emits_one_check_against_the_engine_and_one_against_the_stack`
in [`tests/generated.rs`](../tests/generated.rs), which finds the check
in the compiled script).

The witness holds no count of inputs or outputs. It holds one index:
where the account stands. The signing hash covers as many inputs and
outputs as the transaction has, and the script reads its own place from
the input it runs at. With the 6,533-byte script and the account at
input 0 the witness is 8,757 bytes.

## The message

160 bytes, fixed length:

```
controller ID || account ID || guard || previous || m
      32              32          32        32       32
```

| Bytes | Field | Source on chain |
| --- | --- | --- |
| 0 to 31 | controller ID | The covenant ID of the active input: the one-time-signature sigscheme that signs, at whatever input it stands. Nonzero. |
| 32 to 63 | account ID | The covenant ID of whatever stands at input `account_input`. Nonzero. In a spend of an account that is the account ID. A witness that points at another input than the one the key signed for fails the signature (`the_witness_says_where_the_account_stands_and_the_signature_holds_it_there` in [`tests/layouts.rs`](../tests/layouts.rs)). |
| 64 to 95 | guard | The controller's state. |
| 96 to 127 | previous | The witness. |
| 128 to 159 | `m` | The witness, checked against the engine's signing hash of the active input. |

The message holds no tag. The digest the key signs puts the spend tag in
front of it ([The signature](#the-signature)). The script has one entry
and one message.

In the library the message is `SpendMessage`, and its fields for bytes
0 to 31 and 32 to 63 are called `controller_id` and `account_id`. The
second name fits a spend of an account, which is all that `Spend`
builds. The script reads the input the witness names and does not know
what an account is. In `the_account_cannot_be_left_out`
([`tests/adversarial.rs`](../tests/adversarial.rs)) the controller
itself is input 0, the witness points there, and its own covenant ID
stands in both fields.

No policy has a field of its own in the message. The signing hash covers
each one: the outpoint of its input, and the value, script and covenant
binding of its output (`the_signature_covers_every_policy` in
[`tests/path.rs`](../tests/path.rs)).

## `m`, the engine's signing hash

```
m = the engine's Schnorr signing hash of the controller's input, hash type "all" (0x01)
```

It is the hash `OpCheckSig` checks a Schnorr signature against:
`calc_schnorr_signature_hash` in `kaspa-consensus-core` 2.1.0, a
BLAKE2b-256 hash keyed with `TransactionSigningHash`. For a transaction
of version 1 and hash type "all" it covers, in this order:

| Part | What of it |
| --- | --- |
| The version | two bytes |
| Every input | its outpoint, through one hash over all outpoints |
| Every input | its sequence, through one hash over all sequences |
| The controller's own input | its outpoint, the script it spends (version and bytes), its amount and its sequence |
| Every output | its value, its script (version and bytes), whether it has a covenant binding, and the binding's authorizing input and covenant ID, through one hash over all outputs |
| The lock time, the subnetwork and the gas | as they stand |
| The payload | a hash of it, zero for an empty payload |
| The hash type | one byte, 0x01 |

It does not cover:

- the amount and the script of any other input. The outpoint of each
  is covered, and the transaction that created an outpoint commits to
  its amount and script;
- the signature scripts of the inputs, the witnesses;
- the compute budget of each input, and the transaction's storage mass
  commitment.

What follows for a signer is in [security.md](security.md#what-the-signing-hash-covers).

The library computes `m` with that function (kaa-account's
`spend::signing_hash`),
at the index of the controller that signs (`Spend::signer_index`), over
the transaction the spend makes without witnesses, compute budgets and
storage mass (`Spend::unsigned`). None of the three is in the hash, so
the assembled transaction has the same `m`
(`the_signing_hash_is_the_same_after_budgets_and_storage_mass_are_committed`
in [`tests/spend.rs`](../tests/spend.rs)). `Spend::assemble` checks it
again over the assembled transaction and refuses with kaa-account's
`TransactionChanged` if it differs. `m` is per input: two
controllers in one transaction sign two different hashes.

## The helper signature

```
helper key = 79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798
             the x-only public key of the private key 1: the x coordinate of the secp256k1 generator
helper     = BIP-340 signature of m by the private key 1, no auxiliary randomness

check 1:  OpCheckSig(helper || 0x01, helper key)            against the engine's signing hash of this input
check 2:  OpCheckSigFromStack(helper, m, helper key)        against m
```

The helper key is public by design and authorizes nothing. Anyone can
make a helper signature for any `m`, and the library makes one with
`message::helper_signature`, the same bytes each time. What the two
checks do together is tie `m` to the transaction: one signature passes
both only if `m` is the engine's signing hash, unless the BIP-340
challenge hash collides. That step is an argument, not reviewed: see
[security.md](security.md#the-binding-step).

The script appends the hash type byte itself, so a witness cannot
choose a weaker hash type (`a_witness_cannot_choose_a_weaker_hash_type`
in [`tests/adversarial.rs`](../tests/adversarial.rs)). The pinned
compiler emits each check once
(`the_compiler_emits_one_check_against_the_engine_and_one_against_the_stack`
in [`tests/generated.rs`](../tests/generated.rs)). The two checks cost
200,570 script units and 2,051 compute mass in a payment of one coin,
and the controller's script units stay about the same however many
inputs and outputs the transaction has
([measurements.md](measurements.md)).

## The signature

The signature is a copy of kaspa-ots-chain's at commit `1ceab42`, the
profile that project calls KOC2, with this package's tags. Its structure
is that project's: BLAKE3 with 32-byte outputs, 64 chains of base-16
digits that end after 15 steps, digits that sum to 480, a 32-byte salt
and a proof of 64 chain values, 2,048 bytes.

```
digest = BLAKE3( SPEND || salt || message )                 spend_digest
pk     = recover_key(digest, proof)
       = BLAKE3( KEY || end 0 || ... || end 63 )            the public key
end i  = chain value i hashed 15 - digit i more times      chain_end
```

The digits are the 64 nibbles of the digest, the high nibble of each
byte first. `recover_key` refuses a proof that is not 2,048 bytes long
(`an_altered_proof_or_salt_is_refused` in
[`tests/adversarial.rs`](../tests/adversarial.rs)). Its other rules are
kaspa-ots-chain's, which that project's `docs/cryptography.md`
describes, and are not restated here. `spend_digest`, `recover_key` and `chain_end`
are functions of [`contracts/ots.ag`](../contracts/ots.ag), which
`sigscheme.ag` imports. `sigscheme.ag` calls `chain_end` and writes the
other two out. Off chain [`src/ots.rs`](../src/ots.rs) holds
the signer, `SigningKey::sign`, and `verify`. The signer derives every
chain start, a nonce key and its salt trials from the key's seed, in
keyed BLAKE3 under the tags `START`, `NONCE` and `SALT`, as
kaspa-ots-chain derives them under its own.

What a key signs carries one tag, `SPEND`, in front of the salt. In
kaspa-ots-chain the digest has a tag of its own, and the message this
controller signed carried a second one. Cut out, the spend tag lets
nothing through that could be built here
(`the_tag_separates_domains_and_nothing_else` in
[`tests/necessity.rs`](../tests/necessity.rs)). It keeps the digest
apart from the other hashes of this package. The tags differ from
kaspa-ots-chain's, so the same seed gives another public key here than
there. A one-time key must in any case be dedicated to one
one-time-signature sigscheme. A key fits every controller that holds
its guard, and only the journal keeps it from signing for two
(`a_signature_cannot_be_used_on_another_controller_with_the_same_guard`
in [`tests/replay.rs`](../tests/replay.rs)).

## The guard

```
link(a, pk) = BLAKE3( LINK || a || pk )               link, kaspa-ots-chain's rule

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
| The controller | any input. Its covenant ID is nonzero. |
| Its successor | exactly one output bound to the controller's input, at any output |
| The successor's value | the controller's own |
| The successor's script | this script with the guard `previous` |
| `previous` | nonzero, and not the current guard |
| Input 0 | carries a nonzero covenant ID |
| `helper` | 64 bytes, a signature by the helper key that passes against the engine's signing hash and against `m` |
| The proof | 2,048 bytes |
| The one-time key recovered from the proof | opens the guard by the link rule above |

The version, the subnetwork, the gas, the payload and the lock time are
not rules of the script. Each is in the signing hash, so each is what
the signer signed (`transaction_metadata_cannot_be_changed` in
[`tests/adversarial.rs`](../tests/adversarial.rs)). The library builds
every spend at version 1 on the native subnetwork, with no gas and no
payload.

There is no rule about position. The successor is the one output bound
to the controller's input, at whatever index the key signed it
(`the_controllers_successor_stands_where_the_key_signed_it` in
[`tests/adversarial.rs`](../tests/adversarial.rs)). The script has no
rule about the input it stands at either. So it passes right after an account
that names it, further back behind policies, at input 2 beside another
one-time-signature sigscheme at input 1
(`a_second_controller_may_sign_along`), and at input 0 with no account
in the transaction (`the_account_cannot_be_left_out`).

The script fixes nothing else about where things stand. The signing
hash covers every input and every output in the order they have. What stands where is
fixed by the scripts that stand there:

- The account's script, which is the framework's, puts the controller
  it names at the input right after the account, and its successor is
  the one output bound to the account's input, with the same value
  (`the_account_and_its_controller_stand_together`,
  `outputs_cannot_be_added_removed_or_reordered` and
  `amounts_cannot_be_changed` in
  [`tests/adversarial.rs`](../tests/adversarial.rs)).
- A policy's script says what it asks for and where its successor
  stands. The fixture of [`tests/path.rs`](../tests/path.rs) asks for
  the output it names among the inputs, and its successor is the one
  output bound to its input, with the same value. For the
  recovery policy see
  [its `docs/controller.md`](../../policy-recovery/docs/controller.md).

## The order the library uses

The scripts fix few positions. Everything else is in the order the
signer chose, and the signature covers it in that order.
kaa-account's spend builder
([`crates/account/src/spend.rs`](../../account/src/spend.rs)) lays out a
`Spend` of this controller like this, with n
policies in its `path`. n is 0 when the account names the controller. In
a payment, and in every spend that changes no policy, k is 0. In a spend
that changes a policy, k is the number of policies after the first that come
back as they were: those stand in front of the account.

| Inputs | |
| --- | --- |
| 0 to k - 1 | the policies after the first that come back as they were, in the order of the path |
| k | the account (`Spend::account_index`) |
| k + 1 to n | the other policies, in the order of the path: the one the account names first (`Spend::policy_indexes` gives each policy's input) |
| 1 + n | the one-time-signature sigscheme that signs (`Spend::signer_index`) |
| 2 + n and on | the coins at the account's address (`Spend::first_free`) |
| then | KCC-20 token outputs the account holds: one transfer after another, the input that leads each transfer first |

In the builder's own order of outputs each successor stands at the
output with the index of its input. `Spend::output_order` puts the
outputs in any other order the caller gives, and each successor is
still bound to its input (`Spend::output_index` says where it stands).
The builder refuses an order that is no order of its outputs, and one
that changes the order of a token transfer's outputs.

| Outputs, in the builder's own order | |
| --- | --- |
| k | the account's successor, with the value it had. Its script names the controller the account named, or `next_controller` where the spend gives one. |
| each policy's input | that policy's successor, with the value it had and the script the policy gives |
| 1 + n | the one-time-signature sigscheme's successor, with the value it had and the guard `previous` |
| 2 + n and on | payments and change |
| then | the token outputs of each transfer, in the same order as the transfers |

The policies in front of the account are for the recovery policy:
on its spend path it holds the input right before it, so it stands at
input 0 or right after a covenant input whose first authorized output
holds the script it had. In a repair
the policy right after the account comes back changed.

A spend can name further accounts that the same signature covers
(`Spend::beside`). Each stands right before the policy it names, with its
successor bound to its input, and the signing controller
then stands one input further back for each. Their coins follow the
account's. No test of this package names one. The other package does
(`one_key_chain_named_by_two_controllers_spends_from_both_accounts_in_one_transaction`
in its [`tests/pairing.rs`](../../policy-recovery/tests/pairing.rs)).

The layout of this package's tests, demo and benchmark is the one
with no policy: the account at input 0, the controller at input 1, the
coins from input 2, and the two successors at outputs 0 and 1
(`an_account_receives_at_its_address_and_pays_by_one_signature` in
[`tests/spend.rs`](../tests/spend.rs)).

The library's smallest spend has two inputs and two outputs: the
account, the controller and their successors. A `Spend` always holds
both, so it builds nothing smaller
(`the_smallest_spend_is_the_account_and_its_controller` in
[`tests/spend.rs`](../tests/spend.rs)).

**Tokens change nothing in the message.** To the signing hash a token
input is an input like any other: its outpoint and its sequence, zero.
A token output is an output like any other: the sompi it carries, the
token's script, which holds the KCC-20 state of the output, its amount
and its owner among it, and its covenant binding, which names the
token's covenant ID and the input that admits it. That is how one
signature fixes where tokens go.

A token that names the account ID asks for an input of the account's
lineage, and the account is one, wherever it stands. A token held at the
account's address names, in its own witness, the index of an input
locked to the address. The library points it at the first coin: input
2 when the account names the controller. That witness is not signed and
holds no secret.

## Behind policies

[`tests/path.rs`](../tests/path.rs) runs these layouts with a test
fixture as the policy. The controller that signs comes back as the
output bound to its input, in the builder's order at the output with
the index of its input, and so does every policy.

| Test | Inputs, in order |
| --- | --- |
| `the_controller_signs_from_behind_a_policy_it_does_not_know` | the account, the policy, the one-time-signature sigscheme, a coin |
| `the_controller_signs_from_behind_two_policies` | the account, the policy the account names, the policy that one names, the one-time-signature sigscheme, a coin |
| `a_token_moves_from_behind_a_policy` | the account, the policy, the one-time-signature sigscheme, a coin, a token |

The account asks for the first policy at the input right after it, input
1 here. Behind that the order is the library's. Neither the fixture nor this controller has a rule
about the input it stands at. With the two policies exchanged, the account
refuses and every other input passes
(`the_controller_signs_from_behind_two_policies`).

A repair that has the account in it is such a spend, with a recovery
policy on its recovery path among the policies. Such a policy comes back
under another script, and the library signs for one only when the spend
says `repair: true`. Its layouts are the
sibling package's subject: see
[its `docs/controller.md`](../../policy-recovery/docs/controller.md),
its
[`tests/signed_paths.rs`](../../policy-recovery/tests/signed_paths.rs)
and its
[`tests/signed_chain.rs`](../../policy-recovery/tests/signed_chain.rs).

## No bound

The script reads no input and no output by index but its own successor,
and the signing hash covers however many there are. So nothing in the
script bounds a transaction: the mass limits do. A spend of 32 inputs
and one of 14 outputs pass (`a_spend_of_more_than_sixteen_inputs_passes`
and `a_spend_of_more_than_eight_outputs_passes` in
[`tests/bounds.rs`](../tests/bounds.rs)), and so does a spend of 17
inputs and 9 outputs with three token inputs
(`a_spend_with_tokens_has_no_bound` in
[`tests/tokens.rs`](../tests/tokens.rs)). The controller's script units
stay about the same however large the spend
(`the_controller_runs_about_the_same_units_however_large_the_spend`).
See [measurements.md](measurements.md) for what a larger spend costs.

## Tags

Every hash this package tags carries one byte of its own. Each tag is a
private constant of [`src/ots.rs`](../src/ots.rs), and no two are the
same. It is spelled in the one Rust function that makes its hash. A
hash the script computes has a function of the same name in
[`contracts/ots.ag`](../contracts/ots.ag), with the same byte, for
other packages to import. The script itself writes the body of that
function out with its own arguments, and spells the tag there
(`every_tag_is_one_private_byte_spelled_in_its_two_functions_and_in_the_packages_script`
in [`tests/tags.rs`](../tests/tags.rs)). The two functions and the
script's expression of each give the same bytes
(`each_tagged_hash_gives_the_same_bytes_in_rust_in_its_argent_function_and_in_the_script`).
Nothing else spells the tag.
A format that changes gets a new byte, and a byte that is retired is
never used again. Other packages number their tags for themselves: the
same byte there means nothing here.

| Tag | Byte | Hashes | Rust | Argent |
| --- | --- | --- | --- | --- |
| `SPEND` | 0x01 | the digest a one-time key signs: `SPEND \|\| salt \|\| message` | `ots::spend_digest` | `spend_digest` |
| `LINK` | 0x02 | a guard: `LINK \|\| previous \|\| pk` | `ots::link` | `link` |
| `KEY` | 0x03 | the public key: `KEY \|\|` the 64 chain ends | `key_hasher`, through `SigningKey::public_key` and `verify` | `recover_key` |
| `START` | 0x04 | a chain start: keyed by the seed, `START \|\| index` | `SigningKey::start` | none, off chain |
| `NONCE` | 0x05 | the nonce key: keyed by the seed, `NONCE \|\| message` | `SigningKey::nonce_key` | none, off chain |
| `SALT` | 0x06 | one salt trial: keyed by the nonce key, `SALT \|\| attempt` | `salt` | none, off chain |

A chain step is BLAKE3 of the 32-byte value alone, with no tag, in
kaspa-ots-chain as here.

kaspa-ots-chain tags the same hashes with strings: `KOC2/msg` for the
digest, `KOC1/link`, `KOC1/pk`, `KOC1/start`, `KOC1/nonce` and
`KOC1/trial`. Its link rule and the order of every field are kept here.

Other domains of what this controller signs and runs, none of them this
package's:

| Domain | Used for | Defined by |
| --- | --- | --- |
| `TransactionSigningHash` | The key of the engine's signing hash, `m` | Rusty Kaspa's consensus |
| `BIP0340/challenge` | The challenge hash of both checks of the helper signature | BIP-340, in the script engine |

The signing journal derives keys and tags off chain under readable
domains that carry the package's full name and the version of its
format, such as `kaa-sigscheme-ots/v1/wallet/slot`. They never appear
on chain. Its file starts with `kaa-sigscheme-ots/v1/wallet`. See
[wallet.md](wallet.md#file-layout).
