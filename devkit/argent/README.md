# kaa-devkit-argent

What a wallet and a controller's crate build transactions with, on the
Argent runtime. The account itself, its script and its address, is
[kaa-core-account](../../core/account/README.md). This crate opens
accounts and controllers and checks their openings, lays them into a
transaction, checks that transaction before anything is signed, signs
through a sigscheme, moves tokens, and runs the finished transaction in
Rusty Kaspa's script engine before it hands it out. What a wallet holds
of an account and checks, the account's live output, coins, the check of
an opening, a policy and the run in the script engine, is
[kaa-devkit-wallet](../wallet/README.md), which needs no Argent; this
crate builds on it.

Every part of it is written in Argent's terms: a controller's state is
handed over as Argent values, and transactions are built with the Argent
runtime's builder. That is why it is a devkit of its own and carries
Argent in its name. A controller written another way needs only the
account's scripts, which do not depend on Argent.

## Using it

The devkit does not talk to a node: callers supply outpoints and UTXO
entries they have verified on their network. A wallet keeps the account
and its controller as `Spend::successors` returns them after each spend.
Their outputs are P2SH, so the chain shows the state an output holds only
once it is spent.

| Item | What it is |
| --- | --- |
| `ArtifactExt` | What the devkit asks of a compiled app: `entry_signature_script`, the signature script that spends an output of any of its contracts, which `Controller::signature_script` returns for a controller's own app and a test uses to build what the runtime would refuse to. |
| `Controller` | The trait every controller's crate implements for what its controller holds: its actor, its compiled app, how its state is written for the Argent runtime, and what its library refuses in a state (`check`). The compiled app is `ARTIFACT`, the artifact the Argent compiler writes for the controller's sources, which the crate ships: `app` gives it as an Argent `Artifact`, read once. Nothing is compiled when the library runs. A state then has its script public key (`script_public_key`), its opening and the check of one (`genesis`, `verify_genesis`), and the signature script that spends it through any entry, with the reference to its caller (`signature_script`) or without it, as a policy hands it out (`signature_script_after_caller_ref`). `account_genesis` opens an account that names a controller already open, and `script_genesis` funds one output under any script as the first of a lineage: neither belongs to an app, so the transaction is built with the controller's. |
| `LiveExt` | What the devkit adds to a `Live` of kaa-devkit-wallet that holds a controller's state, one output of that controller: `check` checks a live output, and `successor` gives it after a transaction that spent it. |
| `SigScheme` | What a sigscheme's crate adds: what its key signs, given the engine's signing hash (`message`), how it signs (`sign`), the arguments of its witness, and what it refuses beyond the spend's own checks. |
| `Spend` | What one signature of a sigscheme authorizes: an account and what the spend does to it (`account_operation`, an `AccountOperation` of kaa-core-account), the policies between it and the sigscheme, the sigscheme, coins and token transfers, and what it pays: its `outputs`, and its `fee` if it takes its change, one output at the account's address with what its inputs hold beyond its outputs and the fee. `Spend::new` starts one that keeps the account. `entries` gives the UTXO entries it spends, in input order, and after a transaction `successors` gives the account and the sigscheme, and `change` the coin that came back. `message` gives what its key signs for the transaction a context describes, and `assemble` and `assemble_relayable` build that transaction over the apps the spend runs (`apps`), its sigscheme's and its tokens', and run every input. |
| `TxContextExt` | What the devkit adds to an Argent `TxContext`, the description of a transaction: `spend` lays a `Spend` into it and leaves the witness of its sigscheme open, `signature` puts a signature into that witness, `account` appends an account as the next input and, unless its `AccountOperation` closes it, its successor as the next output, `coin` appends a coin at an account's address, and `entries` gives the UTXO entries it spends, in input order. `assemble` builds the transaction it describes over the apps given, those of its actors, runs every input and commits the storage mass, and `unsigned` gives that transaction as the engine's signing hash covers it. |
| `kcc20::Transfer` | A KCC-20 transfer of the account's tokens inside a spend ([tokens](docs/tokens.md)). |
| `Error`, `Result` | Why the devkit refuses, and the result of its fallible functions. What kaa-devkit-wallet refuses is `Error::Wallet`, what the token code refuses `Error::Token` with a `kcc20::Error`, and what the Argent runtime refuses `Error::Builder`. A controller's crate has refusals of its own: `Error::controller` takes one, the devkit carries it as `Error::Controller`, and `Error::controller_ref` gives it back as the crate's own type. A state the signing controller's library refuses for after a spend is `Error::NextState`. |

A wallet follows this flow:

1. **Open.** The controller's crate opens the controller and verifies
   it (`Controller::genesis`, `Controller::verify_genesis`).
   `Controller::account_genesis` opens the account that names it, and
   `AccountExt::verify_genesis` of kaa-devkit-wallet checks the opening
   and gives the account ID.
2. **Receive.** `P2sh::p2sh_address` of kaa-devkit-wallet, on the `Address`
   of `AddressExt::try_new`, gives the address.
   Payments arrive as coins, which `AddressExt::check_coins` of
   kaa-devkit-wallet confirms. Tokens
   arrive as outputs owned by the account ID
   (`kcc20::TokenState::held_by`).
3. **Pay.** `Spend::new` starts a `Spend` with the sigscheme that signs
   and what it holds afterwards. The caller adds the policies between
   the account and the sigscheme (`path`), coins and token transfers,
   the outputs it pays to (`outputs`) and its fee (`fee`): what the
   spend's inputs hold beyond both comes back at the account's address.
   `TxContextExt::spend` lays the spend into an Argent `TxContext` and
   leaves the witness of its sigscheme open. On an empty context that is
   the whole transaction. Whatever else a transaction holds is the
   caller's to add to the context: a lock time, an ordinary coin that
   pays the fee. `Spend::message` checks the finished context and gives
   what the key signs, `TxContextExt::signature` puts the signature in,
   and `Spend::assemble_relayable` builds the transaction and runs it.
   `Spend::successors` gives the account and the sigscheme afterwards,
   and `Spend::change` the coin that came back at the address.
4. **Change the controller.** `Spend::change_controller` makes the account
   come back naming another controller. The current controller approves
   that like any other part of the spend.
5. **Close.** `Spend::close` closes the account. Its controller approves
   that too, and the account's reserve and coins go wherever the outputs
   of the transaction say. Nothing is released at the address of a
   closed account, so the library gives no message for a closing spend
   with an output there, and refuses one that would take its change
   there or keeps a token output for the account.

```rust
use argent_runtime::TxContext;
use kaa_core_account::{Account, Address};
use kaa_devkit_argent::{Controller, Spend, TxContextExt};
use kaa_devkit_wallet::{AccountExt, AddressExt, P2sh};

let initial = Account::try_new(controller.id)?;  // `controller` is a `Live<Mine>`, a sigscheme
// `funding` is any output the wallet can unlock, and `signature_script` unlocks it.
let opening = Mine::account_genesis(&funding, signature_script, &initial, reserve, &[])?;
let account = initial.verify_genesis(&opening)?;
let address = Address::try_new(account.id)?.p2sh_address(Prefix::Mainnet);

let spend = Spend::new(&account, &controller, next_state)
    .coins(coins)
    .outputs(vec![payee])
    .fee(fee);  // what is left comes back at the account's address
let context = TxContext::new().spend(&spend)?;  // the witness of the sigscheme stays open
// Every check of the transaction, then what the key signs for it.
let message = spend.message(&context)?;
let signature = sign(&message);  // with the sigscheme's key, wherever it is
// Runs every input, checks the relay fee.
let tx = spend.assemble_relayable(&context.signature(&spend, &signature)?)?;
let (account, controller) = spend.successors(&tx)?;
let change = spend.change(&tx)?;  // the coin that came back, if anything was left
```

The [Schnorr sigscheme](../../examples/sigscheme/schnorr/README.md) shows the whole
flow with a real controller, from its opening on.

`TxContextExt::spend` lays the account in as the next input of the
context, the policies of the path after it and the sigscheme behind
them, then the coins and the token inputs. Each successor is appended as
an output bound to its input, and is found by that binding wherever it
stands, so the caller may move the outputs. The spend's own outputs
follow the successors, the token outputs follow those, and the change
comes last. The spend writes each controller the
[reference](../../core/account/README.md#the-caller-reference) to the
input before it, its caller: as changed if the account is changed, or a
policy before it on the path is. So a spend that changes a policy, a
[repair](../../README.md#the-recovery-policy), is one whose path holds
that policy changed, and the [recovery
policy](../../examples/policy/recovery/README.md) shows how one is laid
out.

The key signs between two steps of the caller. `Spend::message` runs
every check on the transaction the context describes, and only then
gives what the key signs:
[the account's security notes](../../core/account/docs/security.md#what-the-library-refuses)
list each refusal. The signature covers the whole transaction, so the
spend gives no message for a transaction with an input of a covenant
it does not spend, or a coin at the account's address that it does not
take. Whoever holds the key signs the message, wherever that is, and
`TxContextExt::signature` puts the signature into the witness. A
context whose witness is still open is not assembled.

### The run in the script engine

`Spend::assemble` builds a context and runs every input of the finished
transaction in Rusty Kaspa's script engine, under the budget the
transaction commits. `Spend::assemble_relayable` checks as well that the
fee reaches the default relay floor (`TransactionExt::check_relay` of
kaa-devkit-wallet). A wallet whose sigscheme signs once, as the
one-time-signature sigscheme's does, relies on it: it releases a
signature only for a transaction that passed. This is local execution
with covenant rules on. It is not acceptance by a node: mempool policy
and relay are not exercised.

## Limits

- **One account and one signer per spend.** A spend covers one account,
  its policies and the one sigscheme that signs, and it signs in no
  transaction that holds an input of another covenant. A transaction of
  several accounts, or one in which several sigschemes sign, is built by
  hand: laid out as a context, and built with `TxContextExt::assemble`
  over the apps of its actors.
- **Argent only.** A controller written without Argent cannot use the
  `Controller` trait or `Spend` as they are.
- **Open controllers in its own tests.** The crate's tests sign with
  kaa-testing's open controller, whose script checks nothing. What a
  signature covers is tested with each sigscheme, in its crate.

## Layout

| Path | What it holds |
| --- | --- |
| [`src/builder.rs`](src/builder.rs), [`src/apps.rs`](src/apps.rs) | The Argent runtime's builder over the apps a transaction runs, and each controller's app, read once. Private. |
| [`src/artifact_ext.rs`](src/artifact_ext.rs) | `ArtifactExt`. |
| [`src/controller.rs`](src/controller.rs) | The `Controller` trait. |
| [`src/live_ext.rs`](src/live_ext.rs) | `LiveExt`. |
| [`src/spend.rs`](src/spend.rs) | `Spend`. |
| [`src/sig_scheme.rs`](src/sig_scheme.rs) | The `SigScheme` trait. |
| [`src/tx_context_ext.rs`](src/tx_context_ext.rs) | `TxContextExt`. |
| [`src/error.rs`](src/error.rs), [`src/result.rs`](src/result.rs) | `Error` and `Result`. |
| [`src/kcc20.rs`](src/kcc20.rs), [`src/kcc20/`](src/kcc20) | KCC-20 tokens held by an account. |
| [`tests/checks.rs`](tests/checks.rs) | What the devkits refuse before anything is signed: the account's checks of kaa-devkit-wallet and this crate's. A transaction laid out by hand, built over the apps of its actors. |
| [`tests/spend.rs`](tests/spend.rs) | A `Spend` with the open controller of kaa-testing as its sigscheme: the three steps of a wallet, what a spend gives no message for, closing an account, a covenant the caller starts, and where token outputs may stand. |
| [`tests/kcc20.rs`](tests/kcc20.rs) | KCC-20 tokens held and moved by an account. Needs the submodule `upstream/kcc20-reference`. |
| [`tests/costs.rs`](tests/costs.rs) | What a token transfer adds to a transaction. |
| [`docs/tokens.md`](docs/tokens.md) | How an account holds and moves KCC-20 tokens. |
