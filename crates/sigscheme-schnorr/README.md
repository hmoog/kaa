# kaa-sigscheme-schnorr

A Schnorr sigscheme for [kaa-account](../account). It holds one
x-only public key and is spent only under a BIP-340 signature by that
key over the whole transaction. The signature is checked by the script
engine's own `OpCheckSig` against the engine's signing hash, with the
hash type "all" fixed by the script. The witness names the key the
controller holds afterwards: the same key or another.

It is a sigscheme: it names no other controller and decides by itself,
by checking a signature. An account names it directly, and then its key
decides everything the account does. Or a policy stands in front of it,
such as a [recovery policy](../policy-recovery/README.md). This crate
knows no policy.

> **Status: experimental research code.** It is not audited and it is
> not production-ready financial infrastructure. Do not use it with real
> funds and do not deploy it to mainnet. Everything here is shown by
> running Rusty Kaspa's script engine locally with covenant rules on.
> That is not acceptance by a node, and nothing has been submitted to a
> node or to any network. The controller has had no independent review.
> Every spend shows its public key, and no claim of post-quantum
> security is made.

![One payment of an account that names the Schnorr sigscheme: the account at input 0, the controller at input 1 and a coin at input 2; the account as it was, the controller holding the next key, a payment and change as outputs; one signature covers every input and output.](docs/images/payment.svg)

The figure is written by
[`docs/tools/figures/make_schnorr.py`](../../docs/tools/figures/make_schnorr.py).

## The outputs of an account that names it

| Output | The rule of its script | Script |
| --- | --- | --- |
| Coin at the address, one per payment received | spent only beside its account | kaa-account's |
| Account | spent only beside the controller it names | kaa-account's |
| Schnorr sigscheme | spent only under a BIP-340 signature by the key it holds over the engine's signing hash of its input, hash type "all"; comes back as the one output bound to its input, at any output, with its value, holding the next key | 137 bytes, this package's |

The script is [`contracts/sigscheme.ag`](contracts/sigscheme.ag):
one entry, `authorize(signature, next_key)`, with two `require`s.

1. The 64-byte signature, with the byte 0x01 for "all" appended by the
   script, is a signature by `key` over the engine's signing hash of
   this input.
2. The successor keeps the controller's value.

The compiler adds that there is exactly one successor and that it holds
this script with `next_key`. The successor is the one output bound to
the controller's input, wherever it stands. The script does not read
the account. The signing hash covers the account's input and its successor, so a
signature binds them all the same.

## What the tests show

A test is named with its file under [`tests/`](tests/README.md). Every
transaction runs in Rusty Kaspa's script engine, and in every test that
changes a transaction, the inputs that refuse it are named and every
other input passes.

- An account pays by one signature, and the controller comes back with
  its key and its value (`an_account_pays_by_one_schnorr_signature` in
  `spend.rs`).
- A signed transaction cannot be changed: not an output, not an amount
  or the fee, not the lock time, and nothing can be added or left out
  (`refusals.rs`, `a_lock_time_is_signed_and_carried` in `spend.rs`).
- No other signature takes its place: not one by another key, not one
  for another transaction, not one under a weaker hash type, not one of
  another length (`refusals.rs`).
- The same signature does not serve another account that names the same
  controller, nor another controller with the same key
  (`binding.rs`).
- The next key is fixed by the signature, nobody else changes it, and
  after it is replaced the old key spends nothing
  (`successor.rs`).
- Without the signature check anybody pays from the account. Without
  the hash type the script fixes, one signature by the key under a
  weaker type lets anybody redirect the payment. The value rule guards
  against the key holder only, and
  [security.md](docs/security.md#each-rule-is-necessary) says why it is
  kept. The script has no rule about where the successor stands: the key
  signs where it stands (`necessity.rs`).
- The controller signs a payment as the spend controller behind a
  recovery policy, a repair as its recovery controller, and a
  repair through a lower level as the spend controller of the second
  level (`composition.rs`).
- One signature moves KCC-20 tokens of the account beside a payment in
  KAS (`one_signature_moves_kas_and_tokens` in `tokens.rs`).
- The library refuses a next key or an opening key that is no x-only
  public key, which the script would install
  (`a_next_key_that_is_no_key_is_installed_and_then_nothing_signs` and
  `a_controller_is_opened_only_for_an_x_only_key` in `successor.rs`).

[docs/security.md](docs/security.md) gives every property with its
test, the assumptions and what is not verified.

## What it costs

The reference payment, one coin of 100 KAS, a payee and change, with
the account naming the controller directly
(`what_the_reference_payment_costs` in `measurements.rs`):

| | Measured |
| --- | ---: |
| Transaction bytes | 1,029 |
| Controller witness bytes | 242 |
| Compute, transient, storage mass | 3,499 / 4,116 / 2,631 |
| Relay fee floor | 349,900 sompi |
| Transactions per block, by mass alone | 142 |

[docs/measurements.md](docs/measurements.md) has the whole run, the
command and the comparison with the one-time-signature sigscheme.

## What it does not protect against

Whoever holds the key holds the account: it can pay out everything and
point the account at another controller. A lost key, or a next key that
nobody can sign for, is the end of an account that names this
controller directly. The public key stands in the controller's script,
so every spend shows it. A recovery path exists only
behind a policy such as a recovery policy.
[security.md](docs/security.md#what-this-controller-does-not-protect-against)
has the list.

## Try it

The [root README](../../README.md) says how to get the upstream
submodules and lists the pinned versions. This package needs Argent.

From this folder:

```sh
cargo test                                         # 42 tests
cargo test --test measurements -- --nocapture      # the table of docs/measurements.md
KAA_UPDATE_GENERATED=1 cargo test --test generated # rewrites contracts/generated/
```

The first build takes several minutes: it compiles Rusty Kaspa's script
engine. The tests use public test keys from fixed seeds and synthetic
funding. Nothing is submitted anywhere.

## Package layout

| Folder | What is in it |
| --- | --- |
| [`contracts/`](contracts/README.md) | The script: `sigscheme.ag`. Its generated Silverscript is `generated/SigScheme.sil`. |
| [`src/`](src/README.md) | The Rust crate: the script, its output and its opening, a deterministic signature, and what the controller adds to kaa-account's spend builder. |
| [`tests/`](tests/README.md) | A payment, every refusal, the binding to the account, the successor and its key, what each rule stops, the measurement, the controller in the slots of a recovery policy, and tokens. |
| [`docs/`](docs/README.md) | The exact protocol, the security properties and the measurements. |

## Related packages

| Package | What it is |
| --- | --- |
| [kaa-account](../account) | The framework: the account and the address. Its [`docs/types.md`](../account/docs/types.md) says what a controller owes it, and what a sigscheme and a policy are. |
| [kaa-sigscheme-ots](../sigscheme-ots/README.md) | The one-time-signature sigscheme, whose key signs once. Its tests check the same signing hash in more ways. |
| [kaa-policy-recovery](../policy-recovery/README.md) | The recovery policy: a policy with a recovery path. This crate does not depend on it. The composition tests here take it as a dev-dependency. |
