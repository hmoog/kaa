# kaa-core-account

The framework itself: the two scripts every account runs, written by
hand, and what a wallet derives from them. The [root
README](../../README.md#how-it-works) tells the story: an asset requires
its account, the account requires its controller, and the controller
decides. This crate holds the account and the address, fixed for the
life of every account. Sigschemes and policies are crates of their own,
and [docs/controllers.md](docs/controllers.md) says what one owes the
framework. Transactions are built with
[kaa-devkit-argent](../../devkit/argent/README.md). It runs without `std`
and allocates nothing, so a zkVM runs it too: every script it writes is
held in place, in a size fixed at compile time.

## How it works

### The account

[`src/account.rs`](src/account.rs) and
[`src/account_rule.rs`](src/account_rule.rs), 94 bytes. The account's state is one
covenant ID, that of its controller, held in the slot of its script. Its witness (the
data in the spending input's signature script, before the script itself)
gives the controller the account names next. The outputs that carry one
covenant ID, each the successor of the one before, are a **lineage**. An
input **authorizes** the outputs bound to it under its own covenant ID:
those are what `OpAuthOutputCount` counts and `OpAuthOutputIdx` indexes.
The account's rules:

| Rule | What it is for |
| --- | --- |
| An input carries the covenant ID the account names, and its signature script starts with the [reference](#the-caller-reference) to the account. | The account follows that output and nothing else, wherever the two stand, and tells it what the account does. |
| A next controller that reads as true is named. Anything else goes to the branch that closes, which takes the empty push alone, and a closed account authorizes no output. | No input counts as an input of covenant zero, so zero names no controller, and an account never comes to name it. The close takes one form, so no witness that spends an account starts with a push of two bytes: an account's witness is never a [caller reference](#the-caller-reference). |
| Otherwise, the next controller is 32 bytes. | The successor's script is that name, pushed with the opcode its length makes, followed by the account's own code. Another length names no controller, and some make an opcode that is no push: the name then runs as code, and could make the successor a script anybody spends. |
| The account comes back as exactly one output, bound to its input under the account ID. | The lineage stays one output, so "an input with the account ID" always means the account. |
| That successor holds the account script with the next controller. | The lineage stays an account. |

The account checks no signature. Of the other inputs it reads only the
start of its controller's signature script, and it reads no other
output. It does not decide whether the controller it names may change:
its controller decides, and the successor is authenticated by that
controller or, if it is a policy, by what it names. The
successor may stand at any output. A script finds it as the first output
the account's input authorizes, `OpAuthOutputIdx(input, 0)`, and
kaa-devkit-wallet with `Coin::successor`. The account checks its successor's
script by building it: the push of the next controller, whose opcode is
its size, then the rest of its own script, which it reads back from the
end of its own signature script, hashed into a P2SH script.

**Closing.** Beside its controller the account can close: its witness
pushes nothing for the next controller, and it has no successor. Zero in
any other length, 32 zero bytes included, neither names a controller nor
closes: the account refuses it. Its reserve goes wherever the
controller approves, with whatever else the transaction takes. Nothing is
released at the address afterwards: a coin paid there later, and a token
that still names the account ID, stay where they are for good. So a
wallet takes the coins and moves the tokens in the closing transaction
itself, and tells its senders. Behind a recovery policy only the recovery
path closes the account, because the spend path answers no account that
is changed.

### The caller reference

[`src/caller_ref.rs`](src/caller_ref.rs). The account does not only
require its controller among the inputs. It requires that the
controller's signature script start with a reference to the account as
its caller, three bytes:

| Bytes | What they are |
| --- | --- |
| `0x02` | `OpData2`, the opcode that pushes two bytes. |
| two bytes | The number `2 * index + spent`, little-endian. `index` is the input the account stands at. `spent` is 1 if the account is only spent: it comes back naming the same controller. It is 0 if the account is changed: it comes back naming another controller, or closes. |

An account at input 0 that makes a payment is referred to with
`02 01 00`, and one that names another controller with `02 00 00`. The
set bit says "the same" because a script tells that in one opcode, and
"another" in two.

So the first argument of every controller's entry is the reference to
its caller, and a controller reads from its own witness which input
relies on it and for what. The witness is written by whoever builds the
transaction, and the caller holds it to the truth: the account refuses
a controller whose witness starts with anything else. Three things
follow:

- **A controller answers one caller in a transaction.** Its witness
  starts with one caller reference, which names one input. Two accounts
  that name one controller are never spent in one transaction.
- **A controller decides what it answers.** A sigscheme answers every
  caller: its signature covers the account's successor, which shows
  whether the account is changed. A policy may answer only a caller
  that is only spent, as the recovery policy's spend path does.
- **A policy asks the same way.** It requires that the controller it
  names receive the reference to the policy, as changed if the policy is
  changed or its caller is. So what the account does reaches every
  controller on the path ([policies](docs/controllers.md#policies)).

No signature covers the caller reference, and none has to: one that says
anything but what its caller does is refused by that caller. An account
is no controller: its own witness starts with the controller it names
next, 33 bytes, or with the empty push that closes it, and never with
a push of two bytes. So the ID of an account in the place of a
controller's is a dead name ([names](docs/controllers.md#names)). Spent
without its caller, a controller's witness is held to nothing, and
nothing relies on what the controller answers there. The number fits two
bytes as a positive number, so a caller stands at input 16,383 or before
it (`CallerRef::LAST_INDEX`).

Each rule is tested by removing it from a copy of the script:
[docs/security.md](docs/security.md#each-rule-is-necessary).

### The address

[`src/address.rs`](src/address.rs), 34 bytes. The address script holds
the account ID in its slot and has one rule: the transaction has an input that
carries that covenant ID. The address is the ordinary P2SH
address of that script: the hash of a fixed script with the account ID
in it. A coin is an ordinary output there with no covenant binding, the
only kind kaa-devkit-wallet counts as a coin (`Framework::check_coins`). Any
wallet pays the address, and a payment touches nothing of the account.

One rule is enough. Once the opening is checked, the account's lineage
is one output, so the input with the account ID is the account, and the
account is spent only beside the controller it names. So an asset moves
only where that controller decides: the framework's guarantee.

The address depends on the account ID alone. It stays when the account
comes to name another controller. Anyone who has the account ID derives
it (`Address::new(account_id).p2sh_address(prefix)`). The reverse does not work:
the address is a hash. A sender of KAS needs the address, or the account ID if its wallet
derives the address. A sender of tokens names the account ID as the
owner, or the script hash in the address if that is all it has:
[docs/tokens.md](docs/tokens.md).

### Written by hand

The account and the address are written opcode by opcode. That is a
deliberate exception: every other script here is written in Argent, and
the pinned compiler is the source of truth for it. A payment reveals
both scripts, so every payment pays for their size. Compiled from
Argent, the address is 59 bytes with a coin's witness of 65. Written by
hand it is 34 bytes with a witness of 35, and the account is 94 bytes
with a witness of 129.

Writing by hand gives up the compiler's checks, among them its rule
that an entry which emits a successor authorizes exactly one output.
What stands in for them:

- each rule is one block of the script, with a comment that says what
  it checks, and a test takes exactly that block out and shows what then
  gets through
  ([docs/security.md](docs/security.md#each-rule-is-necessary));
- [`tests/scripts.rs`](tests/scripts.rs) lists both scripts opcode by
  opcode, so a change to either shows up as a change to the listing;
- every test of every crate runs the two scripts in Rusty Kaspa's
  script engine.

No independent review of the listings has been done.

### Opening an account

A wallet opens an account from funds it already holds. The controller
is opened first, because the account needs its covenant ID. Then one
funding transaction (`Kit::launch_account` of
[kaa-devkit-argent](../../devkit/argent/README.md)) spends any output the
wallet can unlock and creates the account, and change if any. The account is
one output holding the account script with that ID, bound to a new
covenant ID that consensus derives from the funding outpoint and the
output. That covenant ID is the account ID. The wallet then moves its
funds in by paying the address.

The account's value is its **reserve**. No rule of the account fixes it:
like the coins at the address, it goes where the controller lets it. A
small reserve raises the fee of every payment through storage mass
([the one-time-signature sigscheme's costs](../../examples/sigscheme/ots/README.md)).

The owner's wallet checks the opening with `AccountExt::verify_genesis`
of kaa-devkit-wallet before it hands out the address, and so does anyone who takes an account
ID from somebody else:

1. The transaction binds exactly one output.
2. That output holds the account script naming the expected controller,
   and the controller is not zero.
3. Its covenant ID is the one consensus derives for a lineage that starts
   with this output alone.

No script of the account can make this check: a script runs when its
output is spent, not when it is created, and the funding transaction may
spend any output. A bad opening is not caught later:

- An account opened naming zero is frozen from the start: no input counts
  as an input of covenant zero. The rule that keeps an account from
  naming zero guards only what a spend installs.
- The address script cannot tell a genuine account ID from any other 32
  bytes. Under a lineage that started with two outputs, or with another
  script, the coins at its address leave beside any output of that
  lineage, whatever that output checks.

An address is only as good as the opening behind its account ID.

The check does not show that the funding transaction was accepted on the
intended network: the caller establishes that. The caller also verifies
the controller's opening first, with its crate's
`Controller::verify_genesis`, because the account cannot see what an ID
leads to, and for a policy the opening of every controller it names,
down to the last ([policies](docs/controllers.md#policies)). And the caller pins the account ID it gets back: anyone can
open another genuine account that names the same controller.

### Where things stand in a transaction

The [root README](../../README.md#the-controller-decides) draws a
payment. In general:

| Place | What stands there | Required by |
| --- | --- | --- |
| Any input | The account | no rule |
| Any other input | The controller it names, whose witness starts with the reference to the account | the account |
| Any other input | The account's coins and tokens, and whatever else the controller allows | the controller |
| Any output | The account's successor, bound to the account's input, or none when it closes | the account |
| Any other output | Whatever the controller allows | the controller |

- **Several accounts** act in one transaction, each beside a controller
  of its own.
- **Coins** stand at any other input. One account input releases any
  number of them.

kaa-devkit-argent lays a spend out in one order: the account, each policy
on its path right after the input that asks it, the sigscheme, then the
coins and tokens.

## Using it

The crate is `Account` and `Address`, each a covenant ID and its code, and what a spend does to an account, `AccountOperation`.

| Item | What it is |
| --- | --- |
| `Account` | The account: its script, 94 bytes, and nothing else, field by field. `push` is `OpData32`, `controller` the covenant ID it names, and `code` the code of its rules. It is plain bytes with no padding and an alignment of one, with zerocopy's traits: bytes are read as an account in place, so `size_of::<Account>()` is the script's length. `Account::new(controller)` gives the standard one, with `CODE` as its code. `CODE` is the code of every standard account, 68 bytes (`CODE_LEN`, which the assembler counts), assembled at compile time by [kaa-core-txscript](../txscript/README.md): its `bytes`, and where each rule stands. It holds no account ID: consensus derives the ID from the opening, which commits to its script, so the script comes first. Three methods take what a spend does to the account, an `AccountOperation`. `signature_script(operation)` is the signature script that spends the account, held in place as a `SignatureScript` of [kaa-core-txscript](../txscript/README.md): 136 bytes (`SIGNATURE_SCRIPT_LEN`) when the account comes back, pushing the controller it names afterwards, and 104 bytes (`CLOSING_SIGNATURE_SCRIPT_LEN`) when it closes. `next_account(operation)` is what the account holds afterwards, the account with that controller as its `controller`, or nothing when it closes. `caller_ref(index, operation)` is the reference to the account as the caller spent at input `index`: what its controller's signature script starts with. Each takes any covenant ID. The script refuses to name zero, and kaa-devkit-wallet refuses it before that. `Account::default()` names zero, which no account comes to hold. |
| `AccountOperation` | What a spend does to the account it spends: `Keep` leaves it as it is, as a payment does, `ChangeController(next)` makes it come back naming `next`, and `Close` spends it for the last time, so that it does not come back. |
| `CallerRef` | A reference to the caller of a controller, three bytes: `push` is `OpData2` and `number` the two bytes of `2 * index + spent`, where `index` is the input the caller stands at and `spent` is 1 for a caller that is not changed. `CallerRef::new(index, changed)` gives it, or `None` for a caller behind input 16,383 (`LAST_INDEX`), and `script()` is its bytes: what the signature script of the controller asked starts with. A controller written in Argent takes it as the first argument of every entry, a `byte[2]`. |
| `Address` | The address: its script, 34 bytes, field by field as an account is: `push`, `account_id` and `code`, and `CODE` the code of every standard address. `Address::new(account_id)` gives the standard one, and `Address::default()` is the address of no account, which kaa-devkit-wallet refuses. `signature_script()` is what spends a coin there, 35 bytes (`SIGNATURE_SCRIPT_LEN`). |
| `RedeemScript` | What both are, a script that outputs pay to by its hash, from [kaa-core-txscript](../txscript/README.md): `redeem_script()` is the script's own bytes, `script_hash()` its hash, 32 bytes, and `pay_to_script_hash_script()` the script public key of version 0 that pays to that hash, 35 bytes. For an account that is what its output holds, and for an address what coins are paid to. |
| `P2sh` of [kaa-devkit-wallet](../../devkit/wallet/README.md) | The same scripts in Kaspa's own types, which need `std`: `script_public_key()` and `p2sh_address(prefix)`, which for an `Address` is the address a wallet hands out. |
| `AccountRule`, `AddressRule` | The rules, each with what it checks and where its code stands in the code (`block`). |

```rust
let account = Account::new(controller_id);  // the script of the opening output
// Consensus derives account_id from the opening.
let address = Address::new(account_id).p2sh_address(Prefix::Mainnet);  // kaa_devkit_wallet::P2sh
let signature_script = account.signature_script(AccountOperation::Keep);  // a payment: the account comes back as it is
let operation = AccountOperation::ChangeController(next_controller);
let signature_script = account.signature_script(operation);  // it comes back naming that controller
let successor = account.next_account(operation);  // the account with that controller, or None for a close
```

[kaa-devkit-argent](../../devkit/argent/README.md) builds the transactions:
the opening of an account and of its controllers, payments, a change of
controller and the close, and token transfers. `Live<Account>` of
[kaa-devkit-wallet](../../devkit/wallet/README.md) is an account's live
output, and `AccountExt::verify_genesis` there checks its opening.

**The bytes are open.** A test that shows what a rule stops puts other
code in its place, and a test of zero names zero: `without_rule` of
[kaa-testing](../../testing/README.md) pads the code with `OpNop`
to the rule's block in `code`, so the script keeps its length and the
account's successors carry the same code. Such a script is another script: opened,
it is another account ID. So nothing in `Account` holds an account to
the standard script or to a nonzero controller, and the crate refuses
nothing. Every account the crate makes is standard. A wallet holds it
there: kaa-devkit-argent refuses zero as a controller and as an account
ID, refuses an account that names itself, and stores only standard
accounts. `IsStandard` of kaa-testing tells an edited copy apart.

## What it costs

| | Witness bytes | Script units |
| --- | ---: | ---: |
| The account, only spent, at input 0 | 129 | 856 |
| Each coin | 35 | 102 |

Script units are what Rusty Kaspa's script engine meters when it runs an
input, and each input commits a budget of them. Each further coin adds
89 bytes to the transaction. These numbers are the same under every
controller, and `tests/costs.rs` pins them. What the controller adds
depends on it, and its witness starts with the three bytes of the
caller reference. A token transfer costs what the token's program costs:
[docs/tokens.md](docs/tokens.md#what-it-costs).

## Limits

- **No way out past the controller.** If a controller's keys or state are
  lost and no policy above it can replace it, the account is frozen. The
  framework has no rule of its own for that
  ([such a rule would be a second controller](docs/open-questions.md#1-no-way-out-past-the-controller)).
- **Two accounts that name one controller never act in one
  transaction**, because its witness starts with the reference to one
  of them. The same holds behind policies: a sigscheme that two policies
  name answers one of them.
- **The opening is checked off chain.** Nothing on chain ties an account
  ID to a genuine account.
- **The account's value is its controller's.** No rule of the account
  keeps it. A controller authenticates the value of the account's
  successor like every other amount.
- **Closing is for good.** Coins paid to the address afterwards, and
  tokens that still name the account ID, are released by nothing.

[docs/security.md](docs/security.md) says what is established, what is
assumed and what is not verified.

## Layout

| Path | What it holds |
| --- | --- |
| [`src/account.rs`](src/account.rs) | `Account`: its script field by field, the push of the controller, the controller and the code, the layout of the rules, an `if` on the next controller with the rules of each branch, assembled at compile time by [kaa-core-txscript](../txscript/README.md), and the signature script that spends the account for each `AccountOperation`. |
| [`src/account_operation.rs`](src/account_operation.rs) | `AccountOperation`: what a spend does to the account it spends. |
| [`src/account_rule.rs`](src/account_rule.rs) | `AccountRule`: each rule of the account, what it checks, and its code, written inline in kaa-core-txscript's `Asm`: opcodes, pushes and numbers. Each rule is a block labeled with its place among the rules. |
| [`src/address.rs`](src/address.rs), [`src/address_rule.rs`](src/address_rule.rs) | `Address` and `AddressRule`: the same for the address. |
| [`src/caller_ref.rs`](src/caller_ref.rs) | `CallerRef`: how a controller's signature script names its caller. |
| [`tests/account.rs`](tests/account.rs) | The account: its opening, its controller and the caller reference it receives, its successor, the controller it names. |
| [`tests/address.rs`](tests/address.rs) | The address: what it depends on, deposits, coins that leave only beside their account, and what an open controller lets anybody do. |
| [`tests/authorized.rs`](tests/authorized.rs) | What the script engine and the compiler guarantee about the outputs an input authorizes. |
| [`tests/checks.rs`](tests/checks.rs) | What the library refuses before anything is signed: the account's checks and the devkit's. |
| [`tests/necessity.rs`](tests/necessity.rs) | Each rule removed from a copy of the scripts, and what then gets through. Closing, and a copy of the account outside every covenant. |
| [`tests/policy.rs`](tests/policy.rs) | A policy with two paths, [`tests/contracts/policy.ag`](tests/contracts/policy.ag), one level below the account. |
| [`tests/kcc20.rs`](tests/kcc20.rs) | KCC-20 tokens held and moved by an account. Needs the submodule `upstream/kcc20-reference`. |
| [`tests/costs.rs`](tests/costs.rs) | The costs above, and those of a token transfer. |
| [`tests/scripts.rs`](tests/scripts.rs) | Both scripts listed opcode by opcode, their sizes, 94 and 34 bytes, the address as the hash of the address script with the account ID in it, and code put in place of a rule. |
| [`tests/common/`](tests/common/mod.rs), [`tests/contracts/open.ag`](tests/contracts/open.ag) | The fixtures, beside those every crate shares in [kaa-testing](../../testing/README.md). Every controller in these tests is an open controller, which checks nothing, so whatever still holds is the framework's. Never name one in a real account. |
| [`docs/controllers.md`](docs/controllers.md) | What a controller may rely on, what it owes, and how to build and test one. |
| [`docs/tokens.md`](docs/tokens.md) | How an account holds and moves KCC-20 tokens. |
| [`docs/security.md`](docs/security.md) | What the framework guarantees, the evidence, the assumptions, and what is not verified. |
| [`docs/open-questions.md`](docs/open-questions.md) | What is undecided. |
