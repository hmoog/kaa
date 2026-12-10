# Protocol: the state, the witness and what one signature covers

This is the exact encoding. The script is
[`contracts/sigscheme.ag`](../contracts/sigscheme.ag).
The library in [`src/`](../src/README.md) builds the same bytes off
chain. A test is named with its file under [`tests/`](../tests/README.md).

`||` is concatenation.

## The state

```
key        32 bytes        an x-only public key, as BIP-340 takes it
```

That is all a Schnorr sigscheme holds. Its output script is the P2SH
of the compiled script with the key in it
(`Schnorr::script`). Another key is another
output script
(`the_controller_is_opened_as_one_output_that_holds_its_key` in
`spend.rs`).

The script holds whatever 32 bytes it is given. The library does not:
it opens no controller for bytes that are no x-only public key of
secp256k1, takes no opening of one for a controller
(`a_controller_is_opened_only_for_an_x_only_key` in `successor.rs`), and
signs no spend that installs such bytes as the next key. Built past the
library, a spend installs 32 bytes of zero, which are no x coordinate of
a point on the curve, like a key. After that the engine refuses every
signature for the controller with an error about the key, and the
controller and an account that names it are frozen
(`a_next_key_that_is_no_key_is_installed_and_then_nothing_signs` in
`successor.rs`). That is the split
[kaa-account's guide](../../account/docs/types.md#a-wrong-name-is-not-caught)
describes: no rule against a developer's mistake in the script, every
mistake the library can detect refused off chain.

## The witness

The script is a P2SH script with one entry:

```
authorize(signature, next_key)
```

| Argument | Type | Meaning |
| --- | --- | --- |
| `signature` | 64 bytes | A BIP-340 signature by `key` over the engine's signing hash of this input, without a hash type byte. |
| `next_key` | 32 bytes | The key the successor holds. It may be `key` itself. |

A witness is the signature script of the controller's input. It holds,
in this order:

```
push(signature) || push(next_key) || push(dispatch tag) || push(script)
       64               32                  4                 137
```

`push(x)` is the script engine's canonical data push of `x`. The
dispatch tag is four bytes by which a compiled script finds its entry.
The compiler assigns it. The script is the compiled script with the key
in it, 137 bytes, and its P2SH is the controller's output script. The
witness is 242 bytes, and it holds no hash type byte, no covenant ID and
no index (`the_witness_holds_the_signature_the_next_key_and_the_script`
in `spend.rs`). `Schnorr::unlock` builds it.

The compiled script checks the length of `signature` on entry, before
the signature check. None, one byte, 63 bytes, 65 bytes and 128 bytes
are each refused, the owner's own good signature with the type byte for
"all" appended among them
(`signatures_of_the_wrong_length_are_refused` in `refusals.rs`, and
`the_compiler_emits_one_signature_check_with_the_type_byte_appended` in
`generated.rs`, which finds the check in the compiled script).

## What is signed

```
m = the engine's Schnorr signing hash of the controller's input, hash type "all" (0x01)
```

It is the hash `OpCheckSig` checks a Schnorr signature against:
`calc_schnorr_signature_hash` in `kaspa-consensus-core` 2.1.0, a
BLAKE2b-256 hash keyed with `TransactionSigningHash`. The library takes
it with that function (kaa-account's `spend::signing_hash`,
`Spend::signing_hash`) over the
transaction without witnesses, compute budgets and storage mass
(`Spend::unsigned`). With hash type "all" it covers:

| Part | What of it |
| --- | --- |
| The version | as it stands |
| Every input | its outpoint and its sequence |
| The controller's own input | its outpoint, the script it spends (a P2SH hash that commits to `key`), its amount and its sequence |
| Every output | its value, its script, whether it has a covenant binding, and the binding's authorizing input and covenant ID |
| The lock time, the subnetwork, the gas, the payload | as they stand |
| The hash type | one byte, 0x01 |

The parts and their order are given in full in the one-time-signature
sigscheme's
[protocol.md](../../sigscheme-ots/docs/protocol.md#m-the-engines-signing-hash),
which checks a helper signature against the same hash.

It does not cover the amounts and the scripts of the other inputs
(their outpoints are covered, and the transaction that created an
outpoint commits to both), the witnesses, the compute budget of each
input and the storage mass commitment. None of the last three is in the
hash, so the assembled transaction has the hash that was signed
(`signing_is_deterministic_and_the_hash_survives_assembly` in
`spend.rs`). `Spend::assemble` checks that again and refuses with
`TransactionChanged` if the transaction it built has another hash.

The account's input is covered by its outpoint and the account's
successor at output 0 like every output. That is how the signature
binds the account without the script naming it: see
[security.md](security.md#the-signature-binds-the-account-without-the-script-reading-it).

## The signature check

```
OpCheckSig(signature || 0x01, key)        against the engine's signing hash of this input, hash type "all"
```

The script appends the type byte 0x01 itself. The witness carries 64
bytes, and the length check refuses 65, so a witness cannot choose a
weaker hash type (`a_witness_cannot_choose_a_weaker_hash_type` in
`refusals.rs`). The compiled script holds this one `OpCheckSig` and no
other signature opcode
(`the_compiler_emits_one_signature_check_with_the_type_byte_appended`).

The library signs with BIP-340 and no auxiliary randomness
(`Spend::sign`, through the `Signer` trait), so the same key over the
same transaction gives the
same 64 bytes (`signing_is_deterministic_and_the_hash_survives_assembly`).
The key comes from the caller as a `secp256k1::Keypair`. The library
holds none.

## Tags

This controller adds no tag and no message of its own. The key signs
`m` itself. The tags in play are the engine's and BIP-340's:

| Tag | Used for | Defined by |
| --- | --- | --- |
| `TransactionSigningHash` | The key of the engine's signing hash, `m` | Rusty Kaspa's consensus |
| `BIP0340/challenge` | The challenge hash of the signature check | BIP-340, in the script engine |

`m` is per input: it covers the outpoint of the input it is made for and
the script that input spends. A signature for this controller's input is
therefore good for no other input, of this transaction or of another,
whatever else the same key locks.

## What the script fixes

| Rule | Value |
| --- | --- |
| The controller | any input |
| Its successor | exactly one output bound to the controller's input, at any output |
| The successor's value | the controller's own |
| The successor's script | this script with `next_key` |
| `signature` | 64 bytes, BIP-340 by `key`, checked against the engine's signing hash of this input under hash type "all" |
| `next_key` | any 32 bytes, `key` itself included |
| Input 0, the account | not read |

"Exactly one" and "this script" are written by the compiler for
`emits next: SigScheme` and stand in the generated Silverscript,
not in the source
([`contracts/generated/SigScheme.sil`](../contracts/generated/SigScheme.sil)).

The version, the subnetwork, the gas, the payload, the lock time and
every other input and output are not rules of the script. Each is in
the signing hash, so each is what the key signed. The library builds
every spend at version 1 on the native subnetwork, with no gas and no
payload, and with the lock time the spend gives
(`a_lock_time_is_signed_and_carried` in `spend.rs`).

There is no rule about position. The successor is the one output bound
to the controller's input, wherever the key signed it
(`the_successor_stands_where_the_key_signed_it` in `necessity.rs`). The
script has no rule about the input it stands at either. It passes at
input 1 beside an account that names it, at input 2 behind a recovery policy
(`a_payment_passes_with_the_controller_as_the_spend_controller` in
`composition.rs`), and at input 0 or 1 with no account in the
transaction (`the_script_reads_no_account` in `binding.rs`).

## The order the library uses

kaa-account's spend builder, which [`src/spend.rs`](../src/spend.rs)
uses with this controller as the sigscheme, builds a `Spend` like this,
with n policies in its `path`. n is 0 when the account names the
controller.

| Inputs | |
| --- | --- |
| 0 | the account |
| 1 to n | the policies of the path, in order: the one the account names first |
| 1 + n | the Schnorr sigscheme that signs (`Spend::signer_index`) |
| 2 + n and on | the coins at the account's address (`Spend::first_free`) |

In the builder's own order of outputs each successor stands at the
output with the index of its input. `Spend::output_order` puts the
outputs in any other order the caller gives, and each successor is
still bound to its input (`Spend::output_index` says where it stands).

| Outputs, in the builder's own order | |
| --- | --- |
| 0 | the account's successor, with the value it had. Its script names the controller the account named, or `next_controller` where the spend gives one. |
| 1 to n | each policy's successor at the index of its input, with the value it had and the script the policy gives |
| 1 + n | the Schnorr sigscheme's successor, with the value it had and `next_key` |
| 2 + n and on | payments and change |

The tests with no path have the account at input 0, the controller at
input 1 and the coin at input 2
(`an_account_pays_by_one_schnorr_signature` in `spend.rs`). The tests
with one policy have the account at input 0, a recovery policy at
input 1, the Schnorr sigscheme at input 2 and the coin at input 3
(`a_payment_passes_with_the_controller_as_the_spend_controller` and
`a_repair_passes_with_the_controller_as_the_recovery_controller` in
`composition.rs`).

The policies stand in the order of the path, except in a spend that
changes a policy: there every later policy that comes back unchanged stands
in front of the account, from input 0 on, and the account behind them.
A policy that holds the input before it, as the spend path of a
recovery policy does, cannot stand right after a policy that comes
back changed, and in front of the account it holds nothing. So a repair
through a lower level is built: the second level at input 0, the
account at input 1, the first level at input 2 and the Schnorr
sigscheme at input 3
(`a_repair_through_a_lower_level_passes` in `composition.rs`). This is
the layout of kaa-sigscheme-ots, which the builder now gives every
signing library. `Spend::account_index`, `Spend::policy_indexes` and
`Spend::signer_index` say where each part stands.

The library's smallest spend is the account and the controller with
their two successors. The scripts accept it. It pays no fee, and
`Spend::prove` refuses it
(`the_smallest_spend_is_the_account_and_its_controller` in `spend.rs`).

Token transfers, where a spend has them, follow: the token inputs after
the coins and the token outputs after the other outputs. The script
needs nothing for tokens, because the signing hash covers a token input
and a token output like any other
(`one_signature_moves_kas_and_tokens` in `tokens.rs`).
