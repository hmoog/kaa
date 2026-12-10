# The recovery policy, rule by rule

The script is [`contracts/policy.ag`](../contracts/policy.ag), 237 bytes
compiled. The Silverscript the pinned Argent compiler writes for it is
checked in under [`contracts/generated/`](../contracts/generated/policy/Policy.sil).
This document goes through its rules, where it stands in a transaction
and how it is opened. What the rules add up to, and the test behind
each claim, is in [security.md](security.md).

## State and entries

| | |
| --- | --- |
| State | `spend` and `recovery`: the covenant IDs of the spend controller and of the recovery controller. |
| `spend()` | The spend path. It takes no argument. |
| `recover(next_spend, next_recovery)` | The recovery path. It takes the two names the policy holds afterwards. |

No entry takes a signature, and the witness of the spend path holds
nothing at all. Anybody can write either witness: the policy decides
nothing, the controller it is spent beside does. The app holds one
actor, so no other script can enter the lineage of a recovery policy.

## The spend path

```
entry spend() emits next: Policy {
    require(spend.co_spent());
    if (this.activeInputIndex > 0) {
        require(tx.outputs[OpAuthOutputIdx(this.activeInputIndex - 1, 0)].scriptPubKey == tx.inputs[this.activeInputIndex - 1].scriptPubKey);
    }
    require(next.value == self.value);
    become next <- self;
}
```

1. **The spend controller is among the inputs.** At least one input
   carries the covenant ID held as `spend`, at any index. That is the
   whole condition of the path: the policy follows that output and no
   other.
2. **The pin.** The input right before the policy comes back with the
   script it had. See below.
3. **The value stays.** The successor holds the value the policy held.
   A payment takes nothing out of the policy and puts nothing in.
4. **The policy comes back as it was.** `become next <- self`: its
   successor holds its script, and so both names.

### The pin

The account asks for the controller it names at the input right after
it. So the account that names a recovery policy stands right before it.
The pin requires that the first output that input authorizes holds the
script the input had. For an account that output is its successor, the
one output bound to it under the account ID, wherever it stands. The
account's script holds the ID of the controller it names, so the
account comes back naming the policy. Whoever holds the spend controller
cannot move the account away from its recovery controller.

- It finds the successor by its binding, not by its place. An output
  that holds the account's script at another index, outside every
  covenant, does not meet it.
- It compares scripts, not values. The account keeps its value by its
  own rule.
- It holds whatever stands right before the policy, not only an account:

  | Right before the policy | Result |
  | --- | --- |
  | The account that names it | passes, and the account still names the policy |
  | The same account, coming back naming another controller | refused |
  | An input whose first authorized output holds the script it had | passes |
  | A recovery policy on its recovery path, coming back with new names | refused |
  | An ordinary coin, even with its change paid to the script it had | refused: it authorizes no output |
  | Nothing: the policy stands at input 0 | passes |

At input 0 nothing stands before the policy, and no account that names
it can be in the transaction. So the pin asks for nothing there. That is
where a lower level stands in a repair. Refusing input 0 instead would
make the script one byte smaller and hold the account just as well, but
a repair through a lower level would then need one more covenant input
that comes back as it was, right before the lower level.

The pin holds the input before the policy and nothing else. In a repair
the account stands right before the level it names, the level being
repaired, never right before the lower level. So a lower level holds no
account, and a repair through it may also move the account.

## The recovery path

```
entry recover(byte[32] next_spend, byte[32] next_recovery) emits next: Policy {
    require(recovery.co_spent());
    require(next.value == self.value);
    PolicyState updated = { spend: next_spend, recovery: next_recovery };
    become next <- Policy(updated);
}
```

1. **The recovery controller is among the inputs.** At least one input
   carries the covenant ID held as `recovery`, at any index. That is the
   whole condition of the path.
2. **The value stays.** A repair takes nothing out of the policy and
   puts nothing in.
3. **The policy comes back holding the witness's names.**
   `become next <- Policy(updated)`: the successor holds the script with
   exactly the two names of the witness. A successor with the old names,
   or with other names, is refused.

The path looks at nothing else:

- **The account.** It may be absent. If it is in the transaction, it
  may come back naming another controller.
- **The rest of the transaction.** A repair may pay out what the account
  holds.
- **What the names are.** A name that no output carries closes the path
  that names it. Zero is such a name: no input counts as an input of
  covenant zero. The policy's own ID opens the path that names it to
  anybody, because the policy is itself an input of its own covenant.
  The account's ID as the spend name opens the spend path beside the
  account alone. [security.md](security.md#names-the-script-does-not-judge)
  lists these cases.

## What the compiler writes

Both entries are declared `emits next: Policy`. For that the compiler
writes rules that stand in the Silverscript and not in the source:

```
require(OpAuthOutputCount(this.activeInputIndex) == 1);
int gen__next_output_idx = OpAuthOutputIdx(this.activeInputIndex, 0);
```

The policy's input authorizes exactly one output, and that output is its
successor, wherever it stands. On the spend path the successor holds the
same script (`become next <- self`). On the recovery path it holds the
script with the new state (`validateOutputState(gen__next_output_idx,
updated)`). These rules make the policy's covenant ID mean one output of
this script for as long as the lineage lives. The value rule stands in
the source because the compiler insists that every entry says something
about the value of what it emits.

## Where the policy stands

No script fixes the policy's input index or the index of its successor.
Each successor is the one output bound to its input, and outputs stand
in any order the caller gives.

**In a payment**, as the spend builder of kaa-account lays it out:

| Input | What stands there | Comes back |
| ---: | --- | --- |
| 0 | the account | as it was |
| 1 | the recovery policy, on its spend path | as it was |
| 2 | the spend controller, a sigscheme | as its own script says |
| 3 and on | coins at the account's address | as payments and change |

The account may stand at any input, as long as the policy stands right
after it.

**In a repair** with the account, the spend builder puts every level
that takes its spend path in front of the account, from input 0 on.
Then come the account, each level on its recovery path from the top
down, the sigscheme that signs and the coins. The
[README](../README.md#chains-of-recovery) shows the two repairs of a
chain of three levels. When a sigscheme stands in the recovery slot, no
level takes its spend path: the account, the policy on its recovery
path, the sigscheme and the coins stand in that order.

**In a repair without the account**, a coin pays the fee, and the
policy on its recovery path stands anywhere beside its recovery
controller. A lower level on its spend path stands at input 0 or right
after an input that comes back as it was. The spend builder starts every
transaction at an account, so such a repair is built by hand.

## How it is opened

A recovery policy is opened by one funding transaction that creates
exactly one output: its script holding its two names, bound to a new
covenant ID that is derived from the funding outpoint and that output.
`Recoverable::genesis` builds it.

A recovery policy holds the IDs of the outputs it names, so it is opened
after them, and the account that names it after it. A chain of three
levels is opened in this order:

1. the closed policy;
2. the spend controller of level 3, then level 3;
3. the spend controller of level 2, then level 2;
4. the spend controller of level 1, then level 1;
5. the account, or an account that exists moves behind level 1.

`Recoverable::verify_genesis` accepts an opening only if:

1. the funding transaction binds exactly one output;
2. that output holds the policy's script with the two names stated;
3. its covenant ID is the one derived for a lineage that starts with
   this output alone;
4. the names can be the two controllers of the policy: neither is zero,
   they differ, and neither is the policy's own ID
   (`RecoverableState::check`).

An opening says what a lineage started as. Every later output of the
lineage holds the same script, and the names move on with every repair.
What a name leads to is answered by the opening of the output it names,
checked by that output's own crate: `Closed::verify_genesis` for a
closed policy, and `Recoverable::verify_genesis` again for a level
below. Nothing on chain checks it. The caller also establishes that each
funding transaction was accepted on the intended network.
