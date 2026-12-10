# kaa-account

The framework itself: the two scripts every account runs, and the Rust
library a wallet builds transactions with. The [root
README](../../README.md#how-it-works) tells the story: an asset requires
its account, the account requires its controller, and the controller
decides. This crate holds the account and the address, fixed for the
life of every account, and no controller. Sigschemes and policies are
crates of their own, and [docs/controllers.md](docs/controllers.md) says
what one owes the framework.

## How it works

### The account

[`contracts/account.ag`](contracts/account.ag), 147 bytes compiled. The
account holds one value, the covenant ID of its controller. It has one
entry, whose witness gives the controller the account names next. Its
rules:

| Rule | What it is for |
| --- | --- |
| The input right after the account carries the covenant ID it names. | The whole authorization: the account follows that output and nothing else. It also pairs the two, so a policy finds the account it serves at the input right before its own. |
| The account comes back as exactly one output, bound to its input under the account ID, holding the account script with the controller its witness gives. | The lineage stays one output, so "an input with the account ID" always means the account. The compiler writes this rule for every entry that emits a successor. |
| That successor keeps the account's value. | Nobody drains the account's reserve or pads it. |
| The account never comes to name zero. | Zero is the covenant ID every ordinary coin reads as, and an ordinary coin can stand right after the account. An account naming zero would follow any coin. |
| The account is an output of a covenant. | Defence in depth: the compiler's rule above already refuses a copy of the script outside every covenant. |

The account checks no signature and reads no other input or output. It
does not decide whether the controller it names may change: the
controller right after it decides, and authenticates the account's
successor. The successor may stand at any output. A script finds it as
the first output the account's input authorizes,
`OpAuthOutputIdx(input, 0)`, and the library with `Coin::continued`. An
account that names itself is frozen, not open: it never stands right
after itself, so nothing spends it again.

Each rule is tested by removing it from a copy of the script:
[docs/security.md](docs/security.md#each-rule-is-necessary).

### The address

[`contracts/address.ag`](contracts/address.ag), 59 bytes compiled. The
address script holds the account ID and has one rule: the transaction
has an input that carries that covenant ID. The address is the ordinary
P2SH address of that script, and a coin is an ordinary output there with
no covenant binding. Any wallet pays it, and a payment touches nothing of
the account.

One rule is enough because of what the account guarantees. Its lineage
is one output, so the input with the account ID is the account, and the
account is spent only beside its controller.

The address depends on the account ID alone. It stays when the account
comes to name another controller. Anyone who has the account ID derives
it (`Kit::receive_address`). The reverse does not work: the address is a
hash. A sender of KAS needs the address, or the account ID if its wallet
derives the address. A sender of tokens names the account ID as the
owner, or the script hash in the address if that is all it has:
[docs/tokens.md](docs/tokens.md).

The library counts only unbound outputs at the address as coins
(`Kit::check_coins`). The script does not look at its own covenant ID, so
an output with the address script and a covenant binding is spent beside
the account as well: a gift in an unusual wrapping.

### Opening an account

The controller is opened first, because the account needs its covenant
ID. Then one funding transaction creates the account
(`Account::genesis`): one output holding the account script with that
ID, bound to a new covenant ID that consensus derives from the funding
outpoint and the output. That covenant ID is the account ID.

Whoever relies on an account ID checks its opening with
`Account::verify_genesis`:

1. The transaction binds exactly one output.
2. That output holds the account script naming the expected controller,
   and the controller is not zero.
3. Its covenant ID is the one consensus derives for a lineage that starts
   with this output alone.

This check is load-bearing, because no script can make it. A script runs
when its output is spent, not when it is created: an account opened
naming zero follows any ordinary coin from its first spend on, and the
rule against zero guards only what a spend installs. And the address script
cannot tell a genuine account ID from any other 32 bytes. A lineage that
started with two outputs, or with another script, releases the coins at
its address beside any output of that lineage, whatever that output
checks. An address is only as good as the opening behind its account ID.

The check does not show that the funding transaction was accepted on the
intended network: the caller establishes that. The caller also verifies
the controller's opening first, with its crate's
`Controller::verify_genesis`, because the account cannot see what an ID
leads to. And the caller pins the account ID it gets back: anyone can
open another genuine account that names the same controller.

### Where things stand in a transaction

![A payment, and which script checks what](../../docs/images/transaction.svg)

| Place | What stands there | Required by |
| --- | --- | --- |
| Any input | The account | no rule |
| The input right after the account | The controller it names | the account |
| Any other input | The account's coins and tokens, and whatever else the controller allows | the controller |
| Any output | The account's successor, bound to the account's input | the account |
| Any other output | Whatever the controller allows | the controller |

- **Several accounts** act in one transaction, each right before its own
  controller. Two accounts that name one controller cannot: each needs it
  right after itself, and it stands at one input.
- **Coins** stand at any other input, in front of the account or behind
  its controller. One account input releases any number of them.
- **Outputs** stand in any order. Kaspa binds each continuing output to
  the input it continues, and every script and the library find a
  successor by that binding, never by its place.

An account also holds KCC-20 tokens, with no script of its own for them:
a token names the account ID as its owner and asks for the account among
the inputs, as a coin does. [docs/tokens.md](docs/tokens.md) has the
details.

## Using it

The library knows the two scripts and no controller. It does not talk
to a node: callers supply outpoints and UTXO entries they have verified
on their network.

| Name | What it is |
| --- | --- |
| `Framework` | The two compiled scripts. `Framework::compile` builds them, `kit` and `kit_holding` make a kit. |
| `Kit` | A transaction builder over the framework and the apps it is given: controllers and token programs. It derives the address (`address_script`, `receive_address`), checks coins (`check_coins`) and opens new lineages (`launch`). |
| `Account`, `AccountState` | An account's live output and what it holds. `genesis` and `verify_genesis` open it and check the opening. `next` gives its state after a spend and refuses zero and the account's own ID. `spend` starts a spend. |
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
3. **Spend.** `Account::spend` starts a `Spend` with the sigscheme that
   signs and what it holds afterwards. The caller adds the policies
   between the account and the sigscheme (`path`), coins, outputs, token
   transfers, lock time and, if it likes, another order of the outputs
   (`output_order`). `message` gives what the key signs, `assemble` or
   `prove` the transaction with the signature, and `successors` the
   account and the sigscheme afterwards.
4. **Change the controller.** `Spend::next_controller` makes the account
   come back naming another controller. The current controller approves
   that like any other part of the spend.

```rust
let framework = Framework::compile(build_dir)?;
let kit = framework.kit(&[&sigscheme_app])?;      // the apps of the controllers in use
let account = Account::verify_genesis(&opening, &kit, &AccountState::naming(controller.id()))?;
let address = kit.receive_address(account.id, Prefix::Mainnet)?;

let spend = account.spend(controller, next_state).coins(coins).outputs(payments);
let signature = spend.sign(&kit, &key)?;          // or sign spend.message(&kit)? elsewhere
let tx = spend.prove(&kit, &signature)?;          // runs every input, checks the relay fee
let (account, controller) = spend.successors(&tx)?;
```

The builder lays the account out at input 0, the policies of the path
after it and the sigscheme behind them, then the coins and the token
inputs. In a repair, every policy after the first that comes back as it
was stands in front of the account instead. Further accounts that the
same signature covers
(`Spend::beside`) stand right before the policy each names. Every check
runs before a signing hash leaves the builder, so before any key signs:
among others, every account among the inputs is one the caller named, a
policy comes back changed only in a spend that says it is a repair
(`Spend::repair`), and no output pays to a script nobody can spend.
[docs/security.md](docs/security.md#what-the-library-refuses) lists
every refusal.

## What it costs

| | Witness bytes | Script units |
| --- | ---: | ---: |
| The account, in every spend | 187 | 1,545 |
| Each coin | 65 | 192 |

Each further coin adds 119 bytes to the transaction. These numbers are
the same under every controller, and `tests/costs.rs` pins them. What the
controller adds depends on it. The account also holds a reserve, which
every spend returns to it unchanged. A token transfer costs what the
token's program costs: [docs/tokens.md](docs/tokens.md#what-it-costs).

## Limits

- **No way out past the controller.** If a controller's keys or state are
  lost and no policy above it can replace it, the account is stuck. The
  framework has no rule of its own for that, on purpose.
- **Two accounts that name one controller never act in one
  transaction.** Further down, one sigscheme serves several accounts in
  one spend, when the caller names each (`Spend::beside`).
- **One signer per spend in the library.** The spend builder signs with
  one sigscheme. It covers several accounts only when that one signature
  covers them all. A transaction in which several sigschemes sign is
  built by hand.
- **The opening is checked off chain.** Nothing on chain ties an account
  ID to a genuine account.
- **A fixed reserve.** The account keeps the value it was opened with.
- **One token program.** Tokens were run against the KCC-20 reference
  program only.

[docs/security.md](docs/security.md) has what is established and what is
not, and [docs/open-questions.md](docs/open-questions.md) what is
undecided.

## Layout

| Path | What it holds |
| --- | --- |
| [`contracts/`](contracts) | `account.ag` and `address.ag` in Argent. `generated/` holds the Silverscript the pinned compiler makes of them, checked in so that it can be read. `KAA_UPDATE_GENERATED=1 cargo test -p kaa-account --test generated` rewrites it. |
| [`src/framework.rs`](src/framework.rs) | `Framework`, `Kit`, `Account`, `AccountState`, `Coin`, `Output`, `Policy`. |
| [`src/controller.rs`](src/controller.rs) | The `Controller` trait. |
| [`src/spend.rs`](src/spend.rs) | The `Spend` builder, `SigScheme`, `Signer`, `Beside`, and the engine's signing hash and fee of a transaction. |
| [`src/genesis.rs`](src/genesis.rs) | `verify_singleton_genesis`: a lineage starts as one output of the expected script. Every check of an opening rests on it. |
| [`src/kcc20.rs`](src/kcc20.rs) | KCC-20 tokens held by an account. |
| [`src/vm.rs`](src/vm.rs) | Runs inputs in Rusty Kaspa's script engine and measures transactions. |
| [`tests/account.rs`](tests/account.rs) | The account: its opening, its controller right after it, its successor, the controller it names. |
| [`tests/address.rs`](tests/address.rs) | The address: what it depends on, deposits, coins that leave only beside their account, and the trust statement. |
| [`tests/authorized.rs`](tests/authorized.rs) | What the script engine and the compiler guarantee about the outputs an input authorizes. |
| [`tests/checks.rs`](tests/checks.rs) | What the library refuses before anything is signed. |
| [`tests/necessity.rs`](tests/necessity.rs) | Each rule removed from a copy of the scripts, and what then gets through. |
| [`tests/policy.rs`](tests/policy.rs) | A policy with two paths, [`tests/contracts/policy.ag`](tests/contracts/policy.ag), one level below the account. |
| [`tests/kcc20.rs`](tests/kcc20.rs) | KCC-20 tokens held and moved by an account. Needs the submodule `upstream/kcc20-reference`. |
| [`tests/costs.rs`](tests/costs.rs) | The costs above, and those of a token transfer. |
| [`tests/generated.rs`](tests/generated.rs) | The checked-in Silverscript is current, each app holds one actor with one entry, and the two scripts are 147 and 59 bytes. |
| [`tests/common/`](tests/common/mod.rs), [`tests/contracts/open.ag`](tests/contracts/open.ag) | The fixtures. Every controller in these tests is an open controller, which checks nothing, so whatever still holds is the framework's. Never name one in a real account. |
| [`docs/controllers.md`](docs/controllers.md) | What a controller may rely on, what it owes, and how to build and test one. |
| [`docs/tokens.md`](docs/tokens.md) | How an account holds and moves KCC-20 tokens. |
| [`docs/security.md`](docs/security.md) | The trust statement, the evidence, the assumptions, and what is not verified. |
| [`docs/open-questions.md`](docs/open-questions.md) | What is undecided. |

`cargo test -p kaa-account` runs every test. The token tests fail without
the submodule `upstream/kcc20-reference`.
