# kaa-examples-sigscheme-ots

The one-time-signature sigscheme is an example
[sigscheme](../../../README.md#two-kinds-of-controller) whose key is a chain
of hash-based one-time keys: every spend is signed by the next key of the
chain, over the whole transaction, and installs the key after it. The
sigscheme keeps its covenant ID, so the account that names it sees no
change ([keys change, the account stays](../../../README.md#keys-change-the-account-stays)).

## How it works

### The key chain

The sigscheme's state is one 32-byte **guard**. A guard commits to one
one-time key and to the guard that follows it. A wallet builds the
chain once, from its last key backwards, and opens the sigscheme holding
the first guard.

![The key chain: three guards, each committing to a one-time key and to the next guard, and what each spend does](docs/images/chain.svg)

Each spend moves the sigscheme one guard on. The last key installs the
first guard of a fresh chain, its **head**, which renews the keys behind
the same sigscheme.

### What a key signs

A key signs a message of five 32-byte words: the sigscheme's covenant
ID, the covenant ID of the account it signs for, the guard, the next
guard, and `m`, the script engine's own signing hash of the sigscheme's
input. That hash covers every input by its outpoint and every output of
the transaction. No opcode returns it to a script, so the witness
carries `m` with a helper signature: a BIP-340 signature by the public
key whose secret is 1, which anyone can make. The script checks that
one signature against both the engine's hash and `m`. Short of a
collision of the BIP-340 challenge hash, it passes both only if they
are equal ([the argument](docs/protocol.md#the-argument)).

![What one spend checks: m is the transaction, the five words of the message, the one-time signature over them, and the successor](docs/images/signature.svg)

So one signature covers the whole transaction, as
[the controller decides](../../../README.md#the-controller-decides)
requires. Nobody can change a signed transaction or add to it, and the
fee is fixed when the owner signs. Tokens need no rule of their own: a
token output is an output, signed with its covenant binding.
[The protocol](docs/protocol.md) gives every byte and the origin of the
one-time signature in kaspa-ots-chain.

### A key signs once

The guard moves with every spend, so a key opens the sigscheme once. But
nothing on chain stops a key from signing two different transactions
before either confirms, and two signatures under one one-time key can
reveal enough to forge a third. The [signing journal](docs/wallet.md)
prevents that: it binds each key to one message on disk before the
signature leaves it.

## Using it

The library adds this sigscheme to `Spend` of
[kaa-devkit-argent](../../../devkit/argent/README.md).

| Item | What it is |
| --- | --- |
| `Ots`, `OtsState` | The live sigscheme and its guard. `Ots` is a `Controller` of kaa-devkit-argent: `Ots::genesis` opens one, `Ots::verify_genesis` checks an opening. `Ots::CONTRACTS` compiles the script into the app a kit is built over (`Contracts` of kaa-devkit-argent). |
| `Spend` | What one signature of this sigscheme authorizes, started with `AccountCoin::spend`: `Spend` of kaa-devkit-argent with this sigscheme as the signer. |
| `Wallet` | The signing journal of one key chain. `Wallet::signer` is the function a spend signs through. |

A wallet follows this flow:

1. **Open.** `Wallet::create` makes a journal, and `Wallet::head` is the
   first guard of its key chain. `Ots::genesis` opens a sigscheme holding
   that guard, and `Ots::verify_genesis` checks the opening.
   `AccountCoin::genesis` opens the account that names the sigscheme, and
   `AccountCoin::verify_genesis` checks it. The address follows from the
   account ID.
2. **Pay.** `Wallet::previous` gives the next guard: the chain is built
   from its last key backwards, so the next guard is the previous one in
   build order. The payment is a `Spend`, appended to an Argent
   `TxContext` with the journal's signing function, and the payees are
   added to that context. `Wallet::authorize` builds the transaction, in
   which the spend checks it and the key signs, runs the whole
   transaction in the script engine, binds the key and returns the
   transaction. `Spend::successors` reads back the account and the
   sigscheme one key on.

   ```rust
   let previous = wallet.previous(signer.state.guard, None)?;
   let spend = account.spend(signer, OtsState { guard: previous }).coins(coins);
   let context = spend.append(TxContext::new(), &kit, wallet.signer())?.output(payee, None, amount);
   let authorized = wallet.authorize(&kit, &context)?;
   let (account, signer) = spend.successors(&authorized.transaction)?;
   ```

3. **Renew the keys.** The last key installs the head of a fresh
   journal's chain: `wallet.previous(guard, Some(fresh.head()))`.
4. **Change the controller.** `Spend::next_controller` points the account
   at another controller, such as a
   [recovery policy](../../policy/recovery/README.md). The account ID, the
   address and every asset stay.
5. **Close the account.** `Spend::close` ends the account for good, and
   the transaction pays out its reserve with its coins. Nothing paid to the address
   afterwards can leave.

`cargo run -p kaa-examples-sigscheme-ots --example demo` walks through all of this
offline: the two openings, two payments received, a payment, tokens
received and paid, and the account handed to a second key chain.

## What it costs

The reference payment: the account names the sigscheme directly, and one
coin of 100 KAS pays 60 KAS to a payee, with the rest less the fee back
at the address as change. `cargo run -p kaa-examples-sigscheme-ots --example bench`
prints it.

| The reference payment | Measured |
| --- | ---: |
| Script of the sigscheme | 6,540 bytes |
| Witness of the sigscheme's input | 8,767 bytes |
| Script units of the sigscheme | 376,500 |
| Transaction | 9,473 bytes |
| Compute / transient / storage mass | 14,643 / 37,892 / 2,631 |
| Relay fee floor | 1,894,600 sompi |
| Transactions per block, by mass alone | 26 |

[kaa-core-account](../../../core/account/README.md#what-it-costs) says what script
units are. [Costs](docs/costs.md) has more coins, more payees, tokens,
other reserves, and kaspa-ots-chain's published numbers.

## Limits

- **A transaction that never confirms uses up its key.** Nobody can raise
  the fee of a signed transaction, and an input that disappears takes it
  with it. The chain then stops: no key can be skipped.
- **A stopped chain freezes an account that names this sigscheme
  directly.** Nothing else can spend that account. A recovery path exists
  only behind a [recovery policy](../../policy/recovery/README.md).
- **The key chain owns such an account.** Its next key can pay out
  everything the account holds, point the account at another
  controller, or close it.
- **The journal is the key chain, and it has no backup.** A lost journal
  stops the chain, and a restored older copy, or a second writable copy,
  can sign twice with one key. An account is protected against a lost
  device by a [recovery policy](../../policy/recovery/README.md) whose
  recovery controller is kept elsewhere.
- **The signature leaves out the amounts of the other inputs.** A wallet
  told a wrong amount pays another fee than it means to. It takes each
  amount from the transaction that created the coin.
- **Token outputs open to borrowed receive are not signed for.** Anybody
  may replace such an output before the transaction confirms, and a key
  signed for it would be used up.

[docs/security.md](docs/security.md) says what is established, what is
assumed and what is not verified.

## Layout

| Path | What it holds |
| --- | --- |
| [`contracts/sigscheme.ag`](contracts/sigscheme.ag) | The script: the actor `SigScheme` and its one entry, `authorize`. |
| [`contracts/ots.ag`](contracts/ots.ag) | The verifier of the one-time signature and each tagged hash a script computes, as functions other crates can import. |
| [`contracts/generated/`](contracts/generated) | The Silverscript the pinned compiler produces, checked in. `KAA_UPDATE_GENERATED=1 cargo test -p kaa-examples-sigscheme-ots --test generated` rewrites it. |
| [`src/one_time_signature.rs`](src/one_time_signature.rs), [`src/one_time_signature/`](src/one_time_signature) | The one-time signature: verifier and tags, and the signing key and the signature, one file each. |
| [`src/message.rs`](src/message.rs), [`src/message/`](src/message) | The signed message, `SpendMessage`, and the helper signature. |
| [`src/ots.rs`](src/ots.rs), [`src/ots_state.rs`](src/ots_state.rs) | `Ots` and `OtsState`: opening and spending the sigscheme, and what it adds to the devkit's `Spend`. |
| [`src/spend.rs`](src/spend.rs) | `Spend`. |
| [`src/wallet.rs`](src/wallet.rs), [`src/wallet/`](src/wallet) | `Wallet`, the signing journal. |
| [`examples/`](examples) | `demo`, the walkthrough, and `bench`, which prints the tables of [costs](docs/costs.md). |
| [`tests/spend.rs`](tests/spend.rs) | The life of an account: open, receive, pay, renew the keys, change the controller. |
| [`tests/adversarial.rs`](tests/adversarial.rs) | A signed spend, changed after signing, and signatures that do not take its place. |
| [`tests/replay.rs`](tests/replay.rs) | One signature for one transaction, one account and one guard, and keys in chain order. |
| [`tests/layouts.rs`](tests/layouts.rs) | Where the account stands, and which account a signature is for. |
| [`tests/path.rs`](tests/path.rs) | The sigscheme behind policies it does not know. |
| [`tests/tokens.rs`](tests/tokens.rs) | KCC-20 tokens beside KAS under one signature. |
| [`tests/bounds.rs`](tests/bounds.rs) | Large spends, with no bound on inputs or outputs. |
| [`tests/necessity.rs`](tests/necessity.rs) | Each rule removed in a compiled copy, and what then gets through. |
| [`tests/tags.rs`](tests/tags.rs) | The tags in Rust, in `ots.ag` and in the script. |
| [`tests/wallet_journal.rs`](tests/wallet_journal.rs) | The signing journal. |
| [`tests/generated.rs`](tests/generated.rs) | The checked-in Silverscript, the script's size and the checks the compiler emits. |
| [`tests/common/`](tests/common/mod.rs), [`tests/contracts/`](tests/contracts) | The fixtures: `pass.ag`, a policy that names one output and has no rule about the account, and `hashes.ag`, which runs the functions of `ots.ag`. Never name `pass.ag`'s policy in a real account. |
| [`docs/protocol.md`](docs/protocol.md) | The one-time signature, the key chain, the witness, the signed bytes and the binding to the engine's signing hash. |
| [`docs/wallet.md`](docs/wallet.md) | The signing journal. |
| [`docs/security.md`](docs/security.md) | What the sigscheme guarantees, the evidence, the assumptions, and what is not verified. |
| [`docs/costs.md`](docs/costs.md) | Sizes and masses, beside kaspa-ots-chain's. |
| [`docs/open-questions.md`](docs/open-questions.md) | What is still open. |
