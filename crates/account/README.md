# kaa-account

The framework itself: the two scripts every account runs, written by
hand, and the Rust library a wallet builds transactions with. The [root
README](../../README.md#how-it-works) tells the story: an asset requires
its account, the account requires its controller, and the controller
decides. This crate holds the account and the address, fixed for the
life of every account, and no controller. Sigschemes and policies are
crates of their own, and [docs/controllers.md](docs/controllers.md) says
what one owes the framework.

## How it works

### The account

[`src/scripts.rs`](src/scripts.rs), 90 bytes. The account's state is one
covenant ID, that of its controller, held in its script. Its witness (the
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
| Otherwise, the next controller is 32 bytes. | The successor's script is that name followed by the account's own code. A longer name would run into the code, and could make the successor a script anybody spends. |
| The account comes back as exactly one output, bound to its input under the account ID. | The lineage stays one output, so "an input with the account ID" always means the account. |
| That successor keeps the account's value. | Nobody drains the account's reserve or pads it. |
| That successor holds the account script with the next controller. | The lineage stays an account. |

The account checks no signature and reads no other input or output. It
does not decide whether the controller it names may change: the
controller right after it decides, and the successor is authenticated
by that controller or, if it is a policy, by what it names. The
successor may stand at any output. A script finds it as the first output
the account's input authorizes, `OpAuthOutputIdx(input, 0)`, and the
library with `Coin::continued`. The account checks its successor's
script by building it: the push of the next controller, then the rest of
its own script, which it reads back from the end of its own signature
script, hashed into a P2SH script.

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

[`src/scripts.rs`](src/scripts.rs), 34 bytes. The address script holds
the account ID and has one rule: the transaction has an input that
carries that covenant ID. The address is the ordinary P2SH
address of that script: the hash of a fixed script with the account ID
in it. A coin is an ordinary output there with no covenant binding, the
only kind the library counts as a coin (`Kit::check_coins`). Any wallet
pays the address, and a payment touches nothing of the account.

One rule is enough. Once the opening is checked, the account's lineage
is one output, so the input with the account ID is the account, and the
account is spent only with the controller it names right after it. So
an asset moves only where that controller decides: the framework's
guarantee.

The address depends on the account ID alone. It stays when the account
comes to name another controller. Anyone who has the account ID derives
it (`Kit::receive_address`). The reverse does not work: the address is a
hash. A sender of KAS needs the address, or the account ID if its wallet
derives the address. A sender of tokens names the account ID as the
owner, or the script hash in the address if that is all it has:
[docs/tokens.md](docs/tokens.md).

### Written by hand

The account and the address are written opcode by opcode. That is a
deliberate exception: every other script here is written in Argent, and
the pinned compiler is the source of truth for it. A payment reveals
both scripts, so every payment pays for their size. Compiled from
Argent, the account was 147 bytes with a witness of 187, and the address
59 bytes with a coin's witness of 65. Written by hand, they are 90 and
34 bytes, with witnesses of 125 and 35: a payment of one coin is 92
bytes smaller.

Writing by hand gives up the compiler's checks, among them its rule
that an entry which emits a successor authorizes exactly one output.
What stands in for them:

- each rule is one block of the script, with a comment that says what
  it checks and what it does to the stack, and a test takes exactly that
  block out and shows what then gets through
  ([docs/security.md](docs/security.md#each-rule-is-necessary));
- [`tests/scripts.rs`](tests/scripts.rs) lists both scripts opcode by
  opcode, so a change to either shows up as a change to the listing;
- every test of every crate runs the two scripts in Rusty Kaspa's
  script engine.

No independent review of the listings has been done.

### Opening an account

A wallet opens an account from funds it already holds. The controller
is opened first, because the account needs its covenant ID. Then one
funding transaction (`Account::genesis`) spends any output the wallet
can unlock and creates the account, and change if any. The account is
one output holding the account script with that ID, bound to a new
covenant ID that consensus derives from the funding outpoint and the
output. That covenant ID is the account ID. The wallet then moves its
funds in by paying the address.

The account's value is its **reserve**. Every spend returns it
unchanged, and a small reserve raises the fee of every payment through
storage mass ([the one-time-signature sigscheme's
costs](../sigscheme-ots/README.md)).

The owner's wallet checks the opening with `Account::verify_genesis`
before it hands out the address, and so does anyone who takes an account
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

The library knows the two scripts and no controller. It does not talk
to a node: callers supply outpoints and UTXO entries they have verified
on their network. A wallet keeps the account and its controller as
`Spend::successors` returns them after each spend. Their outputs are
P2SH, so the chain shows the state an output holds only once it is
spent.

| Item | What it is |
| --- | --- |
| `Framework` | The two scripts, as templates with one 32-byte slot each ([`scripts`](src/scripts.rs)). `Framework::standard` gives them, `kit` and `kit_holding` make a kit. |
| `Kit` | A transaction builder over the framework, the apps of the controllers in use (their compiled Argent programs), and token programs. It derives the address (`address_script`, `receive_address`), checks coins (`check_coins`) and opens new lineages (`launch`, `launch_script`). |
| `Account`, `AccountState` | An account's live output and what it holds. `genesis` and `verify_genesis` open it and check the opening. `next` gives its state after a spend and refuses zero and the account's own ID. `spend` starts a spend. `check_closed` checks a transaction that closes it. |
| `Coin`, `Output` | An outpoint with its UTXO entry, and an output to create. `Coin::continued` finds a successor by its binding. |
| `Controller` | The trait every controller's crate implements for its live output: its script, opening, the check of an opening and of a live output, and its successor. |
| `SigScheme`, `Signer` | What a sigscheme's crate adds: what its key signs, given the engine's signing hash, and the arguments of its witness. `Signer` adds signing with a key the caller holds. |
| `Policy` | A policy as its crate hands it to a sigscheme's: its output, the witness that spends it, the script of its successor, and what it asks for and names. A policy checks no signature, so its witness is complete before anything is signed. |
| `Spend` | The spend builder every sigscheme signs with: one transaction of an account. |
| `kcc20::Transfer` | A KCC-20 transfer of the account's tokens inside a spend. |
| `vm::Measurement` | Runs every input in Rusty Kaspa's script engine and measures size, mass and the relay fee floor. |

A wallet follows this flow:

1. **Open.** The controller's crate opens the controller and verifies
   it (`Controller::genesis`, `Controller::verify_genesis`).
   `Account::genesis` opens the account that names it, and
   `Account::verify_genesis` checks the opening and gives the account ID.
2. **Receive.** `Kit::receive_address` gives the address. Payments arrive
   as coins, which `Kit::check_coins` confirms. Tokens arrive as outputs
   owned by the account ID (`kcc20::TokenState::held_by`).
3. **Pay.** `Account::spend` starts a `Spend` with the sigscheme that
   signs and what it holds afterwards. The caller adds the policies
   between the account and the sigscheme (`path`), coins, outputs, token
   transfers, lock time and, if it likes, another order of the outputs
   (`output_order`). `message` gives what the key signs, `assemble` or
   `prove` the transaction with the signature, and `successors` the
   account and the sigscheme afterwards.
4. **Change the controller.** `Spend::next_controller` makes the account
   come back naming another controller. The current controller approves
   that like any other part of the spend.
5. **Close.** `Spend::close` closes the account. Its controller approves
   that too, and the spend takes the account's reserve and coins
   wherever its outputs say.

```rust
let framework = Framework::standard();
let kit = framework.kit(&[&sigscheme_app])?;      // the compiled apps of the controllers in use
let naming = AccountState::naming(controller.id());
// `funding` is any output the wallet can unlock, and `unlock` unlocks it.
let opening = Account::genesis(&kit, &funding, unlock, &naming, reserve, &[])?;
let account = Account::verify_genesis(&opening, &kit, &naming)?;
let address = kit.receive_address(account.id, Prefix::Mainnet)?;

let spend = account.spend(controller, next_state).coins(coins).outputs(payments);
let signature = spend.sign(&kit, &key)?;          // or sign spend.message(&kit)? elsewhere
let tx = spend.prove(&kit, &signature)?;          // runs every input, checks the relay fee
let (account, controller) = spend.successors(&tx)?;
```

The [Schnorr sigscheme](../sigscheme-schnorr/README.md) shows the whole
flow with a real controller, from its opening on.

In a payment the builder lays the account out at input 0, the policies of the path
after it and the sigscheme behind them, then the coins and the token
inputs. Further accounts that the same signature covers
(`Spend::beside`) stand right before the policy each names. A spend that
changes a policy, a [repair](../../README.md#example-the-recovery-policy),
says so with `Spend::repair`, and the [recovery
policy](../policy-recovery/README.md) shows how a repair is laid out.
Every check runs before a signing hash leaves the builder, so before any
key signs: [docs/security.md](docs/security.md#what-the-library-refuses)
lists each refusal.

## What it costs

| | Witness bytes | Script units |
| --- | ---: | ---: |
| The account, at input 0 | 125 | 794 |
| Each coin | 35 | 102 |

Script units are what Rusty Kaspa's script engine meters when it runs an
input, and each input commits a budget of them. Each further coin adds
89 bytes to the transaction. These numbers are the same under every
controller, and `tests/costs.rs` pins them. At input 1, where a repair
puts it, the account runs 802 units. What the controller adds depends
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
  spend when the caller names each (`Spend::beside`).
- **One signer per spend in the library.** The spend builder signs with
  one sigscheme. It covers several accounts only when that one signature
  covers them all. A transaction in which several sigschemes sign is
  built by hand.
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
| [`src/scripts.rs`](src/scripts.rs) | The account script and the address script, opcode by opcode, in blocks with a map of each script at the top, each rule a block of its own. |
| [`src/framework.rs`](src/framework.rs) | `Framework`, `Kit`, `Account`, `AccountState`, `Coin`, `Output`, `Policy`. |
| [`src/controller.rs`](src/controller.rs) | The `Controller` trait. |
| [`src/spend.rs`](src/spend.rs) | The `Spend` builder, `SigScheme`, `Signer`, `Beside`, and the engine's signing hash and fee of a transaction. |
| [`src/genesis.rs`](src/genesis.rs) | `verify_singleton_genesis`: a lineage starts as one output of the expected script. Every check of an opening rests on it. |
| [`src/kcc20.rs`](src/kcc20.rs) | KCC-20 tokens held by an account. |
| [`src/vm.rs`](src/vm.rs) | Runs inputs in Rusty Kaspa's script engine and measures transactions. |
| [`tests/account.rs`](tests/account.rs) | The account: its opening, its controller right after it, its successor, the controller it names. |
| [`tests/address.rs`](tests/address.rs) | The address: what it depends on, deposits, coins that leave only beside their account, and what an open controller lets anybody do. |
| [`tests/authorized.rs`](tests/authorized.rs) | What the script engine and the compiler guarantee about the outputs an input authorizes. |
| [`tests/checks.rs`](tests/checks.rs) | What the library refuses before anything is signed. |
| [`tests/necessity.rs`](tests/necessity.rs) | Each rule removed from a copy of the scripts, and what then gets through. Closing, and a copy of the account outside every covenant. |
| [`tests/policy.rs`](tests/policy.rs) | A policy with two paths, [`tests/contracts/policy.ag`](tests/contracts/policy.ag), one level below the account. |
| [`tests/kcc20.rs`](tests/kcc20.rs) | KCC-20 tokens held and moved by an account. Needs the submodule `upstream/kcc20-reference`. |
| [`tests/costs.rs`](tests/costs.rs) | The costs above, and those of a token transfer. |
| [`tests/scripts.rs`](tests/scripts.rs) | Both scripts listed opcode by opcode, their sizes, 90 and 34 bytes, and the address as the hash of the template with the account ID in it. |
| [`tests/common/`](tests/common/mod.rs), [`tests/contracts/open.ag`](tests/contracts/open.ag) | The fixtures. Every controller in these tests is an open controller, which checks nothing, so whatever still holds is the framework's. Never name one in a real account. |
| [`docs/controllers.md`](docs/controllers.md) | What a controller may rely on, what it owes, and how to build and test one. |
| [`docs/tokens.md`](docs/tokens.md) | How an account holds and moves KCC-20 tokens. |
| [`docs/security.md`](docs/security.md) | What the framework guarantees, the evidence, the assumptions, and what is not verified. |
| [`docs/open-questions.md`](docs/open-questions.md) | What is undecided. |
