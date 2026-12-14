# The recovery policy, rule by rule

The script is [`contracts/policy.ag`](../contracts/policy.ag), 237 bytes
compiled. The Silverscript the pinned Argent compiler writes for it is
checked in under [`contracts/generated/`](../contracts/generated/Policy.sil).
This document goes through its rules, where it stands in a transaction
and how it is opened. What the rules add up to, and the test behind
each claim, is in [security.md](security.md).

## State and entries

The state is two names, `spend` and `recovery`: the covenant IDs of the
spend controller and of the recovery controller. `spend()` is the spend
path and takes no argument. `recover(next_spend, next_recovery)` is the
recovery path and takes the two names the policy holds afterwards.

No entry takes a signature, and the witness of the spend path is empty.
The app holds one actor, so no other script can enter the lineage of a
recovery policy.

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

The pin compares the script of the input right before the policy with
the script of the first output that input authorizes. For an account
that output is its successor, the one output bound to it under the
account ID, wherever it stands. [The README](../README.md#two-paths)
says why that holds the account.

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
  | An ordinary coin, even with its change paid to the script it had | refused: the engine counts no output for it |
  | Nothing: the policy stands at input 0 | passes |

At input 0 nothing stands before the policy, and no account that names
it can be in the transaction. So the pin asks for nothing there. That is
where a lower level stands in a repair.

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

The path looks at nothing else: not the account, which may be absent or
come back naming another controller, not the rest of the transaction,
and not what the names are.
[security.md](security.md#names-the-script-does-not-judge) lists what
each kind of name does.

### No recovery controller

The recovery slot may name no recovery controller, and the script needs
no rule for it. The library writes two IDs there for it (`Recovery`):

- **Not yet**: the spend controller's own ID. The first rule then opens
  the recovery path beside the spend controller, which names a recovery
  controller through it when it has one. Until then the spend controller
  holds the account as fully as a recovery controller would, and only it
  can close the account.
- **Never**: zero. No input carries covenant ID zero, not even an
  ordinary coin, so the recovery path never opens, and the two names
  never change. This ends a chain of recovery.

A rule in the script that tested the slot for zero would cost 20 bytes
in every payment, because a payment reveals the whole script.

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

**In a payment**, as the spend builder of kaa-devkit-argent lays it out:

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

1. the spend controller of level 3, then level 3, which names no
   recovery controller, ever;
2. the spend controller of level 2, then level 2;
3. the spend controller of level 1, then level 1;
4. the account, or an account that exists moves behind level 1.

`Recoverable::verify_genesis` accepts an opening only if:

1. the funding transaction binds exactly one output;
2. that output holds the policy's script with the two names stated;
3. its covenant ID is the one derived for a lineage that starts with
   this output alone;
4. the names can be the two controllers of the policy: the spend
   controller is not zero, a recovery controller is neither zero nor the
   spend controller, since no recovery controller has names of its own,
   and neither is the policy's own ID (`RecoverableState::check`).

An opening says what a lineage started as. Every later output of the
lineage holds the same script, and the names move on with every repair.
What a name leads to is answered by the opening of the output it names,
checked by that output's own crate: a sigscheme's `verify_genesis`, and
`Recoverable::verify_genesis` again for a level below. Nothing on chain checks it. The caller also establishes that each
funding transaction was accepted on the intended network.
