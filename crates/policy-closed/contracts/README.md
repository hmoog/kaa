# Contracts

The one script of this package, written in
[Argent](https://github.com/argent-lang/argent): one app with one actor
and one entry.

| File | What it is |
| --- | --- |
| [`policy.ag`](policy.ag) | The actor `Policy`, its state `PolicyState` (one 32-byte tag that nothing reads) and its one entry `never()`, which refuses every witness. The app is `KaaPolicyClosed`. |
| [`generated/`](generated/) | `Policy.sil`: the Silverscript the pinned Argent compiler produces for the actor. |

Compiled, the script is 109 bytes
(`the_script_size_is_the_recorded_one` in
[`tests/generated.rs`](../tests/generated.rs)). It never reaches the
chain: the output holds a pay-to-script-hash script, and the script
bytes would stand only in the witness of a transaction that spends it,
which no transaction does.

## The script, line by line

```
entry never() emits next: Policy {
    require(tag == byte[32](tag ^ byte[32](0xffff...ffff)));    // 1
    require(next.value == self.value);                          // 2
    become next <- self;                                        // 3
}
```

| Line | What it does |
| --- | --- |
| The entry | The one entry. It takes no argument, so its witness carries nothing, and it is declared to return exactly one successor of this actor. |
| 1 | The tag equals its bitwise complement. No 32 bytes do, so this line refuses every witness. |
| 2 | The successor keeps the value. |
| 3 | The successor holds this script with the same tag. |

The compiler writes two more rules for `emits next`, which stand in the
generated Silverscript and not in the source: the input authorizes
exactly one output, and that output holds this script.

That line 1 refuses every witness is an argument from the source. A
test can show refused transactions, not that every transaction is
refused. `the_closed_policy_is_one_output_and_refuses_to_be_spent` in
[`tests/refusals.rs`](../tests/refusals.rs) shows two: one in which
every rule the compiler writes for a successor is met, and one in which
the output leaves to an ordinary output.

The script names no covenant ID, asks for no input and reads no field
of the transaction but its own successor
(`the_app_holds_one_actor_with_one_entry` in
[`tests/generated.rs`](../tests/generated.rs)). It is a policy that
names nothing.

## `generated/`

The Silverscript the pinned Argent compiler produces for the actor. It
is checked in so that what actually runs can be read and diffed. A test
fails if the file is stale, or if the directory holds anything else
(`checked_in_silverscript_is_current`):

```sh
cargo test --test generated                          # compare
KAA_UPDATE_GENERATED=1 cargo test --test generated   # rewrite
```

Edit `policy.ag`, never the generated file.
