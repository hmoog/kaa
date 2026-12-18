# The recovery policy, rule by rule

The script is
[`contract/contracts/policy.ag`](../contract/contracts/policy.ag), 274
bytes compiled. The Silverscript the pinned Argent compiler writes for
it is checked in under
[`contract/contracts/generated/`](../contract/contracts/generated/Policy.sil),
beside the compiled artifact the crate ships.
This document goes through its rules, where it stands in a transaction
and how it is opened. What the rules add up to, and the test behind
each claim, is in [security.md](security.md).

## State and entries

The state is two names, `spend` and `recovery`: the covenant IDs of the
spend controller and of the recovery controller. `spend(caller_ref)` is
the spend path. `recover(caller_ref, next_spend, next_recovery)` is the
recovery path and takes the two names the policy holds afterwards.

`caller_ref` is the
[reference](../../../../core/account/README.md#the-caller-reference) to
the policy's caller, which every controller's entry takes first: two
bytes that hold the number `2 * index + spent`, where `index` is the
input the caller stands at and `spent` is 1 for a caller that is only
spent and 0 for one that is changed. The caller is the account that
names the policy, or a recovery policy that names it in a slot. Its
script requires that the policy's signature script start with the push
of exactly that reference, so beside its caller the policy reads what
that caller does.

No entry takes a signature. The app holds one actor, so no other script
can enter the lineage of a recovery policy.

## Asking a controller

Both paths ask a controller with the same rule:

```
require(OpTxInputScriptSigSubstr(OpCovInputIdx(spend, 0), 0, 3) == byte[](byte[1](0x02) + OpNum2Bin(2 * this.activeInputIndex + spent, 2)));
```

`OpCovInputIdx(spend, 0)` is the index of the first input that carries
the covenant ID held as `spend`. Without such an input the script fails,
so the controller is among the inputs, at any index. The first three
bytes of that input's signature script are compared with the reference
to the policy: `0x02`, the opcode that pushes two bytes, then the number
`2 * index + spent` in two bytes, where `index` is the input the policy
stands at.

So the controller that is asked receives the reference to this policy
and to no other input, and reads in its last bit whether the policy asks
about a spend, 1, or about a change, 0. Its own script decides whether
it answers.

## The spend path

```
entry spend(byte[2] caller_ref) emits next: Policy {
    require(int(caller_ref) % 2 == 1);
    require(OpTxInputScriptSigSubstr(OpCovInputIdx(spend, 0), 0, 3) == byte[](byte[1](0x02) + OpNum2Bin(2 * this.activeInputIndex + 1, 2)));
    unrestricted(next.value);
    become next <- self;
}
```

1. **The caller is only spent.** The last bit of the caller reference
   is 1. An account that names the policy comes back naming it and does
   not close. A recovery policy that names it in its recovery slot comes
   back with both names, and its own caller is only spent.
2. **The spend controller is asked about a spend.** It is among the
   inputs and receives the reference to this policy with the last bit 1.
3. **The value is free.** `unrestricted(next.value)` writes no rule into
   the script: what the policy holds afterwards is the spend
   controller's to decide.
4. **The policy comes back as it was.** `become next <- self`: its
   successor holds its script, and so both names.

Rule 1 is what holds the account. Beside the account that names the
policy, the reference is the one to the account, and the account's
script refuses any other. Without the rule, whoever holds the spend
controller moves the account away from its recovery controller.

Spent without its caller, the policy reads whatever its witness says,
and nothing holds its witness to the truth. The spend path then changes
nothing but what the spend controller lets through, and the policy
itself comes back as it was.

## The recovery path

```
entry recover(byte[2] caller_ref, byte[32] next_spend, byte[32] next_recovery) emits next: Policy {
    int spent = int(caller_ref) % 2;
    if (tx.outputs[OpAuthOutputIdx(this.activeInputIndex, 0)].scriptPubKey != tx.inputs[this.activeInputIndex].scriptPubKey) {
        spent = 0;
    }
    require(OpTxInputScriptSigSubstr(OpCovInputIdx(recovery, 0), 0, 3) == byte[](byte[1](0x02) + OpNum2Bin(2 * this.activeInputIndex + spent, 2)));
    unrestricted(next.value);
    PolicyState updated = { spend: next_spend, recovery: next_recovery };
    become next <- Policy(updated);
}
```

1. **It asks about a change if its caller is changed, or it is.** The
   policy is changed when its successor holds another script than its
   input, that is, other names. Otherwise it asks about a spend.
2. **The recovery controller is asked.** It is among the inputs and
   receives the reference to this policy, with what rule 1 found in the
   last bit.
3. **The value is free.** What the policy holds afterwards is the
   recovery controller's to decide.
4. **The policy comes back holding the witness's names.**
   `become next <- Policy(updated)`: the successor holds the script with
   exactly the two names of the witness. A successor with other names
   is refused.

The path answers every caller and looks at nothing else: not the
account, which may be absent, come back naming another controller or
close, not the rest of the transaction, and not what the names are.
[security.md](security.md#names-the-script-does-not-judge) lists what
each kind of name does.

Rule 1 is what makes a chain sound. A sigscheme in the recovery slot
answers every caller, so the rule changes nothing for it. A recovery
policy in the recovery slot answers a spend through its spend path and a
change only through its recovery path:

| The policy comes back | Its caller is | It asks about | A recovery policy in the recovery slot answers through |
| --- | --- | --- | --- |
| with both names | only spent | a spend | its spend path or its recovery path |
| with both names | changed | a change | its recovery path |
| holding other names | only spent or changed | a change | its recovery path |

Without the caller's change in the reference, the spend controller of
the level below would move the account. Without the policy's own change,
that controller would replace the policy's names.

### No recovery controller

The recovery slot may name no recovery controller, and the script needs
no rule for it. The library writes two IDs there for it (`Recovery`):

- **Not yet**: the spend controller's own ID. The recovery path then
  asks the spend controller, which names a recovery controller through
  it when it has one. Until then the spend controller holds the account
  as fully as a recovery controller would, and only it can close the
  account.
- **Never**: zero. No input carries covenant ID zero, not even an
  ordinary coin, so the recovery path never opens, and the two names
  never change. A chain whose last level names it is never changed.

A rule in the script that tested the slot for zero would cost bytes in
every payment, because a payment reveals the whole script.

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
this script for as long as the lineage lives. `unrestricted(next.value)`
stands in the source because the compiler insists that every entry says
something about the value of what it emits, and writes nothing into the
script.

## Where the policy stands

No script fixes the policy's input index or the index of its successor.
The policy finds the controller it asks by covenant ID, and its caller
finds the policy the same way. Each successor is the one output bound to
its input, and outputs stand in any order the caller gives.

**In a payment**, as `Spend` of kaa-devkit-argent lays it into an empty
transaction:

| Input | What stands there | Its witness starts with | Comes back |
| ---: | --- | --- | --- |
| 0 | the account | | as it was |
| 1 | the recovery policy, on its spend path | the reference to the account: input 0, only spent | as it was |
| 2 | the spend controller, a sigscheme | the reference to the policy: input 1, only spent | as its own script says |
| 3 and on | coins at the account's address | | as payments and change |

**Through a chain**, the spend lays in the account, then each level of
the path from the top down, then the sigscheme that signs and the coins.
Each controller receives the reference to the input before it. In a
payment by the spend controller of a lower level, every level above
takes its recovery path with the names it holds, and that level its
spend path. In a repair every level takes its recovery path, and the
reference says changed from the first level that is changed on. The
[README](../README.md#chains-of-recovery) shows both for a chain of two
levels.

**In a repair without the account**, a coin pays the fee, and the policy
on its recovery path stands anywhere beside its recovery controller.
Nothing holds the policy's witness to the truth there. A spend is of an
account, so such a repair is built by hand.

## How it is opened

A recovery policy is opened by one funding transaction that creates
exactly one output: its script holding its two names, bound to a new
covenant ID that is derived from the funding outpoint and that output.
`Recoverable::genesis` builds it.

A recovery policy holds the IDs of the outputs it names, so it is opened
after them, and the account that names it after it. A chain of three
levels is opened in this order:

1. the spend controller and the recovery controller of level 3, then
   level 3;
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
   and neither is the policy's own ID (`Recoverable::check`).

An opening says what a lineage started as. Every later output of the
lineage holds the same script, and the names move on with every repair.
What a name leads to is answered by the opening of the output it names,
checked by that output's own crate: a sigscheme's `verify_genesis`, and
`Recoverable::verify_genesis` again for a level below. Nothing on chain checks it. The caller also establishes that each
funding transaction was accepted on the intended network.
