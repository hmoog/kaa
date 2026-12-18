# kaa-examples-sigscheme-ots

The one-time-signature sigscheme is an example
[sigscheme](../../../README.md#two-kinds-of-controller) whose key is a
hash-based one-time key: every spend is signed by the key the sigscheme
holds the public key of, over the whole transaction, and installs the
key that signs next. The signature is WOTS+C, and the script engine
verifies it. The sigscheme keeps its covenant ID, so the account that
names it sees no change
([keys change, the account stays](../../../README.md#keys-change-the-account-stays)).

## How it works

### The public key

The sigscheme's state is one 32-byte public key: that of the one-time
key that signs next. A spend is signed by that key and names the public
key of the key after it, which the sigscheme holds afterwards. So each
spend moves the sigscheme one key on.

![Three public keys in a row, each of a one-time key and each installed by the spend before it, and what each spend does](docs/images/chain.svg)

Which key comes next is what the signing key signs: the script has no
rule about it. A wallet makes its keys in advance and keeps to their
order, its **key chain**. The [signing journal](docs/wallet.md) signs
for no other public key than the chain's next. The last key of a chain
installs the first public key of a fresh one, its **head**, which renews
the keys behind the same sigscheme.

### What a key signs

A key signs 32 bytes: `m`, the script engine's own signing hash of the
sigscheme's input. That hash covers every input by its outpoint, the
script the sigscheme's own input spends and every output of the
transaction. So it fixes the sigscheme, the public key it holds, the one
it holds afterwards, the account and every coin at once
([what the key signs](docs/protocol.md#what-the-key-signs)). The script
takes it from the engine with `OpSigHash`, so a witness carries no hash.

The signature over `m` is WOTS+C, a hash-based one-time signature of
1,728 bytes. The witness carries it, and the engine verifies it with
`OpWotsC` under the public key the sigscheme holds
([the one-time signature](docs/protocol.md#the-one-time-signature)).

`OpSigHash` and `OpWotsC` are opcodes of Rusty Kaspa's branch `pq`. No
release of Kaspa holds them, and only testnet 14 activates them
([building](../../../docs/building.md#pinned-versions)).

![What one spend checks: m is the transaction, the one-time signature over m, which the engine verifies under the sigscheme's public key, and the successor](docs/images/signature.svg)

So one signature covers the whole transaction, as
[the controller decides](../../../README.md#the-controller-decides)
requires. Nobody can change a signed transaction or add to it, and the
fee is fixed when the owner signs. Tokens need no rule of their own: a
token output is an output, signed with its covenant binding.
[The protocol](docs/protocol.md) gives every byte.

### A key signs once

A wallet moves the sigscheme to a new key with every spend, so a key
opens it once. Nothing on chain holds a key to that: the script takes a second
signature of the same key, over another transaction before the first
confirms or over one that installs the same public key again. And two
signatures under one one-time key can reveal enough to forge a third.
The [signing journal](docs/wallet.md) prevents that: it binds each key
to one message on disk before the signature leaves it.

## Using it

The library adds this sigscheme to `Spend` of
[kaa-devkit-argent](../../../devkit/argent/README.md).

| Item | What it is |
| --- | --- |
| `Ots` | What the sigscheme holds: its public key. It is a `Controller` of kaa-devkit-argent: `Ots::genesis` opens one, and `Ots::verify_genesis` checks an opening and gives its output, a `Live<Ots>`. `Ots::CONTRACTS` compiles the script into the app a kit is built over (`Contracts` of kaa-devkit-argent). It is a `SigScheme` too, and its key is the `Wallet`. |
| `Wallet` | The signing journal of one key chain: what a spend of this sigscheme signs with, through `Wallet::sign_message`. |
| `Error`, `Result` | Why the crate refuses a state, a spend or a journal, one variant for each reason, and the result of the journal's functions. What the kit refuses while the journal builds a transaction is `Error::Devkit`. A refusal of this crate that passes through the kit comes back as itself: `Error::from` takes it out of a `kaa_devkit_argent::Error`. |

A wallet follows this flow:

1. **Open.** `Wallet::create` makes a journal, and `Wallet::head` is the
   first public key of its key chain. `Ots::genesis` opens a sigscheme holding
   that public key, and `Ots::verify_genesis` checks the opening.
   `Kit::account_genesis` opens the account that names the sigscheme, and
   `AccountExt::verify_genesis` checks it. The address follows from the
   account ID.
2. **Pay.** `Wallet::next` gives what the sigscheme holds after the
   payment: the next public key of the chain. The payment is a `Spend`, laid into an Argent
   `TxContext` with the journal as its key (`TxContextExt::spend`), and
   the payees are added to that context. `Wallet::authorize` builds the transaction, in
   which the spend checks it and the key signs, runs the whole
   transaction in the script engine, binds the key and returns the
   transaction. `Spend::successors` reads back the account and the
   sigscheme one key on.

   ```rust
   let spend = Spend::new(&account, &signer, wallet.next(&signer.state)?).coins(coins);
   let context = TxContext::new().spend(&kit, &spend, &wallet)?.output(payee, None, amount);
   let authorized = wallet.authorize(&kit, &context)?;
   let (account, signer) = spend.successors(&authorized.transaction)?;
   ```

3. **Renew the keys.** The last key installs the head of a fresh
   journal's chain: `wallet.next_public_key(public_key, Some(fresh.head()))`.
4. **Change the controller.** `Spend::change_controller` points the account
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
| Script of the sigscheme | 141 bytes |
| Witness of the sigscheme's input | 1,915 bytes |
| Script units of the sigscheme | 116,746 |
| Transaction | 2,609 bytes |
| Compute / transient / storage mass | 5,179 / 10,436 / 2,631 |
| Relay fee floor | 521,800 sompi |
| Transactions per block, by mass alone | 95 |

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
| [`contracts/generated/`](contracts/generated) | The Silverscript the pinned compiler produces, checked in. `KAA_UPDATE_GENERATED=1 cargo test -p kaa-examples-sigscheme-ots --test generated` rewrites it. |
| [`src/one_time_signature.rs`](src/one_time_signature.rs), [`src/one_time_signature/`](src/one_time_signature) | The one-time signature in the format `OpWotsC` verifies: the signing key and the signature, one file each. |
| [`src/spend_message.rs`](src/spend_message.rs) | `SpendMessage`: the hash a key signs for a spend, and which key signs it. |
| [`src/ots.rs`](src/ots.rs) | `Ots`: what the sigscheme holds and what it adds to the devkit's `Spend`. |
| [`src/wallet.rs`](src/wallet.rs), [`src/wallet/`](src/wallet) | `Wallet`, the signing journal. |
| [`src/error.rs`](src/error.rs), [`src/result.rs`](src/result.rs) | `Error` and `Result`. |
| [`examples/`](examples) | `demo`, the walkthrough, and `bench`, which prints the tables of [costs](docs/costs.md). |
| [`tests/spend.rs`](tests/spend.rs) | The life of an account: open, receive, pay, renew the keys, change the controller. |
| [`tests/adversarial.rs`](tests/adversarial.rs) | A signed spend, changed after signing, and signatures that do not take its place. |
| [`tests/replay.rs`](tests/replay.rs) | One signature for one transaction, one account and one public key, and which public key a key may install. |
| [`tests/layouts.rs`](tests/layouts.rs) | Where the account and its controller stand. |
| [`tests/path.rs`](tests/path.rs) | The sigscheme behind policies it does not know. |
| [`tests/tokens.rs`](tests/tokens.rs) | KCC-20 tokens beside KAS under one signature. |
| [`tests/bounds.rs`](tests/bounds.rs) | Large spends, with no bound on inputs or outputs. |
| [`tests/wallet_journal.rs`](tests/wallet_journal.rs) | The signing journal. |
| [`tests/generated.rs`](tests/generated.rs) | The checked-in Silverscript, the script's size and the opcodes the compiler emits. |
| [`tests/common/`](tests/common/mod.rs), [`tests/contracts/`](tests/contracts) | The fixtures, among them `pass.ag`, a policy that names one output and has no rule about the account. Never name it in a real account. |
| [`docs/protocol.md`](docs/protocol.md) | The one-time signature, the public key, the witness, and what the key signs: the engine's signing hash. |
| [`docs/wallet.md`](docs/wallet.md) | The signing journal. |
| [`docs/security.md`](docs/security.md) | What the sigscheme guarantees, the evidence, the assumptions, and what is not verified. |
| [`docs/costs.md`](docs/costs.md) | Sizes and masses, beside kaspa-ots-chain's. |
| [`docs/open-questions.md`](docs/open-questions.md) | What is still open. |
