# The crate

`kaa-sigscheme-ots` as a Rust library and two binaries. Nothing here
talks to a node: callers supply outpoints and UTXO entries they have
verified on their intended network.

The crate depends on kaa-account, for the framework, and on Argent,
for the compiler and its runtime. The one-time signature is its own
copy of kaspa-ots-chain's, in [`ots.rs`](ots.rs). It does not depend on
kaa-policy-recovery and knows no policy. A policy
reaches it as a `kaa_account::Policy`, which the policy's own crate makes.

The assembly of a transaction is not this crate's code any more. It is
kaa-account's spend builder ([`crates/account/src/spend.rs`](../../account/src/spend.rs)),
which the three signing libraries of this workspace share: the engine's
signing hash (`spend::signing_hash`), the fee (`spend::fee`), the
layout, the checks, the assembly and the run in the script engine. What
stays here is this controller's own: the message and the helper
signature, the witness, the `SigScheme` impl, whose `check_spend`
refuses a guard that stays in place or becomes zero and a token input
or kept output open to borrowing, and the key chain and its journal.

| Module | What it holds |
| --- | --- |
| [`lib.rs`](lib.rs) | The crate's description and its re-exports: this crate's own types, kaa-account's `Account`, `AccountState`, `Beside`, `Coin`, `Controller`, `Kit`, `Output`, `Policy`, `Result`, `SigScheme`, `Word` and its module `kcc20`, and from `ots` the `Signature`, `SigningKey` and `link`. |
| [`ots.rs`](ots.rs) | The one-time signature, copied from kaspa-ots-chain at commit `1ceab42` with this package's tags: `SigningKey` (its `public_key` and `sign`), `Signature`, `verify`, `link`, `spend_digest` and `digits_of`. Every tag of the package is a private one-byte constant here, spelled in the one function that makes its hash. The module comment says what differs from kaspa-ots-chain. |
| [`scripts.rs`](scripts.rs) | `Scripts` compiles the one script of this package. `Scripts::kit(framework, others)` and `Scripts::kit_holding(framework, others, tokens)` make kaa-account's `Kit` with this script in it, the apps of whatever policies stand in a transaction, and the token programs a wallet moves. `Scripts::apps()` hands the compiled app to a kit that somebody else assembles. `Ots` and `OtsState` describe the output, and `Ots` is a kaa-account `Controller`. From that trait come its script (`Ots::script`), the transaction that opens it (`Ots::genesis`) and the check of that opening (`Ots::verify_genesis`). `Ots::check` says whether an output is the live controller it claims to be, `check_named_by` also whether an account names it, and `successor` reads it back after a transaction it signed at a given input. `check_state` refuses a zero guard. The witness that spends it is `Ots::unlock`, or `Ots::unlock_with_helper` with a helper signature of the caller's. |
| [`message.rs`](message.rs) | The exact bytes a signature covers: `SpendMessage`, and the `m` it ends in. `helper_signature` signs `m` with the public helper key. `m` itself is computed by kaa-account's `spend::signing_hash`, and a transaction's fee by its `spend::fee`. Must match the contract byte for byte. |
| [`spend.rs`](spend.rs) | `Spend`, which is `kaa_account::Spend<Ots>`: one transaction of an account that this controller signs, from plan to assembled and executed transaction. It holds the account, the `path` of policies between the account and the controller, whether the spend is a `repair`, the `signer`, the controller the account names afterwards (`next_controller`), what the signer holds afterwards (`next`, an `OtsState` with the next guard), the coins at the address it spends, its outputs, the KCC-20 transfers it makes, the lock time, and further accounts the caller names (`beside`). A spend starts as `account.spend(signer, next)`. The file holds the `SigScheme` impl: the message this controller's key signs, the arguments of its witness, and its own refusals (`check_spend`). kaa-account's `Account::check_input` checks that the index a witness carries points at the account it acts for, for a transaction laid out by hand. |
| [`wallet.rs`](wallet.rs) | `Wallet`: the signing journal that binds each one-time key to one message. It signs a spend the library has checked, and no bare message. Read [docs/wallet.md](../docs/wallet.md) before using it. |

| Binary | What it does |
| --- | --- |
| [`bin/demo.rs`](bin/demo.rs) | `cargo run --bin demo`: a walkthrough of nine steps with journals, for an account that names the controller directly. The two openings, two deposits, a payment, tokens received and paid, and the account handed to a second key chain. |
| [`bin/bench.rs`](bin/bench.rs) | `cargo run --bin bench`: prints the tables of [docs/measurements.md](../docs/measurements.md), for payments of an account that names the controller directly. |

## The signing path

```
Spend ──unsigned──▶ Transaction without witnesses ──signing_hash──▶ m
Spend ──check, m──▶ SpendMessage ──bytes──▶ 160-byte message
                                              │
                         SigningKey::sign (ots.rs)
                                              │
Spend + Signature ──assemble──▶ Transaction ──prove──▶ executed in the script engine
```

`Spend::message` takes `m` from the transaction the spend makes
without witnesses, compute budgets or storage mass (`Spend::unsigned`),
at the index of the controller that signs. The engine's signing hash
covers none of the three, so the assembled transaction has the same
`m`. `Spend::assemble` puts the signature, `m` and the helper
signature into the controller's witness, and refuses with
kaa-account's `TransactionChanged` if the transaction it built has
another `m` ([docs/protocol.md](../docs/protocol.md)). The diagram is
kaa-account's builder throughout: `Spend::message` calls this
controller's `SigScheme::message` for the `SpendMessage`, and
`Spend::assemble` its `SigScheme::arguments` for the witness.

The inputs of a `Spend` are the account, the path, the signing
controller, the coins and the token inputs, in that order. The signer
stands at input `Spend::signer_index()`, which is 1 plus the length of
the path plus the number of further accounts, and `Spend::first_free()`
is one more. `Spend::successors`
reads the account and the signer back from the transaction. The
successor of a policy is read with `Policy::successor`.

`Spend::check` checks what the library can see before a key is used:
the account names the first policy of the path, or the signer when the
path is empty. Every policy carries its covenant ID. No controller stands
twice. The guard moves on and is not zero. Every further input is a
coin or a token of this account. The scripts enforce the same rules. Checking first
gives a signer a reason instead of a failed execution
(`the_library_refuses_what_it_can_see_is_wrong_with_a_path` in
[`tests/path.rs`](../tests/path.rs)).

`Spend::message` then checks the transaction it lays out, before
anything is signed. The account is followed by the controller it names
and comes back as the one output bound to its input
(`Account::check_paired`). The
index the witness will carry points at the account
(`Account::check_input`,
`the_library_refuses_a_witness_index_that_does_not_point_at_the_account`
in [`tests/layouts.rs`](../tests/layouts.rs)). Each policy stands where
the library says, and a policy that holds the input before it, as the
spend path of a recovery policy does, does not stand behind an
input that changes, such as an account that moves
(`the_library_refuses_a_policy_that_holds_the_input_before_it_behind_an_input_that_changes`
in [`tests/path.rs`](../tests/path.rs)).

This crate does not know a policy's type. `Spend::check` reads what the
policy's crate says of it: the controller it asks for (`Policy::asks_for`)
and the covenant IDs its successor names (`Policy::names`). It refuses a
policy that asks for a controller the spend does not hold. A policy that
says nothing is read by its own script only, which refuses a
transaction without the output it names. `Wallet::authorize` runs every
input in the script engine and binds the key only after the transaction
has passed. `Wallet::sign` and `Spend::message` run the library's
checks and no script
(`the_journal_runs_a_path_before_it_binds_a_key` in
[`tests/path.rs`](../tests/path.rs) shows both). Signing with a raw `SigningKey`,
as the tests and the benchmark do, bypasses the journal and with it the
one-time guarantee.

A policy's script passes wherever the output it names is among the
inputs, whether or not the account leads to it. So a path can carry a
controller that has nothing to do with the payment, on a path of its
own that changes it, and every script passes. The library reads one
thing about that: whether a policy comes back under the script it has
(`Policy::changed` of kaa-account). `Spend::check` refuses a policy that
comes back changed unless the spend says `repair: true`. A spend that
does not say so changes no controller but the one that signs, and the
account only as `next_controller` says. With `repair: true` the library
signs for any changed policy on an account's way to the signer, and
refuses an account among the inputs that the caller did not name.
Whoever sets it has to read which policies change and into what
(`the_library_refuses_what_it_can_see_is_wrong_with_a_path` here, and
`a_payment_repairs_nothing_on_the_side` in the sibling package's
[`tests/signed_paths.rs`](../../policy-recovery/tests/signed_paths.rs)).

## Payments, moves and repairs are one assembly

What a `Spend` does follows from its fields.

- With an empty path and no `next_controller` it is a payment of an
  account that names the signer. Both binaries and every test file but
  [`tests/path.rs`](../tests/path.rs) use an empty path.
- With `next_controller` it also points the account at another
  controller. The signature covers that either way. Whether the
  transaction passes is up to the scripts: named directly, the key
  decides (`a_key_of_the_chain_can_move_the_account` in
  [`tests/wallet_journal.rs`](../tests/wallet_journal.rs), demo step 9).
- With policies in the path the signer stands behind them. A policy says
  what its controller holds afterwards. A recovery policy on its
  recovery path is such a policy, so a repair that has the account in it
  is the same assembly as a payment with `repair: true`, and the
  journal runs it before it binds a key. That is shown in the sibling
  package
  (`the_journal_assembles_a_repair_like_a_payment` in its
  [`tests/signed_paths.rs`](../../policy-recovery/tests/signed_paths.rs)).

A transaction with no account is no `Spend`. The parts to build one by
hand are here and in kaa-account: `spend::signing_hash` and
`SpendMessage` give the bytes to sign, and `Ots::unlock`
gives the witness of the controller that signs, with `m` and the helper
signature. The journal does not sign it: `Wallet::sign` takes a
`Spend`, as `Wallet::authorize` does, and signs no bare message,
because a message carries the signing hash of a transaction the journal
cannot see, which could hold an account the caller did not name. Such a
transaction is signed with a key held in memory, outside the one-time
guarantee. Several accounts under one signature are a `Spend` when the
caller names each (`Spend::beside`). See
[docs/wallet.md](../docs/wallet.md#spends-behind-policies-and-repairs).

`SpendMessage` names the controller that signs in `controller_id` and
the covenant ID of whatever stands at the account's input in
`account_id`, and `m` in `sighash`. `Ots::unlock` takes that
input as `account_input`: the script reads the covenant ID there. A
`Spend` gives it as `Spend::account_index`. That is input 0, unless the
spend changes a policy and has later policies that come back as they were:
those stand in front of the account, from input 0 on
(`Spend::policy_indexes` gives where each policy stands). The smallest spend the library builds has two inputs
and two outputs: the account, the controller and their successors. A
`Spend` always holds both
(`the_smallest_spend_is_the_account_and_its_controller` in
[`tests/spend.rs`](../tests/spend.rs)).

## What the library refuses

Before a key signs, `Spend::message` runs every check of the builder
and this controller's own. Among them, each shown by a test of this
package:

- An output of the caller's that pays to a script no transaction can
  spend (one that starts with OP_RETURN, one that does not parse, or
  the receive script of account ID zero), and an output of the caller's
  that continues the lineage of the account or of the signing
  controller, whose successors the builder makes itself
  (`the_library_pays_no_output_that_nobody_can_spend_and_makes_every_successor_itself`
  in [`tests/spend.rs`](../tests/spend.rs)).
- An account pointed at itself or at zero
  (`the_key_points_the_account_at_another_controller` in
  [`tests/spend.rs`](../tests/spend.rs)).
- A policy that asks for a controller the spend does not hold
  (`the_journal_runs_a_path_before_it_binds_a_key` in
  [`tests/path.rs`](../tests/path.rs)).
- A path the account does not lead along, a controller twice, a policy
  without its covenant ID, and a policy that comes back changed in a spend
  that is no repair
  (`the_library_refuses_what_it_can_see_is_wrong_with_a_path` in
  [`tests/path.rs`](../tests/path.rs)).
- A policy that holds the input before it behind an input that changes
  (`the_library_refuses_a_policy_that_holds_the_input_before_it_behind_an_input_that_changes`
  in [`tests/path.rs`](../tests/path.rs)).
- A witness index that does not point at the account
  (`the_library_refuses_a_witness_index_that_does_not_point_at_the_account`
  in [`tests/layouts.rs`](../tests/layouts.rs)).
- A guard that stays in place or becomes zero (`the_guard_must_move` in
  [`tests/replay.rs`](../tests/replay.rs)).
- A token input or kept token output open to borrowed receive
  (`a_top_up_voids_a_signature_over_an_open_token_output` in
  [`tests/tokens.rs`](../tests/tokens.rs)).

The builder's full list is in
[crates/account/docs/security.md](../../account/docs/security.md#properties-established).

## Tokens

Tokens are not this crate's code. `kcc20` is kaa-account's module,
re-exported: it reads a token program, lays a transfer out and checks it.
`Spend` puts the transfer's inputs and outputs after the coins and the
other outputs, and the signing hash covers them like every other input
and output. Both binaries read the reference token from the submodule
`upstream/kcc20-reference`.
