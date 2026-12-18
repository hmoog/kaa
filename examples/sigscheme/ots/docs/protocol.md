# Protocol

The rules and the exact bytes of the one-time-signature sigscheme. The
script is [`contracts/sigscheme.ag`](../contract/contracts/sigscheme.ag).
[`contract/src/signature.rs`](../contract/src/signature.rs), with the
files of its types, computes the same bytes off chain. `||` is
concatenation.

## The one-time signature

The signature is WOTS+C, the one-time signature of SPHINCS+C
("SPHINCS+C: Compressing SPHINCS+ With (Almost) No Cost",
<https://eprint.iacr.org/2022/778>, section 5). The script engine
verifies it, with the opcode `OpWotsC`: the script hands the opcode the
signature, the 32 bytes it is over and the public key. The format is the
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

m         = the 32 bytes a key signs                                ([What the key signs](#what-the-key-signs))
challenge = BLAKE3_keyed( key("Kaspa WOTS+C BLAKE3 message key v1", nothing),
                          public seed || m || counter )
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
start i     = BLAKE3_keyed( seed, 0x08 || i )                       i as one byte
public seed = BLAKE3_keyed( seed, 0x09 )
```

The two derivations from the seed and the order in which counters are
tried are this crate's own. The rest is the opcode's.

`OpWotsC` fails the script if the signature is not 1,728 bytes or the
signed bytes or the public key are not 32 bytes. It gives false if the
digits do not sum to 806 or the chain ends do not give the public key,
and the script requires true. `Signature::verify` is the same check in
the library.

## The public key

The sigscheme's state is one word, `public_key`: the public key of the
one-time key that signs next. A spend gives a signature and
`next_public_key`, what the sigscheme holds afterwards. The script
accepts if the signature verifies under `public_key`, and the sigscheme
comes back holding `next_public_key`.

The script has no rule about `next_public_key`. It is whatever the key
signs, with the successor that holds it. A wallet makes its keys in
advance and holds itself to their order, its key chain: the signing
journal signs only for the chain's next public key, and lets only the
last key of a chain install the head of another one
([the journal](journal.md)).

So two values are a wallet's to avoid, and the library refuses both. A
public key that stays in place would have its key sign a second time.
And a word that is no key's public key, zero among them, is never signed
for again.

## The witness

```
authorize(caller_ref, next_public_key, signature)
```

| Argument | Size | Meaning |
| --- | --- | --- |
| `caller_ref` | 2 bytes | The [reference](../../../../core/account/README.md#the-caller-reference) to whatever names the sigscheme: the account, or the policy in front of it. Every controller's entry takes it first. The script does not read it. |
| `next_public_key` | 32 bytes | What the sigscheme holds afterwards: the public key of the key that signs next. |
| `signature` | 1,728 bytes | The signature as `OpWotsC` takes it: the public seed, the 52 chain values and the counter. |

The signature script holds, in this order:

```
push(caller_ref) || push(next_public_key) || push(signature) || push(dispatch tag) || push(script)
```

`push(x)` is the engine's canonical data push, and `push(caller_ref)`
the three bytes the caller compares: the opcode that pushes two bytes,
then the two. The dispatch tag is the four bytes by which the compiled
script selects its entry, and the script is the compiled script with its
state. The compiled script checks the length of each fixed-size argument
on entry. `Ots::signature_script` builds the witness. With the account
at input 0 it is 1,915 bytes.

## What the key signs

The one-time key signs 32 bytes:

```
m = the engine's signing hash of the sigscheme's input
```

The script hands `m` to `OpWotsC` as it comes from the engine, with no
tag and no further hash. It names nothing else, because `m` already
covers what a signature has to be bound to
([`m` is the transaction](#m-is-the-transaction)):

| What | How `m` covers it |
| --- | --- |
| The sigscheme | The outpoint of its own input, and the covenant ID in the binding of its successor. |
| The public key the sigscheme holds | The script its own input spends, which holds it. |
| The next public key | Its successor, an output, whose script holds it. |
| The account, every policy and every coin | Each input by its outpoint, and each successor as an output with its binding. |

The witness gives `next_public_key` beside the signature. It is not signed as
such. The script builds the successor's script from it and requires the
output bound to its input to carry it, and that output is under `m`.

In the library a spend asks the key chain with a `SigningRequest`: the
hash to sign, `sighash`, with the `public_key` that says which key signs it
and `next_public_key`, what the sigscheme holds afterwards.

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

From there the chain is direct. The one-time key signs `m`, and `m`
covers every input by its outpoint and every output of the transaction.
So a signature fixes the whole transaction, as far as BLAKE2b-256 keyed
with `TransactionSigningHash` is collision resistant. The fields the
script does not read itself (the version, the subnetwork, the gas, the
payload and the lock time) are fixed the same way.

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

1. takes `m`, the engine's signing hash of its own input
   ([`m` is the transaction](#m-is-the-transaction));
2. requires that `OpWotsC` verifies `signature` over `m` under the public key
   ([The public key](#the-public-key));
3. returns exactly one successor, the output bound to its input, with
   `next_public_key` for its state. Its value is whatever the key signed.

The script fixes no input and no output for itself, and it reads no
account. Its successor is the one output bound to its input, wherever
the key signed it. That rule also keeps the script to outputs of a
covenant: the engine counts an output for an input only where the input
carries the output's covenant ID already, so an output of this script
outside every covenant is never spent. The account's script is what requires the controller
it names among the inputs, with the reference to the account at the
start of its witness, and behind policies each asks the next the same
way. The sigscheme answers every caller: its signature covers the
successor of whatever asks. The script reads no other input or output,
and the signing hash covers as many as the transaction has: nothing in
the script bounds a transaction, the mass limits do.

The source spells no hash of its own: the one it uses comes from the
engine. It is one file and imports nothing.

## Domains

Nothing the script checks is hashed under a domain of this crate. The
hashes of WOTS+C are the opcode's, under the three contexts BLAKE3
derives their keys from
([The one-time signature](#the-one-time-signature)), and the signing
hash is the engine's, keyed with `TransactionSigningHash`. Off chain, a
key derives its chain starts and its public seed from its seed under the
bytes 0x08 and 0x09, and the signing journal derives its keys under
domains of its own ([File layout](journal.md#file-layout)).
