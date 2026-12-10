# The account and the address

This document describes the two scripts of the framework rule by rule, how
an account is opened, and what its address is. For what an account type
must do, see [types.md](types.md).

## Terms

| Term | Meaning |
| --- | --- |
| **Account** | One output whose covenant ID is the account ID. It holds one value: the covenant ID of its controller. |
| **Account ID** | The covenant ID of the account output. Consensus derives it from the funding transaction when the account is opened. It never changes. |
| **Address**, **coin** | The account's receive address, and an ordinary output there. A coin holds native KAS. Tokens are not coins: they are outputs of their own token's script that name the account as owner. See [tokens.md](tokens.md). |
| **Account ID** | The covenant ID of the account's lineage. The account's identity: tokens name it as their owner. |
| **Receive address** | The P2SH address of the address script for one account ID. The account ID in the form a KAS output can carry. |
| **Account type** | A script that decides who may spend an account. Not part of this framework. |
| **Controller** | The live output of an account type, with a covenant ID of its own. An account names exactly one. |

A type is a script. A controller is one output that runs it. Two
controllers of the same type are two different outputs with two different
IDs, and an account that names one does not follow the other.

## The account

Source: [`contracts/account.ag`](../contracts/account.ag), 147 bytes
compiled.

The account has one entry, `use(next_controller)`. Its rules:

| Rule | What it means | What it is for |
| --- | --- | --- |
| `id != zero` | The output belongs to a covenant. | A coin outside every covenant that happens to hold this script is not an account. Under the pinned compiler a rule the compiler writes already refuses it, so this is defence in depth. |
| `OpInputCovenantId(this.activeInputIndex + 1) == controller` | The input right after the account carries the covenant ID the account names. | This is the whole authorization: the account follows that output and nothing else. It also pairs the two: a policy reads the input right before its own as the account it serves. And the account never stands right after itself, so an account that names itself is frozen, not open. |
| `next_controller != zero` | The account does not come to name zero. | Zero is the covenant ID of every ordinary coin, and an ordinary coin can stand right after the account. An account naming zero would follow any coin at all. |
| `next.value == self.value` | The account keeps its value. | Nobody drains the account's own reserve or pads it. |
| `emits next: Account` (compiler) | Exactly one successor, holding the account script with the controller ID the witness gave. It is the one output bound to the account's input under the account's ID, at whatever index it stands. | The lineage stays one output of this script. "An input with the account's ID" keeps meaning the account. A type finds the successor by its binding, with `OpAuthOutputIdx(input, 0)`, and authenticates it as the account's next state. |

There is no rule about where the successor stands. An earlier version
required it at the output with the index of the account's input, so
that a type could authenticate "the output with the account's index".
That rule is gone. In its place a type reads the successor through its
binding: the engine gives an input only the outputs bound to it under
its own covenant ID, and the compiler's rule makes the account's
successor the only one
(`a_reader_finds_the_accounts_successor_by_its_binding_in_every_order`
in `tests/authorized.rs`). The successor passes at every output
(`the_account_comes_back_as_one_output_bound_to_it_with_its_value`).

The account does not check a signature and does not look at any other
input or output. It does not decide whether its controller ID may change:
it takes the ID its witness gives. Whether that witness is acceptable is
decided by whatever stands right after it, which must authenticate the
account's successor.

Every rule except the first has a test that removes it from a copy of the
contract and shows a transaction the weakened copy accepts and the real
contract refuses. See [security.md](security.md).

### What it costs

| | Witness bytes | Script units |
| --- | ---: | ---: |
| The account, in every transaction | 187 | 1,545 |
| Each coin | 65 | 192 |

Each further coin adds 119 bytes to the transaction. These numbers are
the same under every type and are pinned by
[`tests/costs.rs`](../tests/costs.rs). The account also holds a reserve in
sompi, which every transaction returns to it unchanged.

## The address

Source: [`contracts/address.ag`](../contracts/address.ag), 59 bytes compiled.

The address script has one rule: `account_id.co_spent()`. The transaction must
have an input that carries the account's covenant ID.

That is sufficient only because of what the account guarantees. The
account's lineage holds exactly one live output, so the input with the
account's ID is the account. And the account is spent only beside the
controller it names.

A coin is plain P2SH with no covenant binding. Paying one is an ordinary
payment: one output, no special inputs, no knowledge of covenants. The
library treats only such unbound outputs as coins
([`Kit::check_coins`](../src/framework.rs)). The script itself does not
look at its own covenant ID, so a coin somebody created with the address
script *and* a covenant binding can also be spent beside the account. That
harms nobody: it is a gift to the account in an unusual wrapping.

## The account ID and the address

The account ID is the account's identity. It is the covenant ID of the
account's lineage, fixed when the account is opened.

A KAS output has no owner field. It is locked by a script. The address
script says "the account with this ID is among the inputs" and nothing
else, and the receive address of an account is the P2SH address of that
script holding its account ID. So the address is the account ID in the
form a KAS output can carry.

- It depends on the account ID and on nothing else.
- It does not change when the account moves to another controller, another
  key or another type.
- Anybody who has the account ID and the compiled address script derives
  it: [`Kit::receive_address`](../src/framework.rs). The reverse does not
  work. The address is a hash, and the ID cannot be read back from it.

What to give out:

| Sender | Gets | Pays |
| --- | --- | --- |
| Of KAS, with any wallet | The address | An ordinary payment |
| Of KAS, with a wallet that knows this framework | The account ID | The same payment, to the address it derives |
| Of KCC-20 tokens | The account ID | A token output whose owner is the ID, under KCC-2's `covenant-id/v1` |
| Of KCC-20 tokens, who has only the address | The address | A token output whose owner is the script hash in the address, under `p2sh/v1` |

The account moves tokens of both kinds ([tokens.md](tokens.md)). The ID
and the script hash in the address are both 32 bytes, and each is right
under one scheme only. Whatever shows them to a sender has to say which
is which: tokens sent to the one under the other's scheme cannot be
moved by anybody.

## Opening an account

An account is opened by one funding transaction that creates exactly one
output: the account script naming a controller, bound to a new covenant
ID. The controller is opened first, because the account needs its ID.

Whoever relies on an account checks its opening with
[`Account::verify_genesis`](../src/framework.rs):

1. The transaction binds exactly one output.
2. That output holds the account script naming the expected controller.
3. Its covenant ID is the one consensus derives for a lineage that starts
   with this output alone.

This check is load-bearing. The script's rule against naming zero guards
every later step, not the start: an account opened naming zero follows any
ordinary coin from its first transaction. And an address script cannot tell
a genuine account ID from any other 32 bytes. An address is only as good
as the opening behind its account ID.

The caller must separately establish that the funding transaction was
accepted on the intended network, and must pin the account ID it gets
back. Anyone can open another genuine account that names the same
controller.

## One transaction

Every transaction of an account has the same frame, wherever the account
stands. With the account at input `a`:

| Place | What stands there | Enforced by |
| --- | --- | --- |
| Input `a` | The account | the account |
| Input `a + 1` | The controller the account names | the account |
| Other inputs | Coins, tokens the account holds, and whatever else the type allows | the type |
| Output `a` | The account's successor | the account |
| Other outputs | Whatever the type returns and allows | the type |

The library puts the account at input 0 unless a type needs something in
front of it. Two accounts can stand in one transaction, each right before
its own controller
(`two_accounts_with_controllers_of_their_own_pay_in_one_transaction` in
kaa-sigscheme-ots). Two accounts that name the same controller cannot:
each needs it right after itself, and it stands at one input
(`two_accounts_that_name_one_controller_never_act_in_one_transaction`).
