# Protocol: the state, the witness and what one signature covers

This is the exact encoding. The script is
[`contracts/sigscheme.ag`](../contracts/sigscheme.ag),
and the Silverscript the pinned compiler makes of it is
[`contracts/generated/SigScheme.sil`](../contracts/generated/SigScheme.sil).
[`src/signing.rs`](../src/signing.rs) computes the same commitment and
the same signing hash off chain.

`||` is concatenation. `KEY` is this package's one tag, the byte 0x01.

## The state

```
commitment = BLAKE3( KEY || key )
```

| Part | Bytes | Meaning |
| --- | ---: | --- |
| `KEY` | 1 | The byte 0x01, the tag of the commitment. It is a private constant of [`src/signing.rs`](../src/signing.rs), spelled once, in `commitment`. The same byte is spelled once in `key_commitment` of [`contracts/commitment.ag`](../contracts/commitment.ag), for other packages to import, and once in the script, which writes the body of `key_commitment` out (`the_tag_is_one_private_byte_spelled_in_its_two_functions_and_in_the_packages_script` in [`tests/generated.rs`](../tests/generated.rs)). |
| `key` | 32 | The BIP-340 x-only public key that spends the controller next. |
| `commitment` | 32 | The whole BLAKE3 output, not truncated. It is the controller's state and its only field. |

In the library it is `commitment(key)`, and
`SchnorrMaskedState::of_key(key)` is the state that holds it. The
script's own expression gives the same bytes: a controller that holds
the library's commitment of a key is spent with that key. So does
`key_commitment`, run in a fixture
(`the_script_and_key_commitment_make_the_commitment_the_library_makes`
in [`tests/spend.rs`](../tests/spend.rs)).

The output is P2SH. Its script is the hash of the compiled script with
the commitment in it, so no byte of an opening is the key
(`the_opening_holds_the_commitment_and_not_the_key` in
[`tests/spend.rs`](../tests/spend.rs)).

## The witness

A witness is the signature script of the controller's input. It holds
five pushes, in this order:

```
push(key) || push(signature) || push(next_commitment) || push(dispatch tag) || push(script)
```

| Argument | Bytes | Meaning |
| --- | ---: | --- |
| `key` | 32 | The x-only public key. Its commitment must be the one the controller holds. |
| `signature` | 64 | A BIP-340 signature by `key` over the engine's signing hash of this input. The witness carries no hash type byte. The script appends 0x01. |
| `next_commitment` | 32 | The commitment the successor holds. It must differ from the current one. |

The dispatch tag is four bytes by which a compiled script tells its
entries apart. The compiler assigns it. The script is the compiled
script with the commitment in it, 163 bytes. The library builds the
witness with `SchnorrMasked::unlock`, and `Spend::assemble`
builds it through the Argent runtime.
`the_witness_is_the_layout_the_protocol_document_gives` in
[`tests/spend.rs`](../tests/spend.rs) parses the witness of a payment
into these five pushes, checks each, checks that the script hashes to
the controller's output script, and checks that the two ways give the
same bytes.

The compiled script checks the length of each argument on entry: 32, 64
and 32 bytes. A signature of another length is refused there, before
the signature check (`signatures_of_the_wrong_length_are_refused` in
[`tests/adversarial.rs`](../tests/adversarial.rs), and
`the_compiler_checks_each_argument_and_hands_the_signature_check_the_type_byte_all`
in [`tests/generated.rs`](../tests/generated.rs), which finds the
three checks in the compiled script).

A witness that spends the controller reveals `key`. It names the next
key only by its commitment
(`the_installing_witness_carries_the_commitment_and_the_spending_witness_the_key`
in [`tests/spend.rs`](../tests/spend.rs)).

## What is signed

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
| The payload | a hash of it, zero on the native subnetwork with an empty payload |
| The hash type | one byte, 0x01 |

This is the same hash the one-time-signature sigscheme of
kaa-sigscheme-ots takes as its `m`. Here a BIP-340 signature by the
revealed key is checked against it directly, with no message of the
package's own around it.

It does not cover:

- the amount and the script of any other input. The outpoint of each is
  covered, and the transaction that created an outpoint commits to its
  amount and script
  (`the_signing_hash_leaves_out_the_amounts_of_the_other_inputs` in
  [`tests/adversarial.rs`](../tests/adversarial.rs));
- the signature scripts of the inputs, the witnesses;
- the compute budget of each input, and the transaction's storage mass
  commitment.

So the signature covers the account's input by its outpoint and the
account's successor at output 0 by its value, its script and its
covenant binding, without the script reading the account. It covers
every coin, every policy on a path and the controller's own successor
the same way. [security.md](security.md#what-the-signing-hash-binds)
lists the tests.

The library computes `m` with that function (kaa-account's
`spend::signing_hash`), at the
index of the controller (`Spend::signer_index`), over the transaction
the spend makes without witnesses, compute budgets and storage mass
(`Spend::unsigned`). None of the three is in the hash, so the assembled
transaction has the same `m`
(`the_signing_hash_is_the_same_after_budgets_and_storage_mass_are_committed`
in [`tests/spend.rs`](../tests/spend.rs)). `Spend::assemble` checks it
again over the assembled transaction and refuses with kaa-account's
`TransactionChanged` if it differs. `m` is per input: a
signature over the hash of another input of the same transaction is
refused
(`a_signature_made_for_another_transaction_is_refused` in
[`tests/adversarial.rs`](../tests/adversarial.rs)).

`MaskedSignature::sign(secret, m)` signs with BIP-340 and no auxiliary
randomness, so the same key and the same `m` always give the same 64
bytes, and `Spend::sign` does so over the spend's `m`. `m` is a
kaa-account `SigningHash`, which only a spend's checks give. Keys come
from the caller. `public_key(secret)` gives the x-only key to commit to.

### The hash type is the script's

```
OpCheckSig( signature || 0x01, key )
```

The script appends the byte 0x01 itself. A signature over the hash under
"none", "single" or any type with "anyone can pay" is refused, and a
witness that brings a type byte of its own makes the signature 65 bytes,
which the length check refuses on entry
(`a_witness_cannot_choose_a_weaker_hash_type` in
[`tests/adversarial.rs`](../tests/adversarial.rs)). The compiled script
holds one `OpCheckSig`, handed the signature with 0x01 appended and the
key, and followed by `OpVerify`. It holds no other signature opcode
(`the_compiler_checks_each_argument_and_hands_the_signature_check_the_type_byte_all`
in [`tests/generated.rs`](../tests/generated.rs)).

## The rules, in the order the script checks them

| # | Rule |
| ---: | --- |
| 1 | The key is the one the commitment was made of. |
| 2 | The signature is by that key over the engine's signing hash of this input, hash type "all". |
| 3 | The next commitment is not the current one. |
| 4 | The successor keeps the controller's value. |

As the source spells them, in the same order:

```
require(blake3(byte[](byte[1](0x01) + key)) == commitment);
require(checkSig(sig(byte[65](byte[](signature + byte[1](0x01)))), pubkey(key)));
require(next_commitment != commitment);
require(next.value == self.value);
```

The compiler adds, for `emits next: SigScheme`, that this
input admits exactly one output and that the output holds this script
with `next_commitment` as its state. That output is the one bound to
this input, at any index: the script has no rule about where it stands
(`the_successor_stands_where_the_key_signed_it` in
[`tests/necessity.rs`](../tests/necessity.rs)). Before the rules it
checks the length of each argument. Each of the four rules is removed in
a copy in
[`tests/necessity.rs`](../tests/necessity.rs), and
[security.md](security.md#each-rule-and-what-it-stops) says what then
gets through.

## What the script fixes

| What | Value |
| --- | --- |
| The controller | any input |
| Its successor | exactly one output bound to the controller's input, at any output |
| The successor's value | the controller's own |
| The successor's script | this script with the commitment `next_commitment` |
| `next_commitment` | not the current commitment, and nothing else |
| `key` | 32 bytes whose commitment is the one held |
| `signature` | 64 bytes, a BIP-340 signature by `key` that passes against the engine's signing hash under "all" |

The script reads no other input and no output but its own successor. It
reads no covenant ID, asks for no other output among the inputs and has
no loop (`the_script_reads_no_account_and_no_other_input` in
[`tests/generated.rs`](../tests/generated.rs)). It passes at input 0
with no account in the transaction
(`the_controller_reads_no_account_and_signs_with_none_in_the_transaction`
in [`tests/spend.rs`](../tests/spend.rs)). Where the account stands is
the account's own rule: at any input, with its controller right after
it. The library puts the account at input 0, except in a repair
through a lower level (see [below](#the-order-the-library-uses)).

The version, the subnetwork, the gas, the payload and the lock time are
not rules of the script. Each is in the signing hash, as the table above
reads from `calc_schnorr_signature_hash`, so each is what the key
signed. No test here changes one of them after signing. The library builds every spend at version 1 on the
native subnetwork, with no gas and no payload.

`next_commitment` is compared with the current commitment and with
nothing else. The script holds no history, so the commitment of a key
that an earlier spend revealed is not refused
(`the_script_holds_no_history_so_a_wallet_can_reinstall_a_key_revealed_earlier`
in [`tests/spend.rs`](../tests/spend.rs)). See
[security.md](security.md#the-script-holds-no-history). The library
refuses the current commitment as well, and zero, before anything is
signed (`the_same_commitment_again_is_refused`,
`the_library_checks_what_it_is_handed`). An older one it cannot tell.

## The order the library uses

kaa-account's spend builder, which [`src/spend.rs`](../src/spend.rs)
uses with this controller as the sigscheme, builds a `Spend` like this,
with n policies in its `path`. n is 0 when the account names the
controller.

| Inputs | |
| --- | --- |
| 0 | the account |
| 1 to n | the policies of the path, in order: the one the account names first |
| 1 + n | the masked Schnorr sigscheme (`Spend::signer_index`) |
| 2 + n and on | the coins at the account's address (`Spend::first_free`) |

In the builder's own order of outputs each successor stands at the
output with the index of its input. `Spend::output_order` puts the
outputs in any other order the caller gives, and each successor is
still bound to its input (`Spend::output_index` says where it stands).

| Outputs, in the builder's own order | |
| --- | --- |
| 0 | the account's successor, with the value it had. Its script names the controller the account named, or `next_controller` where the spend gives one. |
| 1 to n | each policy's successor at the index of its input, with the value it had and the script the policy gives |
| 1 + n | the controller's successor, with the value it had and `next_commitment` |
| 2 + n and on | `outputs`: payments and change |

The tests, the measurement and most of this package's documents use the
layout with no policy: the account at input 0, the controller at input 1,
the coin at input 2, and the two successors at outputs 0 and 1
(`an_account_receives_at_its_address_and_pays_by_one_signature` in
[`tests/spend.rs`](../tests/spend.rs)).
[`tests/composition.rs`](../tests/composition.rs) puts one recovery
policy of kaa-policy-recovery on the path, so the controller
stands at input 2, and in one test two, below.

The policies stand in the order of the path, except in a spend that
changes a policy: there every later policy that comes back unchanged stands
in front of the account, from input 0 on, and the account behind them.
A policy that holds the input before it, as the spend path of a
recovery policy does, cannot stand right after a policy that comes
back changed, and in front of the account it holds nothing. So a repair
through a lower level is built: the second level at input 0, the
account at input 1, the first level at input 2 and the controller at
input 3 (`a_repair_through_a_lower_level_passes` in
[`tests/composition.rs`](../tests/composition.rs)). This is the layout
of kaa-sigscheme-ots, which the builder now gives every signing
library. `Spend::account_index`, `Spend::policy_indexes` and
`Spend::signer_index` say where each part stands.

Token transfers, where a spend has them, follow: the token inputs after
the coins and the token outputs after the other outputs. A token input
or output is an input or an output like any other to the signing hash,
so the signature covers it (`one_signature_moves_kas_and_tokens` in
[`tests/tokens.rs`](../tests/tokens.rs)).

## Tags

This package tags one hash. Its tag is one byte of its own, spelled in
the one function that makes the hash in Rust and in the one that makes
it in Argent. A format that changes gets a new byte, and a byte that is
retired is never used again. Other packages number their tags for
themselves: the one-time-signature sigscheme uses 0x01 too, for another
hash.

| Tag | Byte | Hashes | Rust | Argent |
| --- | --- | --- | --- | --- |
| `KEY` | 0x01 | the commitment to a key: `KEY \|\| key` | `commitment` in [`src/signing.rs`](../src/signing.rs) | `key_commitment` in [`contracts/commitment.ag`](../contracts/commitment.ag) |

The tag was the 23-byte string `KAA1/masked-schnorr/key` before.

Other domains of what this controller signs, none of them this
package's:

| Domain | Used for | Defined by |
| --- | --- | --- |
| `TransactionSigningHash` | The key of the engine's signing hash `m` | Rusty Kaspa's consensus |
| `BIP0340/challenge`, `BIP0340/aux`, `BIP0340/nonce` | The signature | BIP-340, in the script engine and in `secp256k1` |
