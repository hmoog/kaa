# kaa-core-devkit

What a wallet and a controller's crate hold of a KAA account, check
before anything is signed, and build transactions with. The account
itself, its script and its address, is
[kaa-core-account](../account/README.md). This crate holds an
opened account and the checks of a transaction that spends it, coins,
and the check of an opening. It opens accounts and controllers, lays
them into a transaction, checks that transaction before anything is
signed, signs through a sigscheme, moves tokens, and runs the finished
transaction in Rusty Kaspa's script engine before it hands it out.

Every part that builds a transaction is written in Argent's terms: a
controller's state is handed over as Argent values, and transactions are
built with the Argent runtime's builder. A controller written another
way needs only the account's scripts, which do not depend on Argent.

## Using it

The devkit does not talk to a node: callers supply outpoints and UTXO
entries they have verified on their network. A wallet keeps the account
and its controller as `Spend::successors` returns them after each spend.
Their outputs are P2SH, so the chain shows the state an output holds only
once it is spent.

| Item | What it is |
| --- | --- |
| `P2sh` | The scripts of kaa-core-account, which runs without `std`, in Kaspa's own types: `script_public_key()` of an account or an address, and `p2sh_address(prefix)`, the address that pays to the script's hash: for an `Address` the one a wallet hands out, and for an `Account` the address of the account's own script, which receives nothing. Every `RedeemScript` of kaa-core-account has it. |
| `Live` | One live output of a covenant: its covenant ID, its coin and what it holds (`state`). A `Live<Account>` is an account's live output, holding the `Account` of kaa-core-account: `check` checks it and refuses an account that names zero, `next_account(operation)` is what it holds after an `AccountOperation` of kaa-core-account, or nothing if that closes it, and also refuses the account's own ID as the controller it names, `check_continued` and `check_closed` check a transaction that spends or closes it, `successor_output` is the output of its successor, and `successor` finds it again in that transaction. A controller's live output is a `Live` of what that controller holds: `check` checks it, and `successor` gives it after a transaction that spent it. |
| `AccountExt` | What a wallet asks of an `Account`: `try_new(controller)`, the account that names a controller, refused for zero, `check_names_a_controller`, the guard every account the devkit opens or names next passes, as an account that names zero is frozen, `genesis`, which opens the account out of a coin the wallet can unlock, and `verify_genesis`, which checks the opening of an account that holds it and gives the account, a `Live<Account>` with its account ID. |
| `AddressExt` | What a wallet asks of an `Address`: `try_new(account_id)`, the address of an account, refused for zero, and `check_coins`, which confirms that coins are unbound outputs at the address. |
| `Coin` | An outpoint with its UTXO entry. `Coin::genesis` spends it to fund one new output under any script as the first of a lineage, which is how an account and a controller are opened: no app is needed for it. `Coin::successor` finds a coin's successor in a transaction by its binding, and `successor_output` is the output that continues a coin's lineage under a script. |
| `Policy` | What a policy's crate adds to its `Controller`: a `Call` type for the ways through its script, and for each the entry, its arguments, what the policy holds afterwards, the controller it asks and whether it answers a caller that is changed. |
| `PolicyCall` | One policy on a spend's path, taken through one of its entries. Only `Live::call` makes one, from a live policy and a call: it checks the output and the state the policy holds afterwards, and encodes the witness. Whether the policy is changed is worked out from its successor's script (`changed`). A policy checks no signature, so its signature script is complete before anything is signed, but for the reference to its caller, which `signature_script` puts first. `check_laid_in` checks where a transaction lays it in. |
| `TransactionExt` | What a wallet asks of a Kaspa `Transaction`: `verify_singleton_genesis`, that it opens a lineage as one output of the expected script, which every check of an opening rests on; `input_index`, the input that spends an outpoint; its `signing_hash` and `fee`; `commit_storage_mass`; `execute`, every input in Rusty Kaspa's script engine under its committed budget; and `check_relay`, the fee against the default relay floor. |
| `Word` | 32 bytes as a script holds them. |
| `ArtifactExt` | What the devkit asks of a compiled app: `entry_signature_script`, the signature script that spends an output of any of its contracts, which `Controller::signature_script` returns for a controller's own app and a test uses to build what the runtime would refuse to. |
| `Controller` | The trait every controller's crate implements for what its controller holds: its actor, its compiled app, how its state is written for the Argent runtime, and what its library refuses in a state (`check`). The compiled app is `ARTIFACT`, the artifact the Argent compiler writes for the controller's sources, which the crate ships: `app` gives it as an Argent `Artifact`, read once. Nothing is compiled when the library runs. A state then has its script public key (`script_public_key`), its opening and the check of one (`genesis`, `verify_genesis`), and the signature script that spends it through any entry, with the reference to its caller (`signature_script`) or without it, as a policy hands it out (`signature_script_after_caller_ref`). |
| `SigScheme` | What a sigscheme's crate adds: what its key signs, given the engine's signing hash (`message`), how it signs (`sign`), the arguments of its witness, and what it refuses beyond the spend's own checks. |
| `Spend` | What one signature of a sigscheme authorizes: an account and what the spend does to it (`account_operation`, an `AccountOperation` of kaa-core-account), the policies between it and the sigscheme, the sigscheme, coins and token transfers, and what it pays: its `outputs`, and its `fee` if it takes its change, one output at the account's address with what its inputs hold beyond its outputs and the fee. `Spend::new` starts one that keeps the account. `entries` gives the UTXO entries it spends, in input order, and after a transaction `successors` gives the account and the sigscheme, and `change` the coin that came back. `authorize` builds the transaction of the spend alone with the signer it is given. `message` gives what its key signs for the transaction a context describes, and `assemble` and `assemble_relayable` build that transaction over the apps the spend runs (`apps`), its sigscheme's and its tokens', and run every input. |
| `TxContextExt` | What the devkit adds to an Argent `TxContext`, the description of a transaction: `spend` lays a `Spend` into it and leaves the witness of its sigscheme open, `signature` puts a signature into that witness, `account` appends an account as the next input and, unless its `AccountOperation` closes it, its successor as the next output, `coin` appends a coin at an account's address, and `entries` gives the UTXO entries it spends, in input order. `assemble` builds the transaction it describes over the apps given, those of its actors, runs every input and commits the storage mass, and `unsigned` gives that transaction as the engine's signing hash covers it. |
| `kcc20::Transfer` | A KCC-20 transfer of the account's tokens inside a spend ([tokens](docs/tokens.md)). |
| `prelude` | The devkit's traits in one import, `use kaa_core_devkit::prelude::*;`: the extension traits above, `Controller` and `SigScheme`. |
| `Error`, `Result` | Why the devkit refuses, one variant for each reason, with the outpoint, the index or the covenant ID it is about, and the result of its fallible functions. What the script engine refuses is `Error::Engine`, with the engine's own error, what the token code refuses `Error::Token` with a `kcc20::Error`, and what the Argent runtime refuses `Error::Builder`. A controller's crate has refusals of its own: `Error::controller` takes one, the devkit carries it as `Error::Controller`, and `Error::controller_ref` gives it back as the crate's own type. A state the signing controller's library refuses for after a spend is `Error::NextState`. |

A wallet follows this flow:

1. **Open.** The controller's crate opens the controller and verifies
   it (`Controller::genesis`, `Controller::verify_genesis`).
   `AccountExt::genesis` opens the account that names it, and
   `AccountExt::verify_genesis` checks the opening
   and gives the account ID.
2. **Receive.** `P2sh::p2sh_address`, on the `Address`
   of `AddressExt::try_new`, gives the address.
   Payments arrive as coins, which `AddressExt::check_coins`
   confirms. Tokens
   arrive as outputs owned by the account ID
   (`kcc20::TokenState::held_by`).
3. **Pay.** `Spend::new` starts a `Spend` with the sigscheme that signs
   and what it holds afterwards. The caller adds the policies between
   the account and the sigscheme (`path`), coins and token transfers,
   the outputs it pays to (`outputs`) and its fee (`fee`): what the
   spend's inputs hold beyond both comes back at the account's address.
   `Spend::authorize` builds the transaction of that spend alone: it
   runs every check, hands what the key signs to the signer it is given,
   and builds and runs the signed transaction. A key held elsewhere, or
   a transaction with other parts, takes the three steps it is made of
   one by one. `TxContextExt::spend` lays the spend into an Argent
   `TxContext` and leaves the witness of its sigscheme open. Whatever
   else a transaction holds is the caller's to add to the context: a
   lock time, an ordinary coin that pays the fee. `Spend::message`
   checks the finished context and gives what the key signs,
   `TxContextExt::signature` puts the signature in, and
   `Spend::assemble_relayable` builds the transaction and runs it.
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
use kaa_core_account::{Account, Address};
use kaa_core_devkit::{Spend, prelude::*};

let initial = Account::try_new(controller.id)?;  // `controller` is a `Live<Mine>`, a sigscheme
// `funding` is any output the wallet can unlock, and `signature_script` unlocks it.
let opening = initial.genesis(&funding, signature_script, reserve, &[])?;
let account = initial.verify_genesis(&opening)?;
let address = Address::try_new(account.id)?.p2sh_address(Prefix::Mainnet);

let spend = Spend::new(&account, &controller, next_state)
    .coins(coins)
    .outputs(vec![payee])
    .fee(fee);  // what is left comes back at the account's address
// Every check of the transaction, the signature by the sigscheme's key over what the spend gives
// it, and the run of every input with the check of the relay fee.
let tx = spend.authorize(|message| sign(message))?;
let (account, controller) = spend.successors(&tx)?;
let change = spend.change(&tx)?;  // the coin that came back, if anything was left
```

The [Schnorr sigscheme](../../examples/sigscheme/schnorr/README.md)
shows the whole flow with a real controller, from its opening on.

`TxContextExt::spend` lays the account in as the next input of the
context, the policies of the path after it and the sigscheme behind
them, then the coins and the token inputs. Each successor is appended as
an output bound to its input, and is found by that binding wherever it
stands, so the caller may move the outputs. The spend's own outputs
follow the successors, the token outputs follow those, and the change
comes last. The spend writes each controller the
[reference](../account/README.md#the-caller-reference) to the
input before it, its caller: as changed if the account is changed, or a
policy before it on the path is. So a spend that changes a policy, a
[repair](../../README.md#the-recovery-policy), is one whose path holds
that policy changed, and the [recovery
policy](../../examples/policy/recovery/README.md) shows how one is laid
out.

The key signs between two steps of the caller. `Spend::message` runs
every check on the transaction the context describes, and only then
gives what the key signs: [the account's security
notes](../account/docs/security.md#what-the-library-refuses) list each
refusal. The signature covers the whole transaction, so the spend gives
no message for a transaction with an input of a covenant it does not
spend, or a coin at the account's address that it does not take. Whoever
holds the key signs the message, wherever that is, and
`TxContextExt::signature` puts the signature into the witness. A context
whose witness is still open is not assembled.

### The run in the script engine

`Spend::assemble` builds a context and runs every input of the finished
transaction in Rusty Kaspa's script engine, under the budget the
transaction commits. `Spend::assemble_relayable` checks as well that the
fee reaches the default relay floor (`TransactionExt::check_relay`). A
wallet whose sigscheme signs once, as the one-time-signature sigscheme's
does, relies on it: it releases a signature only for a transaction that
passed. This is local execution with covenant rules on. It is not
acceptance by a node: mempool policy and relay are not exercised.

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

## Tests

Every controller in these tests is an open controller of
[kaa-testing](../../testing/README.md), which checks nothing.

| Property | Test |
| --- | --- |
| An account opens as exactly one output of the account script, naming the expected controller, under the covenant ID consensus derives for it. | `genesis_creates_one_verified_account` |
| `AccountExt::verify_genesis` refuses every other opening: another controller than the one expected, a second output under the ID, another value than the ID commits to, and the opening of a controller. Ordinary change beside the account is fine. | `genesis_verification_rejects_wrong_state_and_ambiguous_lineages` |
| kaa-core-account writes a script for any covenant ID. `AccountExt::try_new` refuses a controller of zero, and `AddressExt::try_new` account ID zero. | `the_scripts_take_zero_and_the_wallet_layer_refuses_it` |
| `P2sh::p2sh_address` spells the address of an account for a network, as the P2SH address of the address script. It depends on the account ID alone: two accounts that name one controller have two addresses, and an account keeps its address when it comes to name another controller. | `the_receive_address_depends_on_the_account_id_alone` |
| `AddressExt::check_coins` counts only unbound outputs at the account's own address: not a coin of another account, an ordinary coin or the account itself, and not an output with the right script that carries a covenant ID. | `the_library_counts_only_unbound_coins_at_the_accounts_own_script_as_its_own` |

What the devkit refuses in a transaction before anything is signed is
listed with the account, in its [security
notes](../account/docs/security.md#what-the-library-refuses).

## Layout

| Path | What it holds |
| --- | --- |
| [`src/builder.rs`](src/builder.rs), [`src/apps.rs`](src/apps.rs) | The Argent runtime's builder over the apps a transaction runs, and each controller's app, read once. Private. |
| [`src/p2sh.rs`](src/p2sh.rs), [`src/word.rs`](src/word.rs) | `P2sh` and `Word`. |
| [`src/live.rs`](src/live.rs) | `Live`, and the checks of an account's and a controller's live output. |
| [`src/coin.rs`](src/coin.rs) | `Coin`. |
| [`src/policy.rs`](src/policy.rs), [`src/policy_call.rs`](src/policy_call.rs) | The `Policy` trait and `PolicyCall`. |
| [`src/account_ext.rs`](src/account_ext.rs), [`src/address_ext.rs`](src/address_ext.rs), [`src/transaction_ext.rs`](src/transaction_ext.rs) | `AccountExt`, `AddressExt` and `TransactionExt`. |
| [`src/artifact_ext.rs`](src/artifact_ext.rs) | `ArtifactExt`. |
| [`src/controller.rs`](src/controller.rs) | The `Controller` trait. |
| [`src/spend.rs`](src/spend.rs) | `Spend`. |
| [`src/sig_scheme.rs`](src/sig_scheme.rs) | The `SigScheme` trait. |
| [`src/tx_context_ext.rs`](src/tx_context_ext.rs) | `TxContextExt`. |
| [`src/error.rs`](src/error.rs), [`src/result.rs`](src/result.rs) | `Error` and `Result`. |
| [`src/prelude.rs`](src/prelude.rs) | `prelude`. |
| [`src/kcc20.rs`](src/kcc20.rs), [`src/kcc20/`](src/kcc20) | KCC-20 tokens held by an account. |
| [`tests/opening.rs`](tests/opening.rs) | The opening of an account, and what the wallet layer refuses to write. |
| [`tests/address.rs`](tests/address.rs) | The address as a wallet holds it, and which coins count as the account's. |
| [`tests/checks.rs`](tests/checks.rs) | What the devkit refuses before anything is signed: the checks of an account in a transaction, and a policy's place in one. A transaction laid out by hand, built over the apps of its actors. |
| [`tests/spend.rs`](tests/spend.rs) | A `Spend` with the open controller of kaa-testing as its sigscheme: the three steps of a wallet, what a spend gives no message for, closing an account, a covenant the caller starts, and where token outputs may stand. |
| [`tests/kcc20.rs`](tests/kcc20.rs) | KCC-20 tokens held and moved by an account. Needs the submodule `upstream/kcc20-reference`. |
| [`tests/costs.rs`](tests/costs.rs) | What a token transfer adds to a transaction. |
| [`docs/tokens.md`](docs/tokens.md) | How an account holds and moves KCC-20 tokens. |
