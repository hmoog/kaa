# kaa-policy-closed

A policy for [kaa-account](../account/README.md) that names nothing and
refuses every transaction. Its output never moves, so whatever names it
is closed for good.

> **Status: experimental research code.** It is not production
> infrastructure and it is not audited. Do not use it with real funds
> and do not deploy it to mainnet. Every result here is an execution in
> Rusty Kaspa's script engine, run locally with covenant rules on. That
> is not acceptance by a node. Nothing has been submitted to a node or
> to any network. No security claim is made beyond what the tests show,
> and no claim of post-quantum security is made.

In kaa-account an **account** is a small output that names one other
output, its **controller**, by covenant ID and is spent only beside it.
A **policy** is a controller that names other controllers and checks no
signature: it asks for the output it names among the inputs
([kaa-account's guide for type authors](../account/docs/types.md#controllers-sigschemes-and-policies)).
The **closed policy** of this package is a policy that names nothing.
Its one entry refuses every witness, so an output of it is never spent.

That makes it a building block for closing things for good. It closes
whatever names it:

- **A slot of a policy.** A path of a policy that names a closed policy
  asks for an output that is never spent, so it never opens. The
  [recovery policy](../policy-recovery/README.md) names one to close a
  slot, and the last level of a chain of recoveries names one for
  recovery. Its tests show both
  (`a_controller_that_names_the_placeholder_for_recovery_cannot_take_its_recovery_path`,
  `a_controller_that_names_the_placeholder_for_spending_cannot_take_its_spend_path`
  and `the_last_level_names_the_placeholder_and_nothing_repairs_it` in
  kaa-policy-recovery). A recovery policy whose two slots both name
  closed policies never moves again, and neither does the account that
  names it. That follows from those tests and the rule of the account,
  and no test runs both slots closed.
- **An account.** An account that names a closed policy as its
  controller is spent only beside it, at the input right after the
  account, and the closed policy refuses there. So the account never
  moves again, and what it holds stays where it is: the coins at its
  address and its tokens. That is a burn
  (`an_account_that_names_the_closed_policy_never_moves_again` in
  [`tests/refusals.rs`](tests/refusals.rs)).

| Script | Size | Holds | Rule |
| --- | ---: | --- | --- |
| [`policy.ag`](contracts/policy.ag) | 30 bytes | nothing | The **closed policy**. It refuses every transaction. |

The script never reaches the chain. A closed policy's output holds a
pay-to-script-hash script, and the script bytes would stand only in the
witness of a transaction that spends the output. No such transaction
passes, so the size above is no cost on chain. What a closed policy
costs on chain is its output and the value locked in it.

## The script

Source: [`contracts/policy.ag`](contracts/policy.ag), 30 bytes compiled
(`the_script_size_is_the_recorded_one` in
[`tests/generated.rs`](tests/generated.rs)). The Silverscript the
compiler makes of it is checked in as
[`contracts/generated/Policy.sil`](contracts/generated/Policy.sil).

```
entry never() emits next: Policy {
    require(false);
    unrestricted(next.value);
    become next <- self;
}
```

The first line of its one entry, `never()`, is `require(false)`, which
fails for every witness. So no witness spends an output of this script.
That is an argument from the source. A test can show refused
transactions, not that every transaction is refused. The two lines after
it are what Argent asks of an entry that emits a successor: a word on
the successor's value, here that it is left free, which writes no rule,
and the successor itself.

The closed policy holds no state. So every closed policy is the same
script, and one is told from another by its covenant ID alone
(`the_closed_policy_is_one_output_and_refuses_to_be_spent`). Its state
is stored as an empty object
(`a_closed_policy_is_stored_and_read_back_as_it_was`).

`the_closed_policy_is_one_output_and_refuses_to_be_spent` in
[`tests/refusals.rs`](tests/refusals.rs) shows two refusals. In the
first the closed policy comes back as it was and every rule the
compiler writes for a successor is met. In the second it leaves alone
to an ordinary output. The closed policy's own script refuses both.

[`contracts/`](contracts/README.md) goes through the script line by
line.

## Opening, and what a closed path means

A closed policy is opened by one funding transaction that creates
exactly one output: its script holding its state, bound to a new
covenant ID. `Closed::genesis` builds that transaction, and
`Closed::verify_genesis` checks an opening: the transaction binds
exactly one output, that output holds the closed policy's script with
the stated state, and its covenant ID is the one derived for a lineage
that starts with it alone. The opening of another script is no opening
of a closed policy
(`the_closed_policy_is_one_output_and_refuses_to_be_spent`).

A name that no output carries closes a path as well. Zero is such a
name in a script that asks for its names at any input, as the recovery
policy does (`a_path_that_names_zero_opens_for_nothing` in
kaa-policy-recovery). The libraries refuse zero as a name all the same:
kaa-account's `Account::next` makes no account that names zero
(`the_key_points_the_account_at_another_controller` in
kaa-sigscheme-ots), and kaa-policy-recovery's `RecoverableState::check`
no recovery policy that names zero
(`a_path_that_names_zero_opens_for_nothing`). A closed policy is a live
output whose opening can be verified: "this path is closed" means that
the opening of the output named for it passed `Closed::verify_genesis`.

Nothing on chain checks what a named covenant ID is the ID of. So
nothing tells an account or a policy that names a closed policy from
one that names any other output. The libraries name controllers by
covenant ID (`AccountState::naming`, `Account::next`,
`Spend::next_controller` of kaa-account), and they cannot tell that an
ID belongs to a closed policy either. Whoever writes the name of a
closed policy into an account closes the account for good.

What a closed policy holds stays in it for good. In the tests that is
2 KAS for each.

## What the tests establish, and what they do not

6 tests in two files. Every transaction in them runs in Rusty Kaspa's
script engine with covenant rules on.
[`tests/README.md`](tests/README.md) describes the files and how a
refusal is checked.

| File | Tests | What it establishes |
| --- | ---: | --- |
| [`refusals.rs`](tests/refusals.rs) | 3 | The opening of a closed policy, its refusal of the only witness it has, an account that names it, which never moves again, and how a closed policy is stored. |
| [`generated.rs`](tests/generated.rs) | 3 | The checked-in Silverscript is current, the app holds one actor with one entry, and the script has the recorded size. |

What they do not establish:

- **Acceptance by a node.** No node, no mempool and no relay is
  exercised. Every input runs with no limit on script units, and no
  mass is computed.
- **That no transaction spends a closed policy.** The tests are
  concrete transactions. That every transaction is refused is the
  argument from the source above.
- **Tokens.** No test here holds a token. That an account which names a
  closed policy keeps its tokens follows from what a token of an
  account asks for: the account among the inputs, or a coin at its
  address, which asks for the account in turn
  ([kaa-account's `docs/tokens.md`](../account/docs/tokens.md)).

## Try it

This package is one of six in the kaa workspace. The
[root README](../../README.md) says how to get the upstream submodules
and lists the pinned versions. The contract is written in
[Argent](https://github.com/argent-lang/argent), and the tests compile
it through this crate when they run.

From this folder:

```sh
cargo test                                           # everything, 6 tests
cargo test --test generated -- --nocapture           # prints the script size
KAA_UPDATE_GENERATED=1 cargo test --test generated   # rewrites contracts/generated/
```

The first build takes several minutes: it compiles Rusty Kaspa's script
engine. Every key and coin in the tests is a public test value, and
nothing is submitted anywhere.

## Package layout

| Folder | What is in it |
| --- | --- |
| [`contracts/`](contracts/README.md) | The script, `policy.ag`, and its generated Silverscript. |
| [`src/`](src/README.md) | The Rust crate: the script, its output, its opening, the check of an opening, and the one witness its script has. |
| [`tests/`](tests/README.md) | The refusals, an account that names a closed policy, and the generated file. |

## Related packages

| Package | What it is |
| --- | --- |
| [`kaa-account`](../account/README.md) | The framework: the account and the address. Its [guide for type authors](../account/docs/types.md) says what a controller owes and what sigschemes and policies are. |
| [`kaa-policy-recovery`](../policy-recovery/README.md) | The recovery policy: a policy that names a spend controller and a recovery controller. A slot of it that names a closed policy is closed. It takes this crate as a dev-dependency for its tests and its example. This crate does not depend on it. |
