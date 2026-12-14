# kaa-devkit-argent

The kit a wallet and a controller's crate build transactions with, on
the Argent runtime. The account itself, its script and its address, is
[kaa-core-account](../../core/account/README.md), which builds and checks nothing.
This crate opens accounts and controllers and checks their openings,
lays them out in a transaction, checks a transaction before anything is
signed, signs through a sigscheme, moves tokens, and runs the finished
transaction in Rusty Kaspa's script engine before it hands it out. It
knows no controller. What a wallet holds of an account and checks, the
account's live output, coins, the check of an opening, a policy and the
run in the script engine, is [kaa-devkit-wallet](../wallet/README.md),
which needs no Argent; this crate builds on it.

Every part of it is written in Argent's terms: a controller's state is
handed over as Argent values, and transactions are built with the Argent
runtime's builder. That is why it is a devkit of its own and carries
Argent in its name. A controller written another way needs only the
account's scripts, which do not depend on Argent.

## Using it

The kit does not talk to a node: callers supply outpoints and UTXO
entries they have verified on their network. A wallet keeps the account
and its controller as `Spend::successors` returns them after each spend.
Their outputs are P2SH, so the chain shows the state an output holds only
once it is spent.

| Item | What it is |
| --- | --- |
| `Kit` | A transaction builder over the apps of the controllers in use (their compiled Argent programs) and token programs. `Kit::new` and `Kit::holding` make one. It holds the account and the address it opens, pays and spends (`framework`, a `Framework` of kaa-devkit-wallet), derives the script and witness of an output of any of its apps (`actor_script`, `unlock`), opens new lineages (`launch`, `launch_script`), and appends coins (`address_input`). |
| `AccountCoinExt` | What the kit adds to an `AccountCoin` of kaa-devkit-wallet: `genesis` opens one, `begin`, `enter` and `enter_closing` lay it out in a transaction, `successor_output` gives its successor's output, and `spend` starts a spend. Its constants are where the builder lays out one account: `ACCOUNT_INPUT`, `CONTROLLER_INPUT` and `ACCOUNT_OUTPUT`. |
| `Contracts`, `Compiled` | A controller's Argent sources, which its crate holds as a constant `CONTRACTS`, and the app they compile to. `Contracts::compile` compiles them; `compile_edited`, under the feature `test-hooks` that only tests turn on, compiles a copy with one rule taken out. `Compiled::kit` puts the app into a `Kit` beside the apps of the other controllers a transaction contains, `kit_holding` adds KCC-20 token programs, and `script_len` gives the length of the controller's script. |
| `ArtifactExt` | What the kit asks of a compiled app: `entry_witness`, the witness that spends an output of any of its contracts, which `Kit::unlock` returns for the kit's own apps and a test uses to build what the runtime would refuse to. |
| `Controller` | The trait every controller's crate implements for its live output: its script, opening, the check of an opening and of a live output, and its successor. |
| `SigScheme`, `Signer` | What a sigscheme's crate adds: what its key signs, given the engine's signing hash, and the arguments of its witness. `Signer` adds signing with a key the caller holds. |
| `Spend` | The spend builder every sigscheme signs with: one transaction of an account. |
| `kcc20::Transfer` | A KCC-20 transfer of the account's tokens inside a spend ([tokens](../../core/account/docs/tokens.md)). |

A wallet follows this flow:

1. **Open.** The controller's crate opens the controller and verifies
   it (`Controller::genesis`, `Controller::verify_genesis`).
   `AccountCoin::genesis` opens the account that names it, and
   `AccountCoin::verify_genesis` checks the opening and gives the account
   ID.
2. **Receive.** `Address::p2sh` of kaa-core-account gives the address.
   Payments arrive as coins, which `Framework::check_coins` of
   kaa-devkit-wallet confirms. Tokens
   arrive as outputs owned by the account ID
   (`kcc20::TokenState::held_by`).
3. **Pay.** `AccountCoin::spend` starts a `Spend` with the sigscheme that
   signs and what it holds afterwards. The caller adds the policies
   between the account and the sigscheme (`path`), coins, outputs, token
   transfers, lock time and, if it likes, another order of the outputs
   (`output_order`). `message` gives what the key signs, `assemble` or
   `prove` the transaction with the signature, and `successors` the
   account and the sigscheme afterwards.
4. **Change the controller.** `Spend::next_controller` makes the account
   come back naming another controller. The current controller approves
   that like any other part of the spend.
5. **Close.** `Spend::close` closes the account. Its controller approves
   that too, and the spend takes the account's reserve and coins
   wherever its outputs say.

```rust
let kit = Kit::new(&[&sigscheme_app])?;  // the compiled apps of the controllers in use
let initial = kit.framework.account(controller.id())?;
// `funding` is any output the wallet can unlock, and `unlock` unlocks it.
let opening = AccountCoin::genesis(&kit, &funding, unlock, &initial, reserve, &[])?;
let account = AccountCoin::verify_genesis(&opening, &initial)?;
let address = kit.framework.address(account.id)?.p2sh(Prefix::Mainnet);

let spend = account.spend(controller, next_state).coins(coins).outputs(payments);
let signature = spend.sign(&kit, &key)?;             // or sign spend.message(&kit)? elsewhere
let tx = spend.prove(&kit, &signature)?;             // runs every input, checks the relay fee
let (account, controller) = spend.successors(&tx)?;
```

The [Schnorr sigscheme](../../examples/sigscheme/schnorr/README.md) shows the whole
flow with a real controller, from its opening on.

In a payment the builder lays the account out at input 0, the policies
of the path after it and the sigscheme behind them, then the coins and
the token inputs. Further accounts that the same signature covers
(`Spend::beside`) stand right before the policy each names. A spend that
changes a policy, a [repair](../../README.md#the-recovery-policy),
says so with `Spend::repair`, and the [recovery
policy](../../examples/policy/recovery/README.md) shows how a repair is laid out.
Every check runs before a signing hash leaves the builder, so before any
key signs: [the account's security notes](../../core/account/docs/security.md#what-the-library-refuses)
list each refusal.

### The run in the script engine

`Spend::prove` runs every input of the finished transaction in Rusty
Kaspa's script engine, under the budget the transaction commits, and
checks that the fee reaches the default relay floor
(`TransactionExt::check_relay` of kaa-devkit-wallet). A wallet
whose sigscheme signs once, as the one-time-signature sigscheme's does,
relies on it: it releases a signature only for a transaction that
passed. This is local execution with covenant rules on. It is not
acceptance by a node: mempool policy and relay are not exercised.

## Limits

- **One signer per spend.** The spend builder signs with one sigscheme.
  It covers several accounts only when that one signature covers them
  all. A transaction in which several sigschemes sign is built by hand.
- **Argent only.** A controller written without Argent cannot use the
  `Controller` trait or the spend builder as they are.
- **No tests of its own.** Every crate's tests build through it: the
  account's, each sigscheme's and the recovery policy's.

## Layout

| Path | What it holds |
| --- | --- |
| [`src/kit.rs`](src/kit.rs) | `Kit`. |
| [`src/account_coin_ext.rs`](src/account_coin_ext.rs) | `AccountCoinExt`. |
| [`src/artifact_ext.rs`](src/artifact_ext.rs) | `ArtifactExt`. |
| [`src/contracts.rs`](src/contracts.rs), [`src/compiled.rs`](src/compiled.rs) | `Contracts` and `Compiled`. |
| [`src/controller.rs`](src/controller.rs) | The `Controller` trait. |
| [`src/spend.rs`](src/spend.rs) | The `Spend` builder. |
| [`src/sig_scheme.rs`](src/sig_scheme.rs), [`src/signer.rs`](src/signer.rs) | The `SigScheme` and `Signer` traits. |
| [`src/signing_hash.rs`](src/signing_hash.rs), [`src/transaction_changed.rs`](src/transaction_changed.rs) | `SigningHash` and `TransactionChanged`. |
| [`src/kcc20.rs`](src/kcc20.rs), [`src/kcc20/`](src/kcc20) | KCC-20 tokens held by an account. |
