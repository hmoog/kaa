# kaa-sigscheme-ots

The one-time-signature sigscheme. It is a
[sigscheme](../../README.md#two-kinds-of-controller) whose key is a chain
of hash-based one-time keys: every spend is signed by the next key of the
chain, over the whole transaction, and installs the key after it. The
sigscheme keeps its covenant ID, so the account that names it sees no
change ([keys change, the account stays](../../README.md#keys-change-the-account-stays)).
It is the case that motivates kaa: if the address were the key, every
payment would end at a new address.

## How it works

### The key chain

The sigscheme holds one 32-byte value, the **guard**. A guard commits to
one one-time key and to the guard that follows it. A wallet builds the
chain once, from its last key backwards, and opens the sigscheme holding
the first guard.

![The key chain: three guards, each committing to a one-time key and to the next guard, and what each spend does](docs/images/chain.svg)

A spend is signed by the key the guard commits to, and returns the
sigscheme holding the next guard. The key that signed opens nothing any
more. The last key commits to no further guard: its spend installs the
head of a fresh chain, which is part of what it signs. That renews the
keys behind the same sigscheme.

### What a key signs

A key signs a message of five 32-byte words: the sigscheme's covenant
ID, the covenant ID of the account it signs for, the guard, the next
guard, and `m`, the script engine's own signing hash of the sigscheme's
input. That hash covers every input and every output of the transaction.
No opcode returns it to a script, so the witness carries `m` with a
helper signature, and the script checks that one signature against both
the engine's hash and `m`. It passes both only if they are equal.

![What one spend checks: m is the transaction, the five words of the message, the one-time signature over them, and the successor](docs/images/signature.svg)

So one signature covers the whole transaction, as
[the controller decides](../../README.md#the-controller-decides)
requires. Nobody can change a signed transaction or add to it, and the
fee is fixed when the owner signs. Tokens need no rule of their own: a
token output is an output, signed with its covenant binding.
[The protocol](docs/protocol.md) gives every byte, the argument for the
helper signature, and the origin of the one-time signature in
kaspa-ots-chain.

### A key signs once

The guard moves with every spend, so a key opens the sigscheme once. But
nothing on chain stops a key from signing two different transactions
before either confirms, and two signatures under one one-time key can
reveal enough to forge a third. The [signing journal](docs/wallet.md)
prevents that: it binds each key to one message on disk before the
signature leaves it.

## Using it

The library adds this sigscheme to kaa-account's spend builder.

| Rust | What it is |
| --- | --- |
| `Scripts` | The compiled script. `Scripts::kit` makes the kit a wallet builds transactions with. |
| `Ots`, `OtsState` | The live sigscheme and its guard. `Ots` is a kaa-account `Controller`: `Ots::genesis` opens one, `Ots::verify_genesis` checks an opening. |
| `Spend` | One transaction of an account that this sigscheme signs, started with `Account::spend`. |
| `Wallet` | The signing journal of one key chain. |

To open an account, a wallet:

1. creates a journal with `Wallet::create`. `Wallet::head` is the first
   guard of its key chain;
2. opens a sigscheme holding that guard with `Ots::genesis`, and checks
   the opening with `Ots::verify_genesis`;
3. opens the account that names the sigscheme with `Account::genesis`,
   and checks it with `Account::verify_genesis`. The address follows from
   the account ID.

To pay, it asks the journal for the next guard, lays the payment out as a
`Spend`, and calls `Wallet::authorize`. That checks the spend, signs it,
runs the whole transaction in the script engine, binds the key and
returns the transaction. `Spend::successors` reads back the account and
the sigscheme one key on.

```rust
let previous = wallet.previous(signer.state.guard, None)?;
let spend = account.spend(signer, OtsState { guard: previous }).coins(coins).outputs(outputs);
let authorized = wallet.authorize(&kit, &spend)?;
let (account, signer) = spend.successors(&authorized.transaction)?;
```

To change keys or controllers:

- the last key installs the head of a fresh journal's chain:
  `wallet.previous(guard, Some(fresh.head()))`;
- `Spend::next_controller` points the account at another controller,
  such as a [recovery policy](../policy-recovery/README.md). The account
  ID, the address and every asset stay.

`cargo run -p kaa-sigscheme-ots --bin demo` walks through all of this
offline: the two openings, two payments received, a payment, tokens
received and paid, and the account handed to a second key chain.

## What it costs

Measured offline with `cargo run -p kaa-sigscheme-ots --bin bench`, for
an account that names the sigscheme directly.

| What | Measured |
| --- | ---: |
| Script | 6,533 bytes |
| The sigscheme's witness in a spend | 8,757 bytes |
| A payment of one coin to one payee, with change | 9,544 bytes |
| Each further coin | about 119 bytes |
| The sigscheme's script units, in every payment measured | 376,330 to 376,626 |

[Costs](docs/costs.md) has the tables and kaspa-ots-chain's published
numbers beside them.

## Limits

- **A transaction that never confirms uses up its key.** Nobody can raise
  the fee of a signed transaction, and an input that disappears takes it
  with it. The chain then stops: no key can be skipped.
- **A stopped chain is the end of an account that names this sigscheme
  directly.** Nothing else can spend that account. A recovery path exists
  only behind a [recovery policy](../policy-recovery/README.md).
- **The key chain owns such an account.** Its next key can pay out
  everything the account holds, or point the account at another
  controller.
- **The journal is the key chain.** A lost journal stops the chain. A
  restored older copy, or a second writable copy, can sign twice with one
  key.
- **The signature leaves out the amounts of the other inputs.** A wallet
  told a wrong amount pays another fee than it means to. It takes each
  amount from the transaction that created the coin.
- **Token outputs open to borrowed receive are not signed for.** Anybody
  may replace such an output before the transaction confirms, and a key
  signed for it would be used up.

[Security](docs/security.md) says what is shown, what is assumed and
what is not verified.

## Layout

| Path | What it holds |
| --- | --- |
| `contracts/sigscheme.ag` | The script: the actor `SigScheme` and its one entry, `authorize`. |
| `contracts/ots.ag` | The verifier of the one-time signature and each tagged hash a script computes, as functions other crates can import. |
| `contracts/generated/` | The Silverscript the pinned compiler produces, checked in. `KAA_UPDATE_GENERATED=1 cargo test -p kaa-sigscheme-ots --test generated` rewrites it. |
| `src/ots.rs` | The one-time signature: signer, verifier and tags. |
| `src/message.rs` | The signed message and the helper signature. |
| `src/scripts.rs` | `Scripts`, `Ots` and `OtsState`: compiling, opening and spending the sigscheme. |
| `src/spend.rs` | `Spend`, and what this sigscheme adds to kaa-account's spend builder. |
| `src/wallet.rs` | `Wallet`, the signing journal. |
| `src/bin/` | `demo`, the walkthrough, and `bench`, which prints the tables of [costs](docs/costs.md). |
| `tests/` | Every transaction runs in the script engine. `common/` holds the fixtures, `contracts/` two fixture scripts: `pass.ag`, a policy that names one output, and `hashes.ag`, which runs the functions of `ots.ag`. |
| `docs/protocol.md` | The one-time signature, the key chain, the witness, the signed bytes and the binding to the engine's signing hash. |
| `docs/wallet.md` | The signing journal. |
| `docs/security.md` | What the sigscheme guarantees, the evidence, the assumptions. |
| `docs/costs.md` | Sizes and masses, beside kaspa-ots-chain's. |
| `docs/open-questions.md` | What is still open. |
