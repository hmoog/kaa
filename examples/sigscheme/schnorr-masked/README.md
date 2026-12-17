# kaa-examples-sigscheme-schnorr-masked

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
`authorize(request, key, signature, next_commitment)`, and accepts a
spend only if:

1. `key` is the key the commitment was made of;
2. `signature` is a BIP-340 signature by `key` over the engine's signing
   hash of the sigscheme's own input, with hash type "all", checked as
   in the [Schnorr sigscheme](../schnorr/README.md#how-it-works);
3. `next_commitment` differs from the commitment the sigscheme holds;
4. the sigscheme comes back as exactly one output bound to its input,
   with its value, holding `next_commitment`.

`request` is the
[request](../../../core/account/README.md#the-request) of whatever names
the sigscheme. The script does not read it: the signature covers the
caller's successor, so the sigscheme answers every request.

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
`SchnorrMasked` and `SchnorrMaskedState` in place of `Schnorr` and
`SchnorrState`. What differs:

- A key is a 32-byte secret key (`Word`). `public_key` gives its x-only
  public key, `SchnorrMaskedState::of_key` the state that commits to a
  public key, and `commitment` the hash itself.
- `SchnorrMasked::sign` returns a `MaskedSignature`: the key it reveals
  and the 64-byte signature.
- The library refuses a next commitment equal to the current one, and
  zero as the next commitment or in an opening. It keeps no list of the
  keys that have signed.

```rust
let next = SchnorrMaskedState::of_key(&MaskedSignature::public_key(&next_secret)?);
let spend = account.spend(controller, next).coins(coins);
// The signature reveals MaskedSignature::public_key(&secret).
let context = spend
    .append(TxContext::new(), &kit, |m| SchnorrMasked::sign(&secret, m))?
    .output(payee, None, amount);
let tx = kit.prove(&context)?;
let (account, controller) = spend.successors(&tx)?;
```

[`contracts/commitment.ag`](contracts/commitment.ag) holds the same hash
as an Argent function, `key_commitment`, for other scripts to import.

## What it costs

The [reference payment](../ots/README.md#what-it-costs), with
this sigscheme in its place:

| The reference payment | Measured |
| --- | ---: |
| Script of the sigscheme | 170 bytes |
| Witness of the sigscheme's input | 311 bytes |
| Script units of the sigscheme | 101,864 |
| Transaction | 1,017 bytes |
| Compute / transient / storage mass | 3,487 / 4,068 / 2,631 |
| Relay fee floor | 348,700 sompi |
| Transactions per block, by mass alone | 143 |

The witness is the request, the key, the signature, the next
commitment, the entry's dispatch tag and the script, each with its push. The payment is 59
bytes larger than with the Schnorr sigscheme: the revealed key with its
push, 33 bytes, and the longer script, 26.
`cargo test -p kaa-examples-sigscheme-schnorr-masked --test costs -- --nocapture`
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

| Path | What it holds |
| --- | --- |
| [`contracts/sigscheme.ag`](contracts/sigscheme.ag) | The script, in Argent. It writes the commitment out and imports nothing. |
| [`contracts/commitment.ag`](contracts/commitment.ag) | `key_commitment`, the commitment as a function for other scripts to import. |
| [`contracts/generated/`](contracts/generated/SigScheme.sil) | The Silverscript the pinned compiler makes of the script, checked in. `KAA_UPDATE_GENERATED=1 cargo test -p kaa-examples-sigscheme-schnorr-masked --test generated` rewrites it. |
| [`src/lib.rs`](src/lib.rs) | What the crate exports. |
| [`src/schnorr_masked.rs`](src/schnorr_masked.rs) | `SchnorrMasked`, and what the sigscheme adds to the devkit's `Spend`: its signature, its witness and its check of the next commitment. |
| [`src/schnorr_masked_state.rs`](src/schnorr_masked_state.rs) | `SchnorrMaskedState` and its `commitment`, the only place in Rust that spells the tag. |
| [`src/masked_signature.rs`](src/masked_signature.rs), [`src/signing_error.rs`](src/signing_error.rs) | `MaskedSignature`, with the `public_key` a spend reveals, and `SigningError`. |
| [`src/spend.rs`](src/spend.rs) | `Spend`. |
| [`tests/spend.rs`](tests/spend.rs) | Opening, paying, what a spend reveals and installs, and the library's checks. |
| [`tests/adversarial.rs`](tests/adversarial.rs) | A payment the owner signed, changed or with its signature used elsewhere, and a competing spend by whoever holds the revealed key's secret. |
| [`tests/necessity.rs`](tests/necessity.rs) | Each rule removed in a compiled copy, and what then gets through. |
| [`tests/composition.rs`](tests/composition.rs) | The sigscheme behind a recovery policy, with kaa-examples-policy-recovery as a dev-dependency. |
| [`tests/tokens.rs`](tests/tokens.rs) | KCC-20 tokens beside KAS under one signature. |
| [`tests/generated.rs`](tests/generated.rs) | The checked-in Silverscript, the script's size, its opcodes and the tag. |
| [`tests/costs.rs`](tests/costs.rs) | The cost table above. |
| [`tests/common/mod.rs`](tests/common/mod.rs) | Fixtures: public test keys, openings, and the check of which inputs refuse a transaction. |
| [`tests/contracts/key_commitment.ag`](tests/contracts/key_commitment.ag) | A fixture that runs `key_commitment` against the library's bytes. |
| [`docs/security.md`](docs/security.md) | What the sigscheme guarantees, the evidence, the assumptions, and what is not verified. |