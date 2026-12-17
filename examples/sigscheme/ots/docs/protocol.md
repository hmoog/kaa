# Protocol

The rules and the exact bytes of the one-time-signature sigscheme. The
script is [`contracts/sigscheme.ag`](../contracts/sigscheme.ag).
[`src/one_time_signature.rs`](../src/one_time_signature.rs) and
[`src/spend_message.rs`](../src/spend_message.rs), with the files of
their types, compute the same bytes off chain. `||` is concatenation,
and a tag of this crate is one byte, written as its name in capitals
([Tags](#tags)).

## The one-time signature

The signature is WOTS+C, the one-time signature of SPHINCS+C
("SPHINCS+C: Compressing SPHINCS+ With (Almost) No Cost",
<https://eprint.iacr.org/2022/778>, section 5). The script engine
verifies it, with the opcode `OpWotsC`: the script hands the opcode the
signature, a message hash and the public key. The format is the
opcode's, as `kaspa-txscript` has it in Rusty Kaspa's branch `pq`
([pinned versions](../../../../docs/building.md#pinned-versions)), in
its `src/opcodes/wots_c.rs`.

| Parameter | Value |
| --- | --- |
| Hash | BLAKE3, keyed, 32-byte output |
| Chains | 52, one for each 5-bit digit of the challenge |
| Chain end | 31 steps |
| Digit sum | 806 |
| Public seed | 32 bytes |
| Counter | 32 bytes |
| Signature | the public seed, 52 chain values of 32 bytes and the counter: 1,728 bytes |
| Public key | 32 bytes |

Every hash of the opcode is keyed BLAKE3 under a key that BLAKE3 derives
from a context string, and for a chain step from two more bytes:

```
key(context, x) = BLAKE3 in its key derivation mode, of the context and the key material x

digest    = BLAKE3( SPEND || message )                              the message hash
challenge = BLAKE3_keyed( key("Kaspa WOTS+C BLAKE3 message key v1", nothing),
                          public seed || digest || counter )
digit i   = bits 5i to 5i + 4 of the challenge, the most significant bit first
            digit 51 is the last bit of the challenge and four zero bits
step j of chain i:
    x  ->  BLAKE3_keyed( key("Kaspa WOTS+C BLAKE3 chain key v1", i || j), public seed || x )
                                                                    i and j as one byte each
value i   = chain start i after steps 0 to digit i - 1
end i     = value i after steps digit i to 30
pk        = BLAKE3_keyed( key("Kaspa WOTS+C BLAKE3 compression key v1", nothing),
                          public seed || end 0 || ... || end 51 )   the one-time public key

signature = public seed || value 0 || ... || value 51 || counter
```

The signer tries counters, as 32-byte big-endian numbers from zero up,
until the digits of the challenge sum to 806. The fixed sum takes the
place of the checksum chains of WOTS+: another challenge with the same
sum has a smaller digit somewhere, and opening that chain there takes a
preimage of a chain step. The signer derives every chain start and the
public seed from the key's 32-byte seed in keyed BLAKE3:

```
start i     = BLAKE3_keyed( seed, START || i )                      i as one byte
public seed = BLAKE3_keyed( seed, SEED )
```

The message hash, the two derivations from the seed and the order in
which counters are tried are this crate's own. The rest is the opcode's.

`OpWotsC` fails the script if the signature is not 1,728 bytes or the
message hash or the public key is not 32 bytes. It gives false if the
digits do not sum to 806 or the chain ends do not give the public key,
and the script requires true. `Signature::verify` is the same check in
the library.

## The key chain

```
link(a, pk) = BLAKE3( LINK || a || pk )

guard of the last key  = link(zero, pk of the last key)
guard of key i         = link(guard of key i + 1, pk of key i)
```

The sigscheme holds one guard. A spend gives `previous`, the guard that
follows, a one-time public key `pk` and a signature that verifies under
it. The script accepts if

```
link(previous, pk) == guard     or     link(zero, pk) == guard
```

and the sigscheme comes back holding `previous`. For every key but the
last, the first branch fixes `previous` to the chain's next guard. The
last key's guard commits to zero, so its spend may install any guard,
the head of a fresh chain. That guard is part of the message the key
signs, and it must be nonzero and differ from the current guard. The
link rule is the one of
[kaspa-ots-chain](https://github.com/michaelsutton/kaspa-ots-chain),
with a tag of this crate's own.

## The witness

```
authorize(caller_ref, account_input, previous, pk, signature)
```

| Argument | Size | Meaning |
| --- | --- | --- |
| `caller_ref` | 2 bytes | The [reference](../../../../core/account/README.md#the-caller-reference) to whatever names the sigscheme: the account, or the policy in front of it. Every controller's entry takes it first. The script does not read it. |
| `account_input` | integer | The input at which the account stands. Its covenant ID goes into the message. |
| `previous` | 32 bytes | The guard the sigscheme holds afterwards. The name is kaspa-ots-chain's: the chain is built from its last key backwards, so the guard that comes next was built before. |
| `pk` | 32 bytes | The one-time public key the guard commits to. |
| `signature` | 1,728 bytes | The signature as `OpWotsC` takes it: the public seed, the 52 chain values and the counter. |

The signature script holds, in this order:

```
push(caller_ref) || push(account_input) || push(previous) || push(pk) || push(signature) || push(dispatch tag) || push(script)
```

`push(x)` is the engine's canonical data push, and `push(caller_ref)`
the three bytes the caller compares: the opcode that pushes two bytes,
then the two. The dispatch tag is the four bytes by which the compiled
script selects its entry, and the script is the compiled script with its
state. The compiled script checks the length of each fixed-size argument
on entry. `Ots::signature_script` builds the witness. With the account
at input 0 it is 2,049 bytes.

## The message

The one-time key signs 160 bytes:

```
sigscheme ID || account ID || guard || previous || m
     32             32          32        32       32
```

| Bytes | Field | Where the script takes it |
| --- | --- | --- |
| 0 to 31 | sigscheme ID | The covenant ID of the input the script runs at. Nonzero. |
| 32 to 63 | account ID | The covenant ID of input `account_input`. Nonzero. In a spend of an account that is the account ID. |
| 64 to 95 | guard | The sigscheme's state. |
| 96 to 127 | previous | The witness. |
| 128 to 159 | `m` | The engine's signing hash of this input, from `OpSigHash`. See [`m` is the transaction](#m-is-the-transaction). |

The message holds no tag: the message hash puts the spend tag in front
of it. In the library the message is `SpendMessage`, with the fields
`controller_id`, `account_id`, `guard`, `previous` and `sighash`.
`SpendMessage::bytes` refuses a zero word in the first four fields and a
`previous` equal to the guard.

## `m` is the transaction

### The engine's signing hash

```
m = the engine's Schnorr signing hash of the sigscheme's input, hash type "all" (0x01)
```

It is the hash `OpCheckSig` checks a Schnorr signature against:
`calc_schnorr_signature_hash` in `kaspa-consensus-core` 2.3.0, a
BLAKE2b-256 hash keyed with `TransactionSigningHash`. For a transaction
of version 1 and hash type "all" it covers, in this order:

| Part | What of it |
| --- | --- |
| The version | two bytes |
| Every input | its outpoint, through one hash over all outpoints |
| Every input | its sequence, through one hash over all sequences |
| The sigscheme's own input | its outpoint, the script it spends (version and bytes), its amount and its sequence |
| Every output | its value, its script (version and bytes), whether it has a covenant binding, and the binding's authorizing input and covenant ID, through one hash over all outputs |
| The lock time, the subnetwork and the gas | as they stand |
| The payload | a hash of it, zero for an empty payload on the native subnetwork |
| The hash type | one byte, 0x01 |

It leaves out:

- the amount and the script of every other input. The outpoint of each
  is covered, and the transaction that created it commits to both;
- the signature scripts of the inputs;
- the compute budget of each input and the transaction's storage mass
  commitment.

### How the script takes it

The script takes `m` from the engine, with the opcode `OpSigHash` and
the hash type as a literal of the script:

```
m = OpSigHash(0x01)
```

`OpSigHash` takes one byte, a hash type, and pushes the Schnorr signing
hash of the input the script runs at for that type: the hash above. A
witness holds no hash and no hash type, so it cannot offer a hash of
another transaction, or one that leaves part of the transaction out.

`OpSigHash` is an opcode of Rusty Kaspa's branch `pq`, as `OpWotsC` is.
No release of Kaspa holds either, and the branch activates them on
testnet 14 and on no other network.

From there the chain is direct. The one-time key signs a message that
ends in `m`, and `m` covers every input by its outpoint and every output
of the transaction. So a signature fixes the whole transaction, as far
as BLAKE2b-256 keyed with `TransactionSigningHash` is collision
resistant. The fields the script does not read itself (the version, the
subnetwork, the gas, the payload and the lock time) are fixed the same
way.

### In the library

`Spend` of kaa-devkit-argent computes `m` with the engine's own
function (`TransactionExt::signing_hash` of kaa-devkit-wallet), at the
input of the sigscheme, over the transaction the Argent runtime is
building: without witnesses, compute budgets and storage mass
commitment. The hash covers none of the three, so the finished
transaction has the same `m`, and `OpSigHash` gives the sigscheme's
script that hash when the transaction runs. `m` is per input: two
sigschemes in one transaction sign two different hashes.

## The rules of the script

The one entry, `authorize`, in order:

1. reads the covenant ID of its own input and requires it nonzero;
2. requires `previous` nonzero and different from the guard: a key signs
   once, so the guard moves on;
3. reads the covenant ID of input `account_input` and requires it
   nonzero. Whatever stands there is the account the signature is for;
4. takes `m`, the engine's signing hash of its own input
   ([`m` is the transaction](#m-is-the-transaction));
5. forms the message and its hash, and requires that `OpWotsC` verifies
   `signature` over that hash under `pk`;
6. checks `pk` against the guard with the link rule
   ([The key chain](#the-key-chain));
7. returns exactly one successor, the output bound to its input, with
   the guard `previous`. Its value is whatever the key signed.

The script fixes no input and no output for itself. Its successor is the
one output bound to its input, wherever the key signed it, and the
account's input is whatever the witness names. The account's script is
what requires the controller it names among the inputs, with the
reference to the account at the start of its witness, and behind
policies each asks the next the same way. The sigscheme answers every
caller: its signature covers the successor of whatever asks. The script
reads no other input or output, and the signing hash covers as many as
the transaction has: nothing in the script bounds a transaction, the
mass limits do.

The script computes two tagged hashes itself, the message hash and the
guard, with the tags of `src/one_time_signature.rs`. It is one file and
imports nothing.

## Tags

Every hash this crate tags carries one byte of its own. Each tag is a
private constant of `src/one_time_signature.rs`, spelled in the one Rust
function that makes its hash, in one of its types under
`src/one_time_signature/`. A hash the script computes is written out in
`contracts/sigscheme.ag` with the same byte. A format that changes gets
a new byte, and a retired byte is never used again. Other crates number
their tags for themselves.

| Tag | Byte | Hashes | Rust | In the script |
| --- | --- | --- | --- | --- |
| `SPEND` | 0x07 | the message hash a key signs: `SPEND \|\| message` | `Signature::spend_digest` | once |
| `LINK` | 0x02 | a guard: `LINK \|\| previous \|\| pk` | `SigningKey::link` | twice: over the guard that follows and over zero |
| `START` | 0x08 | a chain start, keyed by the seed: `START \|\| i` | `SigningKey::start` | no |
| `SEED` | 0x09 | the public seed, keyed by the seed: `SEED` | `SigningKey::public_seed` | no |

The bytes 0x01 and 0x03 to 0x06 are retired. They tagged the hashes of a
signature that this crate verified in script.

The hashes of WOTS+C carry no tag of this crate. Their domains are the
opcode's: the three contexts BLAKE3 derives their keys from
([The one-time signature](#the-one-time-signature)). One more domain
enters what the sigscheme checks: `TransactionSigningHash`, the key of
the engine's signing hash. The signing journal derives its keys off
chain under domains of its own ([File layout](wallet.md#file-layout)).
