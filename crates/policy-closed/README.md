# kaa-policy-closed

The closed policy is an example
[policy](../../README.md#two-kinds-of-controller) that names nothing and
refuses every transaction. Its output never moves, so whatever names it
is closed for good. In the root README it ends the
[tree of controllers](../../README.md#policies-compose).

## How it works

```
entry never() emits next: Policy {
    require(false);
    unrestricted(next.value);
    become next <- self;
}
```

`require(false)` fails for every witness, so no transaction spends an
output of this script. The two lines after it are what Argent asks of
an entry that emits a successor: a word on the successor's value, here
that it is left free, which writes no rule, and the successor itself.
That every transaction is refused is an argument from the source. The
tests show refused transactions.

The state is empty. Every closed policy is the same script, 30 bytes,
told apart from another by its covenant ID alone. The script never
reaches the chain: an output of it is an ordinary P2SH output, and the
script would stand only in the witness of a spend, which never passes.
What a closed policy costs is its output and the value locked in it,
which stays there for good.

## What it is for

A path that asks for a closed policy asks for an output that is never
spent. So:

- **A slot of a policy is closed.** A path of the
  [recovery policy](../policy-recovery/README.md) that names a closed
  policy never opens, and the other path works as usual. The last
  level of a chain of recovery names one for recovery, and nothing
  repairs that level.
- **A recovery policy with a closed policy in both slots never moves
  again**, and neither does the account that names it.
- **An account that names a closed policy is frozen.** The account is
  spent only beside its controller, right after it, and the closed
  policy refuses there. The account never moves again, and what it holds
  stays where it is: its coins and its tokens. That is a burn.

A name that no output carries closes a path too. A closed policy is a
live output whose opening can be checked, so "this path is closed" can
be verified: the opening of the output named for it passes
`Closed::verify_genesis`.

## Using it

| Item | What it is |
| --- | --- |
| `Scripts` | The compiled script. `Scripts::kit` makes a kaa-account `Kit` that also holds the apps of whatever names a closed policy. |
| `ClosedState` | The empty state. |
| `Closed` | The live output of a closed policy, a kaa-account `Controller`. `Closed::genesis` builds its opening, `Closed::verify_genesis` checks one: one output, holding this script, under the covenant ID derived for a lineage that starts with it alone. |
| `Closed::unlock` | The only witness the script has, which it refuses. It exists so that tests can show the refusal. |

Open a closed policy, verify the opening, and write its covenant ID
where a slot or an account is to be closed. The crate hands out no
`Policy`: no transaction that spends a closed policy passes, so there is
nothing to sign.

**The library cannot tell a closed policy from any other controller.**
[kaa-account](../account/README.md) names controllers by covenant ID
(`AccountState::naming`, `Account::next`, `Spend::next_controller`), and
nothing on chain or in a library checks what a covenant ID is the ID of.
Whoever writes a closed policy's ID into an account freezes the account
for good, and no library refuses it.

## What the tests show

Every transaction runs in Rusty Kaspa's script engine with covenant
rules on. That is local execution, not acceptance by a node.

| Property | Test |
| --- | --- |
| A closed policy is opened as one output, and the opening of another script is no opening of one. Two closed policies are one script under two covenant IDs. The script refuses its only witness, with its successor in place and without. | `the_closed_policy_is_one_output_and_refuses_to_be_spent` |
| An account that names a closed policy is refused beside it, for a payment of its coin and for a move to another controller, and refuses without it. | `an_account_that_names_the_closed_policy_never_moves_again` |
| The state is stored as an empty object, and a state with a field is refused. | `a_closed_policy_is_stored_and_read_back_as_it_was` |
| The checked-in Silverscript is current. The app holds one actor with one entry, which takes no argument and refuses with `require(false)`, the state holds no field, and the source names no other output. The script is 30 bytes. | `checked_in_silverscript_is_current`, `the_app_holds_one_actor_with_one_entry`, `the_script_size_is_the_recorded_one` |
| A recovery policy that names a closed policy has that path closed, and nothing repairs the last level of a chain (in kaa-policy-recovery). | `a_policy_that_names_the_closed_policy_for_recovery_cannot_take_its_recovery_path`, `a_policy_that_names_the_closed_policy_for_spending_cannot_take_its_spend_path`, `the_last_level_names_the_closed_policy_and_nothing_repairs_it` |

Not shown by a test: that no transaction spends a closed policy, which
is the argument from the source; a recovery policy with both slots
closed, which follows from the two tests of a closed slot and the
account's rule; and tokens of a frozen account, which follows from a
token moving only beside its owner.

## Layout

| Path | What it is |
| --- | --- |
| `contracts/policy.ag` | The script. |
| `contracts/generated/Policy.sil` | The Silverscript the pinned Argent compiler writes for it, checked in. |
| `src/lib.rs` | The library. |
| `tests/refusals.rs` | The opening, the refusals, a frozen account and the stored state. |
| `tests/generated.rs` | The checked-in Silverscript, the entry and the script size. |
| `tests/common/` | Shared helpers that build transactions by hand. |

```sh
cargo test -p kaa-policy-closed
KAA_UPDATE_GENERATED=1 cargo test -p kaa-policy-closed --test generated   # rewrites contracts/generated/
```
