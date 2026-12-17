# Protocol

The rules and the exact bytes of the one-time-signature sigscheme. The
script is [`contracts/sigscheme.ag`](../contracts/sigscheme.ag).
[`src/one_time_signature.rs`](../src/one_time_signature.rs) and
[`src/spend_message.rs`](../src/spend_message.rs), with the files of
their types, compute the same bytes off chain. `||` is concatenation,
and a tag of this crate is one byte, written as its name in capitals
([Tags](#tags)).

## The one-time signature

The signature scheme, its verifier, the key chain and its link rule are
a copy of
[kaspa-ots-chain](https://github.com/michaelsutton/kaspa-ots-chain) at
commit `1ceab42`, the profile that project calls KOC2, with tags of this
crate's own. That project's `docs/cryptography.md` describes the
construction and argues its security.

| Parameter | Value |
| --- | --- |
| Hash | BLAKE3, 32-byte output |
| Chains | 64, one for each base-16 digit of the digest |
| Chain end | 15 steps |
| Digit sum | 480 |
| Salt | 32 bytes |
| Proof | 64 chain values of 32 bytes: 2,048 bytes |

```
digest   = BLAKE3( SPEND || salt || message )
digit i  = nibble i of the digest, the high nibble of each byte first
value i  = chain start i, hashed digit i times                    the proof is value 0 || ... || value 63
end i    = value i, hashed 15 - digit i more times
pk       = BLAKE3( KEY || end 0 || ... || end 63 )                 the one-time public key
```

A chain step is BLAKE3 of the 32-byte value alone. The signer tries salts
until the digits of the digest sum to 480. It derives every chain start,
the nonce key and each salt trial from the key's 32-byte seed in keyed
BLAKE3:

```
start i   = BLAKE3_keyed( seed,      START || i )                 i as one byte
nonce key = BLAKE3_keyed( seed,      NONCE || message )
salt n    = BLAKE3_keyed( nonce key, SALT  || n )                  n as 8 bytes, little-endian
```

The verifier, `recover_key` in [`contracts/ots.ag`](../contracts/ots.ag),
refuses a proof that is not 2,048 bytes long and digits that do not sum
to 480, and returns `pk`.

## The key chain

```
link(a, pk) = BLAKE3( LINK || a || pk )

guard of the last key  = link(zero, pk of the last key)
guard of key i         = link(guard of key i + 1, pk of key i)
```

The sigscheme holds one guard. A spend gives `previous`, the guard that
follows, and a signature that recovers to some `pk`. The script accepts
if

```
link(previous, pk) == guard     or     link(zero, pk) == guard
```

and the sigscheme comes back holding `previous`. For every key but the
last, the first branch fixes `previous` to the chain's next guard. The
last key's guard commits to zero, so its spend may install any guard,
the head of a fresh chain. That guard is part of the message the key
signs, and it must be nonzero and differ from the current guard.

## The witness

```
authorize(caller_ref, account_input, previous, salt, proof, m, helper)
```

| Argument | Size | Meaning |
| --- | --- | --- |
| `caller_ref` | 2 bytes | The [reference](../../../../core/account/README.md#the-caller-reference) to whatever names the sigscheme: the account, or the policy in front of it. Every controller's entry takes it first. The script does not read it. |
| `account_input` | integer | The input at which the account stands. Its covenant ID goes into the message. |
| `previous` | 32 bytes | The guard the sigscheme holds afterwards. The name is kaspa-ots-chain's: the chain is built from its last key backwards, so the guard that comes next was built before. |
| `salt` | 32 bytes | The signature's salt. |
| `proof` | 2,048 bytes | The signature's 64 chain values. |
| `m` | 32 bytes | The engine's signing hash of this input. See [`m` is the transaction](#m-is-the-transaction). |
| `helper` | 64 bytes | A BIP-340 signature of `m` by the helper key. |

The signature script holds, in this order:

```
push(caller_ref) || push(account_input) || push(previous) || push(salt) || push(proof) || push(m) || push(helper) || push(dispatch tag) || push(script)
```

`push(x)` is the engine's canonical data push, and `push(caller_ref)`
the three bytes the caller compares: the opcode that pushes two bytes,
then the two. The dispatch tag is the four bytes by which the compiled
script selects its entry, and the script is the compiled script with its
state. The compiled script checks the length of each fixed-size argument
on entry. `Ots::signature_script` builds the witness. With the account
at input 0 it is 8,759 bytes.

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
| 128 to 159 | `m` | The witness, checked against the engine's signing hash of this input. |

The message holds no tag: the digest puts the spend tag in front of the
salt. In the library the message is `SpendMessage`, with the fields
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

### The helper signature

This is the known way to get the signing hash onto the stack with an
opcode that checks a signature against a value on the stack: one
signature, checked once against the transaction and once against that
value (R. O'Connor and M. Piekarska, "Enhancing Bitcoin Transactions
with Covenants", Financial Cryptography workshops, 2017). Here the key
is public, so anyone can make the signature.

```
helper key = 79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798
             the x-only public key of the private key 1: the x coordinate of the secp256k1 generator G
helper     = BIP-340 signature of m by the private key 1, without auxiliary randomness

check 1:  OpCheckSig(helper || 0x01, helper key)           verifies helper over the engine's signing hash of this input
check 2:  OpCheckSigFromStack(helper, m, helper key)       verifies helper over m
```

The helper key is public by design and approves nothing: anyone can
sign with it, and `Ots::helper_signature` gives the same 64 bytes
for the same `m` every time. The script appends the hash type byte 0x01
itself, so a witness cannot choose a hash type that leaves part of the
transaction out. The compiled script checks that `helper` is 64 bytes
before either check runs.

### The argument

Both checks verify the same 64 bytes `(r, s)` under the same key
`P = G`, each with BIP-340 over a 32-byte message: check 1 over the
engine's signing hash `h`, check 2 over `m`. BIP-340 accepts `(r, s)` for
a message `M` exactly when

```
R = s·G - e·P   has an even y coordinate and the x coordinate r,
where e = int( tagged_hash("BIP0340/challenge", r || x(P) || M) ) mod n
```

and `n` is the order of `G`. A point is fixed by its x coordinate and the
parity of its y coordinate, so both checks find the same `R`. Then

```
s·G - e1·P = s·G - e2·P     so     (e1 - e2)·P = 0     so     e1 = e2 mod n
```

because `P = G` has the prime order `n`. That is,

```
tagged_hash("BIP0340/challenge", r || x(P) || h)  =  tagged_hash("BIP0340/challenge", r || x(P) || m)   mod n
```

So one signature passes both checks only if `m = h`, or the BIP-340
challenge hash, taken modulo `n`, collides on two inputs that differ only
in their last 32 bytes. The argument uses no secret: that anyone can sign
with the helper key does not weaken it.

From there the chain is direct. The one-time key signs a message that
ends in `m`, `m` is the engine's signing hash of the sigscheme's input,
and that hash covers every input by its outpoint and every output of the
transaction. So a signature fixes the whole transaction, as far as
BLAKE2b-256 keyed with `TransactionSigningHash` is collision resistant.
The fields the script does not read itself (the version, the subnetwork,
the gas, the payload and the lock time) are fixed the same way.

### In the library

`Spend` of kaa-devkit-argent computes `m` with the engine's own
function (`TransactionExt::signing_hash` of kaa-devkit-wallet), at the
input of the sigscheme, over the transaction the Argent runtime is
building: without witnesses, compute budgets and storage mass
commitment. The hash covers none of the three, so the finished
transaction has the same `m`, and the sigscheme's script computes it
again when the transaction runs. `m` is per input: two sigschemes in
one transaction sign two different hashes.

## The rules of the script

The one entry, `authorize`, in order:

1. reads the covenant ID of its own input and requires it nonzero;
2. requires `previous` nonzero and different from the guard: a key signs
   once, so the guard moves on;
3. reads the covenant ID of input `account_input` and requires it
   nonzero. Whatever stands there is the account the signature is for;
4. checks the helper signature against the engine's signing hash and
   against `m` ([`m` is the transaction](#m-is-the-transaction));
5. forms the message and the digest, requires a proof of 2,048 bytes and
   digits that sum to 480, and recovers `pk`;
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

The script writes the three hashes it computes out itself, with the
same tags as the functions of `contracts/ots.ag`, which saves the cost
of the calls. It imports `chain_end` and `nibble_sum` from that file.

## Tags

Every hash this crate tags carries one byte of its own. Each tag is a
private constant of `src/one_time_signature.rs`, spelled in the one Rust
function that makes its hash, in that file or in one of its types under
`src/one_time_signature/`. A hash a script computes has a function of the same name
in `contracts/ots.ag`, with the same byte, for other crates to import. A
format that changes gets a new byte, and a retired byte is never used
again. Other crates number their tags for themselves.

| Tag | Byte | Hashes | Rust | Argent | kaspa-ots-chain |
| --- | --- | --- | --- | --- | --- |
| `SPEND` | 0x01 | the digest a key signs: `SPEND \|\| salt \|\| message` | `Signature::spend_digest` | `spend_digest` | `KOC2/msg` |
| `LINK` | 0x02 | a guard: `LINK \|\| previous \|\| pk` | `SigningKey::link` | `link` | `KOC1/link` |
| `KEY` | 0x03 | the public key: `KEY \|\|` the 64 chain ends | `SigningKey::key_hasher`, through `SigningKey::public_key` and `Signature::verify` | `recover_key` | `KOC1/pk` |
| `START` | 0x04 | a chain start, keyed by the seed: `START \|\| i` | `SigningKey::start` | none | `KOC1/start` |
| `NONCE` | 0x05 | the nonce key, keyed by the seed: `NONCE \|\| message` | `SigningKey::nonce_key` | none | `KOC1/nonce` |
| `SALT` | 0x06 | a salt trial, keyed by the nonce key: `SALT \|\| n` | `SigningKey::salt` | none | `KOC1/trial` |

The tags differ from kaspa-ots-chain's, so one seed gives a different
public key here than there, and no signature of the one verifies under
the other. The link rule and the order of every hash's inputs are
kaspa-ots-chain's.

Two other domains enter what the sigscheme checks, neither of them this
crate's: `TransactionSigningHash`, the key of the engine's signing hash,
and `BIP0340/challenge`, the challenge hash of both helper checks. The
signing journal derives its keys off chain under domains of its own
([File layout](wallet.md#file-layout)).
