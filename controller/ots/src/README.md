# The crate

`kaa-controller-ots` as a Rust library and two binaries. Nothing here
talks to a node: callers supply outpoints and UTXO entries they have
verified on their intended network.

The crate depends on kaa-account, for the framework, on
kaspa-ots-chain, for the signer and the verifier's source, and on
Argent, for the compiler and its runtime. It does not
depend on kaa-controller-recoverable and knows no step. A step
reaches it as a `kaa_account::Step`, which the step's own crate makes.

| Module | What it holds |
| --- | --- |
| [`lib.rs`](lib.rs) | The crate's description and its re-exports: this crate's own types, kaa-account's `Account`, `AccountState`, `Coin`, `Output`, `Result`, `Step`, `Word` and its module `kcc20`, and kaspa-ots-chain's `Signature`, `SigningKey` and `link`. |
| [`scripts.rs`](scripts.rs) | `Scripts` compiles the one script of this package. `Scripts::kit(framework, others)` and `Scripts::kit_holding(framework, others, tokens)` make an `OtsKit`: the framework's `Kit` with this script in it, the apps of whatever steps stand in a transaction, and the token programs a wallet moves. `OtsKit` derefs to that `Kit`. `Scripts::app()` hands the compiled app to a kit that somebody else assembles. `OtsController` and `OtsState` describe the output. For it there is the witness that spends it (`ots_controller_unlock`), the transaction that opens it (`ots_controller_genesis`) and the check of that opening (`verify_ots_controller_genesis`). `OtsController::check` says whether an output is the live controller it claims to be, `check_named_by` also whether an account names it, and `successor` reads it back after a transaction it signed at a given input. |
| [`message.rs`](message.rs) | The exact bytes a signature covers: `SpendMessage`, and the `m` it ends in. `signing_hash` computes `m` with the engine's own function, `helper_signature` signs it with the public helper key, and `fee` gives a transaction's fee. Must match the contract byte for byte. |
| [`spend.rs`](spend.rs) | `Spend`: one transaction of an account that this controller signs, from plan to assembled and executed transaction. It holds the account, the `path` of steps between the account and the controller, the `signer`, the controller the account names afterwards (`next_controller`), the guard the signer holds afterwards (`previous`), the KAS assets it spends, its outputs, the KCC-20 transfers it makes and the lock time. `check_account_input` checks that the index a witness carries points at the account it acts for, for a transaction laid out by hand. |
| [`wallet.rs`](wallet.rs) | `Wallet`: the signing journal that binds each one-time key to one message. Read [docs/wallet.md](../docs/wallet.md) before using it. |

| Binary | What it does |
| --- | --- |
| [`bin/demo.rs`](bin/demo.rs) | `cargo run --bin demo`: a walkthrough of nine steps with journals, for an account that names the controller directly. The two openings, two deposits, a payment, tokens received and paid, and the account handed to a second key chain. |
| [`bin/bench.rs`](bin/bench.rs) | `cargo run --bin bench`: prints the tables of [docs/measurements.md](../docs/measurements.md), for payments of an account that names the controller directly. |

## The signing path

```
Spend ──unsigned──▶ Transaction without witnesses ──signing_hash──▶ m
Spend ──check, m──▶ SpendMessage ──bytes──▶ 170-byte message
                                              │
                         kaspa-ots-chain's SigningKey::sign_v2
                                              │
Spend + Signature ──assemble──▶ Transaction ──prove──▶ executed in the script engine
```

`Spend::message` takes `m` from the transaction the spend makes
without witnesses, compute budgets or storage mass (`Spend::unsigned`),
at the index of the controller that signs. The engine's signing hash
covers none of the three, so the assembled transaction has the same
`m`. `Spend::assemble` puts the signature, `m` and the helper
signature into the controller's witness, and refuses with
`MessageError::TransactionChanged` if the transaction it built has
another `m` ([docs/protocol.md](../docs/protocol.md)).

The inputs of a `Spend` are the account, the path, the signing
controller, the assets and the token inputs, in that order. The signer
stands at input `Spend::signer_index()`, which is 1 plus the length of
the path, and `Spend::first_free()` is one more. `Spend::successors`
reads the account and the signer back from the transaction. The
successor of a step is read with `Step::successor`.

`Spend::check` checks what the library can see before a key is used:
the account names the first step of the path, or the signer when the
path is empty. Every step carries its covenant ID. No controller stands
twice. The guard moves on. Every further input is an asset or a token
of this account. The scripts enforce the same rules. Checking first
gives a signer a reason instead of a failed execution
(`the_library_refuses_what_it_can_see_is_wrong_with_a_path` in
[`tests/path.rs`](../tests/path.rs)).

`Spend::message` then checks the transaction it lays out, before
anything is signed. The account is followed by the controller it names
and comes back at its own index (kaa-account's `check_paired`). The
index the witness will carry points at the account
(`check_account_input`,
`the_library_refuses_a_witness_index_that_does_not_point_at_the_account`
in [`tests/layouts.rs`](../tests/layouts.rs)). Each step stands where
the library says, and a step that holds the input before it, as the
spend path of a recoverable controller does, does not stand behind an
input that changes, such as an account that moves
(`the_library_refuses_a_step_that_holds_the_input_before_it_behind_an_input_that_changes`
in [`tests/path.rs`](../tests/path.rs)).

`Spend::check` cannot read what a step names, because this crate does
not know a step's type. The step's own script refuses a transaction
without the output it names. `Wallet::authorize` runs every input in
the script engine and binds the key only after the transaction has
passed. `Wallet::sign` and `Spend::message` run nothing
(`the_journal_runs_a_path_before_it_binds_a_key` in
[`tests/path.rs`](../tests/path.rs)). Signing with a raw `SigningKey`,
as the tests and the benchmark do, bypasses the journal and with it the
one-time guarantee.

A step's script passes wherever the output it names is among the
inputs, whether or not the account leads to it. So a path can carry a
controller that has nothing to do with the payment, on a path of its
own that changes it, and every script passes. The library reads one
thing about that: whether a step comes back under the script it has
(`Step::changed` of kaa-account). `Spend::check` refuses a step that
comes back changed unless the spend says `repair: true`. A spend that
does not say so changes no controller but the one that signs, and the
account only as `next_controller` says. With `repair: true` the library
signs for any changed step: whoever sets it has to read which steps
change and into what
(`the_library_refuses_what_it_can_see_is_wrong_with_a_path` here, and
`a_payment_repairs_nothing_on_the_side` in the sibling package's
[`tests/signed_paths.rs`](../../recoverable/tests/signed_paths.rs)).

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
- With steps in the path the signer stands behind them. A step says
  what its controller holds afterwards. A recoverable controller on its
  recovery path is such a step, so a repair that has the account in it
  is the same assembly as a payment with `repair: true`, and the
  journal runs it before it binds a key. That is shown in the sibling
  package
  (`the_journal_assembles_a_repair_like_a_payment` in its
  [`tests/signed_paths.rs`](../../recoverable/tests/signed_paths.rs)).

A transaction with no account, or with two, is no `Spend`. The parts to
build one by hand are here: `signing_hash` and `SpendMessage` give the
bytes to sign, and `ots_controller_unlock` gives the witness of the
controller that signs, with `m` and the helper signature. With a journal, such a message is signed by
`Wallet::sign`, which binds the key before any script has run. See
[docs/wallet.md](../docs/wallet.md#spends-behind-steps-and-repairs).

`SpendMessage` names the controller that signs in `controller_id` and
the covenant ID of whatever stands at the account's input in
`account_id`, and `m` in `sighash`. `ots_controller_unlock` takes that
input as `account_input`: the script reads the covenant ID there. A
`Spend` gives it as `Spend::account_index`. That is input 0, unless the
spend changes a step and has later steps that come back as they were:
those stand in front of the account, from input 0 on
(`Spend::step_indexes` gives where each step stands). The smallest spend the library builds has two inputs
and two outputs: the account, the controller and their successors. A
`Spend` always holds both
(`the_smallest_spend_is_the_account_and_its_controller` in
[`tests/spend.rs`](../tests/spend.rs)).

## Tokens

Tokens are not this crate's code. `kcc20` is kaa-account's module,
re-exported: it reads a token program, lays a transfer out and checks it.
`Spend` puts the transfer's inputs and outputs after the assets and the
other outputs, and the signing hash covers them like every other input
and output. Both binaries read the reference token from the submodule
`upstream/kcc20-reference`.
