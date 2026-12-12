# kaa-account

The framework itself: the two scripts every account runs, written by
hand, and what a wallet derives from them. The [root
README](../../README.md#how-it-works) tells the story: an asset requires
its account, the account requires its controller, and the controller
decides. This crate holds the account and the address, fixed for the
life of every account, and nothing else: no controller, and no
transaction builder. Sigschemes and policies are crates of their own,
and [docs/controllers.md](docs/controllers.md) says what one owes the
framework. Transactions are built with
[kaa-devkit-argent](../devkit-argent/README.md). It runs without `std`
and allocates nothing, so a zkVM runs it too: every script it writes has
a fixed size.

## How it works

### The account

[`src/account.rs`](src/account.rs) and
[`src/account_rule.rs`](src/account_rule.rs), 88 bytes. The account's state is one
covenant ID, that of its controller, held in the slot of its script. Its witness (the
data in the spending input's signature script, before the script itself)
gives the controller the account names next. The outputs that carry one
covenant ID, each the successor of the one before, are a **lineage**. An
input **authorizes** the outputs bound to it under its own covenant ID:
those are what `OpAuthOutputCount` counts and `OpAuthOutputIdx` indexes.
The account's rules:

| Rule | What it is for |
| --- | --- |
| The input right after the account carries the covenant ID it names. | The account follows that output and nothing else. It also pairs the two, so a policy finds the account it serves at the input right before its own. |
| A next controller of zero closes the account, and a closed account authorizes no output. | Zero is the covenant ID every ordinary coin reads as, and an ordinary coin can stand right after the account: an account naming zero would follow any coin. So zero closes it, and it never comes to name zero. |
| Otherwise, the next controller is 32 bytes. | The successor's script is that name, pushed with the opcode its length makes, followed by the account's own code. Another length names no controller, and some make an opcode that is no push: the name then runs as code, and could make the successor a script anybody spends. |
| The account comes back as exactly one output, bound to its input under the account ID. | The lineage stays one output, so "an input with the account ID" always means the account. |
| That successor keeps the account's value. | Nobody drains the account's reserve or pads it. |
| That successor holds the account script with the next controller. | The lineage stays an account. |

The account checks no signature and reads no other input or output. It
does not decide whether the controller it names may change: the
controller right after it decides, and the successor is authenticated
by that controller or, if it is a policy, by what it names. The
successor may stand at any output. A script finds it as the first output
the account's input authorizes, `OpAuthOutputIdx(input, 0)`, and
kaa-devkit-wallet with `Coin::continued`. The account checks its successor's
script by building it: the push of the next controller, whose opcode is
its size, then the rest of its own script, which it reads back from the
end of its own signature script, hashed into a P2SH script.

**Closing.** Beside its controller the account can close: its witness
names zero, and it has no successor. Its reserve goes wherever the
controller approves, with whatever else the transaction takes. Nothing is
released at the address afterwards: a coin paid there later, and a token
that still names the account ID, stay where they are for good. So a
wallet takes the coins and moves the tokens in the closing transaction
itself, and tells its senders. Behind a recovery policy only the recovery
path closes the account, because the spend path keeps it as it was.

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
account is spent only with the controller it names right after it. So
an asset moves only where that controller decides: the framework's
guarantee.

The address depends on the account ID alone. It stays when the account
comes to name another controller. Anyone who has the account ID derives
it (`Address::new(account_id).p2sh(prefix)`). The reverse does not work:
the address is a hash. A sender of KAS needs the address, or the account ID if its wallet
derives the address. A sender of tokens names the account ID as the
owner, or the script hash in the address if that is all it has:
[docs/tokens.md](docs/tokens.md).

### Written by hand

The account and the address are written opcode by opcode. That is a
deliberate exception: every other script here is written in Argent, and
the pinned compiler is the source of truth for it. A payment reveals
both scripts, so every payment pays for their size. Compiled from
Argent, the account was 147 bytes with a witness of 187, and the address
59 bytes with a coin's witness of 65. Written by hand, they are 88 and
34 bytes, with witnesses of 123 and 35: a payment of one coin is 94
bytes smaller.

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
funding transaction (`AccountCoin::genesis` of
[kaa-devkit-argent](../devkit-argent/README.md)) spends any output the
wallet can unlock and creates the account, and change if any. The account is
one output holding the account script with that ID, bound to a new
covenant ID that consensus derives from the funding outpoint and the
output. That covenant ID is the account ID. The wallet then moves its
funds in by paying the address.

The account's value is its **reserve**. Every spend returns it
unchanged, and a small reserve raises the fee of every payment through
storage mass ([the one-time-signature sigscheme's
costs](../sigscheme-ots/README.md)).

The owner's wallet checks the opening with `AccountCoin::verify_genesis`
of kaa-devkit-argent before it hands out the address, and so does anyone who takes an account
ID from somebody else:

1. The transaction binds exactly one output.
2. That output holds the account script naming the expected controller,
   and the controller is not zero.
3. Its covenant ID is the one consensus derives for a lineage that starts
   with this output alone.

No script of the account can make this check: a script runs when its
output is spent, not when it is created, and the funding transaction may
spend any output. A bad opening is not caught later:

- An account opened naming zero follows any ordinary coin from its first
  spend on. The rule that zero closes guards only what a spend installs.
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
| The input right after the account | The controller it names | the account |
| Any other input | The account's coins and tokens, and whatever else the controller allows | the controller |
| Any output | The account's successor, bound to the account's input, or none when it closes | the account |
| Any other output | Whatever the controller allows | the controller |

- **Several accounts** act in one transaction, each right before its own
  controller.
- **Coins** stand at any other input, in front of the account or behind
  its controller. One account input releases any number of them.

## Using it

The crate is `Account` and `Address`, each a covenant ID and its code.
It knows no controller, builds and checks no transaction, and does not
talk to a node.

| Item | What it is |
| --- | --- |
| `Account` | The account: its script, 88 bytes, and nothing else, field by field. `push` is `OpData32`, `controller` the covenant ID it names, and `code` the code of its rules. It is plain bytes with no padding and an alignment of one, with zerocopy's traits: bytes are read as an account in place, and `redeem_script()` is its own bytes, so `size_of::<Account>()` is the script's length. `Account::new(controller)` gives the standard one, with `CODE` as its code. `CODE` is the code of every standard account, assembled at compile time by [kaa-asm](../asm/README.md): its `bytes`, and where each rule stands. It holds no account ID: consensus derives the ID from the opening, which commits to its script, so the script comes first. `pay_to_script_hash` is the script public key its output holds, of version 0: the P2SH of the script, 35 bytes (`PAY_TO_SCRIPT_HASH_LEN`). Each of three methods gives the signature script that spends the account, an array of fixed size: 123 bytes when it names a controller next (`NAMING_SIGNATURE_SCRIPT_LEN`), 91 when it closes (`CLOSING_SIGNATURE_SCRIPT_LEN`). `recreate` recreates it as it is, naming the same controller, as a payment does. `update_controller(controller)` makes it name that controller, its code unchanged, and recreates it as it is now: its successor. `close` spends it for the last time: it does not come back. `update_controller` takes any covenant ID, as the script does: naming zero closes the account, and kaa-devkit-wallet refuses it. A wallet updates a copy (`Account` is `Copy`) and keeps the account it holds until the transaction confirms. `Account::default()` names zero, which no account comes to hold. |
| `Address` | The address: its script, 34 bytes, field by field as an account is: `push`, `account_id` and `code`, and `CODE` the code of every standard address. `Address::new(account_id)` gives the standard one, and `Address::default()` is the address of no account, which kaa-devkit-wallet refuses. `pay_to_script_hash` is what coins are paid to, 35 bytes (`PAY_TO_SCRIPT_HASH_LEN`), and `signature_script` what spends a coin there, 35 bytes too (`SIGNATURE_SCRIPT_LEN`). |
| `P2sh` of [kaa-devkit-wallet](../devkit-wallet/README.md) | The same scripts in Kaspa's own types, which need `std`: `script_public_key()` and `p2sh(prefix)`, the address a wallet hands out. |
| `AccountRule`, `AddressRule` | The rules, each with what it checks, its code (`code`), and where that stands in the code (`block`). |

```rust
let account = Account::new(controller_id);  // the script of the opening output
// Consensus derives account_id from the opening.
let address = Address::new(account_id).p2sh(Prefix::Mainnet);  // kaa_devkit_wallet::P2sh
let signature_script = account.recreate();  // a payment: the account comes back as it is
let mut successor = account;
let signature_script = successor.update_controller(next_controller);  // it comes back naming that controller
```

[kaa-devkit-argent](../devkit-argent/README.md) builds the transactions:
the opening of an account and of its controllers, payments, a change of
controller and the close, and token transfers. `AccountCoin` there is an
account's live output, and checks its opening.

**The bytes are open.** A test that shows what a rule stops puts other
code in its place, and a test of zero names zero: `without_rule` of
[kaa-devkit-tests](../devkit-tests/README.md) pads the code with `OpNop`
to the rule's block in `code`, so the script keeps its length and the
account's successors carry the same code. Such a script is another script: opened,
it is another account ID. So nothing in `Account` holds an account to
the standard script or to a nonzero controller, and the crate refuses
nothing. Every account the crate makes is standard. A wallet holds it
there: kaa-devkit-argent refuses zero as a controller and as an account
ID, refuses an account that names itself, and stores only standard
accounts. `IsStandard` of kaa-devkit-tests tells an edited copy apart.

## What it costs

| | Witness bytes | Script units |
| --- | ---: | ---: |
| The account, at input 0 | 123 | 783 |
| Each coin | 35 | 102 |

Script units are what Rusty Kaspa's script engine meters when it runs an
input, and each input commits a budget of them. Each further coin adds
89 bytes to the transaction. These numbers are the same under every
controller, and `tests/costs.rs` pins them. At input 1, where a repair
puts it, the account runs 791 units. What the controller adds depends
on it. A token transfer costs what the token's program costs:
[docs/tokens.md](docs/tokens.md#what-it-costs).

## Limits

- **No way out past the controller.** If a controller's keys or state are
  lost and no policy above it can replace it, the account is frozen. The
  framework has no rule of its own for that
  ([such a rule would be a second controller](docs/open-questions.md#1-no-way-out-past-the-controller)).
- **Two accounts that name one controller never act in one
  transaction**, because each needs it at the input right after itself.
  Behind policies, one sigscheme can sign for several accounts in one
  spend.
- **The opening is checked off chain.** Nothing on chain ties an account
  ID to a genuine account.
- **A fixed reserve.** The account keeps the value it was opened with
  until it closes.
- **Closing is for good.** Coins paid to the address afterwards, and
  tokens that still name the account ID, are released by nothing.

[docs/security.md](docs/security.md) says what is established, what is
assumed and what is not verified.

## Layout

| Path | What it holds |
| --- | --- |
| [`src/account.rs`](src/account.rs) | `Account`: its script field by field, the push of the controller, the controller and the code, the layout of the rules, an `if` on the next controller with the rules of each branch, assembled at compile time by [kaa-asm](../asm/README.md), and the signature scripts that recreate the account, change its controller and close it. |
| [`src/account_rule.rs`](src/account_rule.rs) | `AccountRule`: each rule of the account, what it checks, and its code, written inline in kaa-asm's `Asm`: opcodes, pushes and numbers. Each rule is a block labeled with its place among the rules. |
| [`src/address.rs`](src/address.rs), [`src/address_rule.rs`](src/address_rule.rs) | `Address` and `AddressRule`: the same for the address. |
| [`src/p2sh.rs`](src/p2sh.rs) | The P2SH script public key and signature script, as Kaspa writes them. |
| [`tests/account.rs`](tests/account.rs) | The account: its opening, its controller right after it, its successor, the controller it names. |
| [`tests/address.rs`](tests/address.rs) | The address: what it depends on, deposits, coins that leave only beside their account, and what an open controller lets anybody do. |
| [`tests/authorized.rs`](tests/authorized.rs) | What the script engine and the compiler guarantee about the outputs an input authorizes. |
| [`tests/checks.rs`](tests/checks.rs) | What the library refuses before anything is signed: the account's checks and the devkit's. |
| [`tests/necessity.rs`](tests/necessity.rs) | Each rule removed from a copy of the scripts, and what then gets through. Closing, and a copy of the account outside every covenant. |
| [`tests/policy.rs`](tests/policy.rs) | A policy with two paths, [`tests/contracts/policy.ag`](tests/contracts/policy.ag), one level below the account. |
| [`tests/kcc20.rs`](tests/kcc20.rs) | KCC-20 tokens held and moved by an account. Needs the submodule `upstream/kcc20-reference`. |
| [`tests/costs.rs`](tests/costs.rs) | The costs above, and those of a token transfer. |
| [`tests/scripts.rs`](tests/scripts.rs) | Both scripts listed opcode by opcode, their sizes, 88 and 34 bytes, the address as the hash of the address script with the account ID in it, and code put in place of a rule. |
| [`tests/common/`](tests/common/mod.rs), [`tests/contracts/open.ag`](tests/contracts/open.ag) | The fixtures, beside those every crate shares in [kaa-devkit-tests](../devkit-tests/README.md). Every controller in these tests is an open controller, which checks nothing, so whatever still holds is the framework's. Never name one in a real account. |
| [`docs/controllers.md`](docs/controllers.md) | What a controller may rely on, what it owes, and how to build and test one. |
| [`docs/tokens.md`](docs/tokens.md) | How an account holds and moves KCC-20 tokens. |
| [`docs/security.md`](docs/security.md) | What the framework guarantees, the evidence, the assumptions, and what is not verified. |
| [`docs/open-questions.md`](docs/open-questions.md) | What is undecided. |
