# The masked Schnorr sigscheme

The masked Schnorr sigscheme is an example
[sigscheme](../../../README.md#two-kinds-of-controller): the
[Schnorr sigscheme](../schnorr/README.md) with its key kept
behind a hash. It holds a BLAKE3 commitment to a Schnorr public key
instead of the key. A spend reveals the key, carries one BIP-340
signature by it over the whole transaction, and installs the commitment
to another key. So the key is on no output while the sigscheme is
unspent, and it opens nothing once the spend that revealed it has
confirmed.

## How it works

The sigscheme's state is one commitment, `BLAKE3(0x01 || key)`, where
`key` is a 32-byte x-only public key and the byte 0x01 is this crate's
tag for the commitment. Its script has one entry,
`authorize(caller_ref, key, signature, next_commitment)`, and accepts a
spend only if:

1. `key` is the key the commitment was made of;
2. `signature` is a BIP-340 signature by `key` over the engine's signing
   hash of the sigscheme's own input, with hash type "all", checked as
   in the [Schnorr sigscheme](../schnorr/README.md#how-it-works);
3. `next_commitment` differs from the commitment the sigscheme holds;
4. the sigscheme comes back as exactly one output bound to its input,
   holding `next_commitment`.

`caller_ref` is the
[reference](../../../core/account/README.md#the-caller-reference) to
whatever names the sigscheme. The script does not read it: the signature
covers the caller's successor, so the sigscheme answers every caller.

![One spend of a masked Schnorr sigscheme, and how long the key it reveals stays in force](docs/images/lifecycle.svg)

The sigscheme's output is P2SH, so the chain holds only the hash of the
script with the commitment in it. The key is in no byte of the
sigscheme's opening, of the opening of an account that names it, or of
a payment to the account. The spend that uses the key reveals it in its
witness, and names the next key only by its commitment.

By rule 3, a revealed key never controls the successor of the spend
that revealed it. The script holds the current commitment and no
history, though: a wallet that installs the commitment to a key revealed
in an earlier spend makes that key valid again.

### What the masking protects

From broadcast until the spend confirms, the revealed key is public and
its commitment is still the one in force. Whoever derives the secret
key in that window can sign a competing spend of the same outputs that
pays itself, and the script engine accepts it. No script decides which
of the two spends confirms. If the owner's spend never confirms, the
window does not close.

So the masking protects against one attacker only: one who can derive
a secret key from a public key, but not before a spend confirms.
Against a faster attacker it protects nothing. The signature is an
elliptic-curve signature, and nothing here is a claim of post-quantum
security.

## Using it

The crate is used as the
[Schnorr sigscheme](../schnorr/README.md#using-it) is, with
`SchnorrMasked` in place of `Schnorr`. What differs:

- `SchnorrMasked::of_key` gives the state that commits to the x-only
  public key of a `secp256k1::Keypair`, and `SchnorrMasked::commitment`
  the hash itself for an x-only public key.
- `SchnorrMasked::sign` returns a `MaskedSignature`: the key it reveals
  and the 64-byte signature.
- The library refuses a next commitment equal to the current one, and
  zero as the next commitment or in an opening. It keeps no list of the
  keys that have signed.

```rust
let next = SchnorrMasked::of_key(&next_keypair);
let spend = Spend::new(&account, &controller, next).coins(coins);
let context = TxContext::new()
    .spend(&kit, &spend)?
    .output(payee, None, amount)
    .change(account.id, fee)?;
// The signature reveals the x-only public key of `keypair`.
let signature = SchnorrMasked::sign(&keypair, &spend.message(&kit, &context)?)?;
let tx = kit.assemble_relayable(&context.signature(&spend, &signature)?)?;
let (account, controller) = spend.successors(&tx)?;
```

[`contract/commitment.ag`](contract/commitment.ag)
holds the same hash as an Argent function, `key_commitment`, for other
scripts to import.

## What it costs

The [reference payment](../ots/README.md#what-it-costs), with
this sigscheme in its place:

| The reference payment | Measured |
| --- | ---: |
| Script of the sigscheme | 164 bytes |
| Witness of the sigscheme's input | 305 bytes |
| Script units of the sigscheme | 101,817 |
| Transaction | 999 bytes |
| Compute / transient / storage mass | 3,469 / 3,996 / 2,631 |
| Relay fee floor | 346,900 sompi |
| Transactions per block, by mass alone | 144 |

The witness is the caller reference, the key, the signature, the next
commitment, the entry's dispatch tag and the script, each with its push.
The payment is 59 bytes larger than with the Schnorr sigscheme: the
revealed key with its push, 33 bytes, and the longer script, 26.
`cargo test -p kaa-examples-sigscheme-schnorr-masked-contract --test costs -- --nocapture`
prints every number.

## Limits

- **The window from broadcast to confirmation.** An attacker who derives
  a secret key faster than a spend confirms can spend in the owner's
  place.
- **No history.** The wallet must never install the commitment to a key
  that has signed.
- **One key, one sigscheme.** The commitment is a function of the key
  alone, so two sigschemes that hold the commitment to one key hold the
  same commitment. A signature for one does not spend the other, but a
  spend of either reveals the key of both.
- **Every limit of the [Schnorr sigscheme](../schnorr/README.md#limits).**

[docs/security.md](docs/security.md) says what is established, what is
assumed and what is not verified.

## Layout

The example is two crates. Keys come from the caller, as key pairs of
`secp256k1`, and so does the choice of the next one: no crate here
holds a secret or keeps track of the keys a wallet has revealed.

| Crate | What it holds |
| --- | --- |
| [`contract/`](contract), `kaa-examples-sigscheme-schnorr-masked-contract` | The scripts, the state, the commitment, and what the sigscheme adds to a spend, the signature included. |
| [`testing/`](testing), `kaa-examples-sigscheme-schnorr-masked-testing` | What its tests share. Test keys only. |

| Path | What it holds |
| --- | --- |
| [`contract/sigscheme.ag`](contract/sigscheme.ag) | The script, in Argent. It writes the commitment out and imports nothing. |
| [`contract/commitment.ag`](contract/commitment.ag) | `key_commitment`, the commitment as a function for other scripts to import. |
| [`contract/generated/`](contract/generated/SigScheme.sil) | What the pinned compiler makes of the script, checked in: the Silverscript, and `artifact.json`, the compiled app the crate ships. `KAA_UPDATE_GENERATED=1 cargo test -p kaa-examples-sigscheme-schnorr-masked-contract --test generated` rewrites both. |
| [`contract/src/lib.rs`](contract/src/lib.rs) | What the crate exports. |
| [`contract/src/schnorr_masked.rs`](contract/src/schnorr_masked.rs) | `SchnorrMasked`: what the sigscheme holds, with its `commitment`, the only place in Rust that spells the tag, and what the sigscheme adds to the devkit's `Spend`: its signature, its witness and its check of the next commitment. |
| [`contract/src/masked_signature.rs`](contract/src/masked_signature.rs) | `MaskedSignature`: the key a spend reveals and the signature by it. |
| [`contract/src/error.rs`](contract/src/error.rs) | `Error`: the commitments the library refuses, which the kit carries as `Error::Controller`. |
| [`contract/tests/spend.rs`](contract/tests/spend.rs) | Opening, paying, what a spend reveals and installs, and the library's checks. |
| [`contract/tests/adversarial.rs`](contract/tests/adversarial.rs) | A payment the owner signed, changed or with its signature used elsewhere, and a competing spend by whoever holds the revealed key's secret. |
| [`contract/tests/composition.rs`](contract/tests/composition.rs) | The sigscheme behind a recovery policy, with kaa-examples-policy-recovery-contract as a dev-dependency. |
| [`contract/tests/tokens.rs`](contract/tests/tokens.rs) | Where the KCC-20 token outputs of a spend may stand. |
| [`contract/tests/generated.rs`](contract/tests/generated.rs) | The checked-in Silverscript, the script's size, its opcodes and the tag. |
| [`contract/tests/costs.rs`](contract/tests/costs.rs) | The cost table above. |
| [`contract/tests/contracts/key_commitment.ag`](contract/tests/contracts/key_commitment.ag) | A fixture that runs `key_commitment` against the library's bytes. |
| [`testing/src/lib.rs`](testing/src/lib.rs) | Fixtures: the test keys, openings, and transactions and witnesses written by hand. |
| [`docs/security.md`](docs/security.md) | What the sigscheme guarantees, the evidence, the assumptions, and what is not verified. |