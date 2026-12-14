# Writing a controller

A controller is what an account or a policy names, and its script
decides whether a spend is fine ([root
README](../../../README.md#the-controller-decides)). It is a sigscheme,
which checks a signature, or a policy, which names other controllers.
Anyone can write one, and the account and the address do not change for
it. This document is the interface between the framework and a
controller: what a controller may rely on, what it owes, what it
decides, the conventions between crates, and how to build and test one
with this crate.

The examples are [kaa-examples-sigscheme-ots](../../../examples/sigscheme/ots/README.md),
[kaa-examples-sigscheme-schnorr](../../../examples/sigscheme/schnorr/README.md),
[kaa-examples-sigscheme-schnorr-masked](../../../examples/sigscheme/schnorr-masked/README.md),
and [kaa-examples-policy-recovery](../../../examples/policy/recovery/README.md). No library among
them depends on another: only their tests and the recovery policy's
example combine them.

## What a controller may rely on

The account and the address script enforce these in every transaction,
whatever the controller is. [security.md](security.md#what-the-scripts-establish)
lists the tests.

1. **Nothing of the account moves without the account, and the account
   moves only with its controller right after it.** A coin is spent only
   in a transaction that spends its account, and so is a token the
   account owns. The account is spent only with the output it names at
   the input right after it, wherever the account stands.
2. **An account stands right before the controller it names.** A
   controller the account names directly stands at the input right after
   the account. So an account that names a policy, if it is in the
   transaction, is the input right before that policy. The input right
   before a policy is not always such an account. Other accounts may be
   in the transaction, each right before its own controller.
3. **The one output the account's input
   [authorizes](../README.md#the-account) is its next state.** An output
   that starts a new lineage is bound to its input too, but not
   authorized by it. The account comes back as exactly one output, bound
   to its input under the account ID, with its script and its value, at
   any output. Only the controller ID inside it can differ. It is the
   only output the account's input authorizes, so a script finds it with
   `OpAuthOutputIdx(input, 0)`. Or the account closes, and its input
   authorizes no output at all. A controller that authenticates the
   script of that output has authenticated which controller the account
   names next.
4. **The account's script is one for all.** Only the controller ID
   inside it varies, so anyone computes the script an account holds for
   any controller ID (`Account::new(controller).pay_to_script_hash()`).

## What a controller owes

### 1. It authenticates everything the transaction does with what the account holds

The controller's presence releases every coin and every token of the
account. Presence is not approval. A controller that checks a
signature over "pay 5 KAS to Bob" and nothing else lets anybody add
another coin of the account as an input and an output to themselves.

There are two ways:

- **Sign the whole transaction:** every input and every output, the
  account's successor included. This is complete without knowing what a
  coin or a token is. Every sigscheme of this repository does it.
- **Sign a part, and prove the rest harmless:** sign a leading part of
  the inputs and outputs that holds every successor of the spend (the
  account's, the controller's own, each policy's and each token output)
  and whose outputs take all the value of its inputs, and require that
  every input outside it is locked by a plain key. A key-locked input
  has no script logic, so it cannot be a coin or a token of the account,
  and an output outside the part can take only what those inputs bring.
  This lets a sponsor add a fee without a new signature. No controller of
  this repository does it, and no test runs it.

Anything looser needs an argument that an input it did not look at
cannot be the account's. "It is not a coin" is not enough: a token of
the account is released the same way, and a controller cannot recognize
every token script.

The signed message also fixes three things:

- **The account.** Several accounts can name one controller, and a
  signature for one must not serve another. The account's outpoint or
  its ID fixes it. A controller that learns from its witness where the
  account stands signs the account ID it reads there.
- **The controller.** Two controllers can hold the same key. The
  controller's covenant ID fixes it, or its outpoint, which the engine's
  signing hash of its own input covers.
- **The account's successor.** Otherwise whoever relays the transaction
  chooses which controller the account names next.

Tokens need nothing more. A token's new owner is in the script of its
output, so a controller that authenticates every output has fixed who
gets which tokens. A token input is a script, so the rule that admits
only key-locked inputs beyond the signed part refuses it, as it refuses a
coin. Two things belong in a controller's library, not its script: a
sigscheme whose keys sign once refuses token inputs that are open to
borrowed receive ([tokens.md](tokens.md#receiving)), and a controller
with bounds on inputs and outputs counts the token inputs and outputs
against them.

### 2. It returns exactly one successor of its own

The account names a covenant ID, and that ID must keep meaning one
output with the controller's script.

- An entry that returns no successor ends the lineage. The account then
  names an ID that no output carries, and is frozen.
- An entry that returns two makes two controllers under one ID.
- An entry that returns a successor with another script hands the
  account to that script.

In Argent this is `emits next: YourActor` on every entry, in an app that
holds that one actor. The compiler then requires that the input
authorizes exactly one output, and takes that output as `next`, wherever
it stands. A controller adds no rule about its successor's place.

An entry may also start new covenants. An output bound to its input
under a new ID is not its lineage: the engine does not count it for that
input, and it never takes the successor's place. A further output under
the controller's own ID would make its lineage more than one output.

### 3. Its lineage starts as one output

"This controller runs this script" is a statement about its whole
history. It is true if the lineage started with exactly one output of
the script and every entry returns one successor of it. Nothing on chain
checks the start. Whoever writes a controller's ID into an account or a
policy verifies its opening first, with `Controller::verify_genesis`,
which rests on `TransactionExt::verify_singleton_genesis`.

## What a controller decides

The framework has no opinion on these. A controller should have one, and
say so.

| Question | Why it matters |
| --- | --- |
| How is replay prevented? | A controller is an output, so each of its states is spent once. A key that signs more than once needs the message to fix the controller's state or the transaction's inputs. A message that fixes the account's outpoint also means that a spend signed before the account came to name another controller cannot confirm once that change has. |
| Who may make the account name another controller? | Whoever can get a successor of the account with another controller ID accepted. If the everyday key signs that output like any other output, the everyday key can. A separate role needs a separate path, as the recovery policy has. |
| What if the keys or the state are lost? | The framework has no way out past the controller. Recovery is a policy above the sigscheme, or there is none. |
| Who pays the fee? | A controller that signs the whole transaction fixes the fee when it signs. One that admits key-locked inputs beyond its signed part lets a sponsor add one. |
| May one controller serve several accounts? | It works if the signed message names the account. One key state then serves them all, and a spend of one advances it for all. A controller that the accounts name directly acts for one of them per transaction. |
| How large may a transaction be? | Script loops are unrolled at compile time, so the bounds on inputs and outputs are part of the script and of its size. |

## Conventions

Controllers of several crates meet in one transaction, and their wallets
sit side by side. Two conventions keep what one crate hashes or derives
from serving another crate.

- **Tags.** Each hash a crate tags has a tag of its own: one private
  byte, distinct from every other tag of the crate. It has exactly one
  function in the crate's Rust library and, if a script computes it, one
  Argent function in an importable file. The crate's own script may write
  the hash out with its tag. Another crate never spells the tag: it calls
  the Rust function or imports the Argent one. A format that changes gets
  a new byte, and a byte that is retired is never used again.
- **Keys.** A key derived from a wallet's secret is derived under a
  readable domain that holds the crate's full name and the version of
  its format, such as `kaa-examples-sigscheme-ots/v1/wallet/slot`. Then no two
  crates derive the same key from one secret.

## Policies

A policy does what an account does, one level down: it names other
controllers and asks for one of them among the inputs. A `cov_id` in its
state and `require(spend.co_spent());` are all it takes. It checks no
signature. A transaction carries only the policies on its path, so a
recovery path costs a payment nothing ([root
README](../../../README.md#policies-compose)).

What to get right:

- **Presence is still not approval.** A policy approves nothing by
  itself, and rule 1 falls to what it names. A sigscheme it names
  authenticates everything the transaction does with what the account
  holds, the policy's own successor included. A policy it names leaves
  that to what it names in turn, down to the last.
- **Say what each path may change.** A path that leaves the account's
  successor free lets whoever opens it make the account name another
  controller. The recovery policy holds the account on its spend path
  and leaves it free on its recovery path.
- **Hold the account by where it stands.** A policy names no account. It
  knows which input is the account it serves only because the account
  names it and stands right before it. A rule about any other input can
  be met by an input that is not the account.
- **Fix no input index.** A sigscheme stands right after the account when
  the account names it, and behind the policies otherwise. A policy
  stands right after an account, behind another policy, or in a repair
  in front of the account. A script that finds its successor by its
  binding, and fixes no place of its own, serves in every one of these
  places.
- **Verify every opening.** An account ID leads to a controller, and a
  policy to further IDs. Whoever relies on the account verifies each
  opening, down to the last.

A sigscheme and a policy meet without knowing each other. The sigscheme
signs the whole transaction, so it covers every policy without reading
one. The policy asks for a covenant ID, so any sigscheme can stand
behind it.

In the library a policy's crate hands out a `Policy`, and the
sigscheme's spend builder lays it into the transaction. The builder
follows `Policy::asks_for` from each account of the spend to the signing
sigscheme and refuses a policy on no such way. It signs over a policy
that comes back changed (`Policy::changed`) only in a spend that says it
is a repair. And it refuses to lay a policy that holds the input before
it (`Policy::holds_input_before`) behind an input that does not come
back as it was (`Policy::check_laid_in`). What a policy does not say of
itself, the builder cannot read. The policy's own script refuses a
transaction without the output it asks for, and `Spend::assemble` runs
every script before it hands out a transaction.

## Names

A name is a covenant ID held in a state: the controller an account
names, the controllers a policy names. No script checks that a name is
right. Every 32 bytes are a possible covenant ID, and a wrong one looks
like a right one. An account that names itself is frozen. A policy that
names itself in a slot opens that path to anybody. A wrong name is the
mistake of whoever holds the authority to write it, and they catch it by
verifying the opening behind it.

Zero is the one value a script handles, and only where it reads the
covenant ID of one input it picks: an input outside every covenant reads
as zero there, so a held zero would be met by any ordinary coin. So the
account never comes to name zero: naming zero next closes it. Where a script asks for a name at any
input, with `co_spent()`, zero is a dead name like any other: no input
counts as an input of covenant zero, and the path that names it never
opens.

Scripts carry no other rule against a developer's mistake. The libraries
refuse some mistakes before anything is signed: `AccountCoin::next_account` refuses
zero and the account's own ID, `Framework::address` refuses account ID
zero, and the spend builder refuses an account that comes back naming an
account of the spend, a changed policy that names one, and an output to
a script the engine's `is_unspendable` names or to the address of
account ID zero. What a name leads to outside the spend no library
knows: whoever writes an ID that no output carries into an account
freezes the account for good. A controller that can approve a close
(`Spend::close`) can end the account the same way, and that is the
point of closing.

## Building one with the devkit

A controller's crate depends on `kaa-core-account` and
[kaa-devkit-argent](../../../devkit/argent/README.md), and compiles its own
app.

```rust
let mine = argent::build_file("contracts/mine.ag", build_dir)?; // the controller's own app
let kit = Kit::new(&[&mine])?;                                 // one builder over it, the account and the address
```

An actor in a kit is named `<app in snake case>::<Actor>`.

| To | Use |
| --- | --- |
| Describe the controller | Implement `Controller`: its state, its actor, and how its state is written for the Argent runtime. It then has `script`, `genesis`, `verify_genesis`, `check`, `check_named_by` and `successor`. `check_state` refuses a state its library must never open or install. |
| Open and verify it | `Controller::genesis`, which uses `Kit::launch`, and `Controller::verify_genesis` |
| Sign, as a sigscheme | Implement `SigScheme`: the entry its witness calls, its `message` from the engine's signing hash, the `arguments` of its witness, and its own refusals in `check_spend`. `AccountCoin::spend` then gives a `Spend`, and every check runs before a signing hash leaves it. Implement `Signer` as well if the caller holds the key. |
| Stand on the path, as a policy | Hand out a `Policy`: its output, its witness, the script of its successor, and `holds_input_before`, `asks_for` and `names` as far as the crate knows them. |
| Find a successor | `Coin::continued`: the one output bound to an input under its covenant ID, at any index. |
| Build a transaction by hand | `AccountCoin::begin` or `AccountCoin::enter` for the account and its successor, `TxContext::actor_input` and `actor_output` for the controller, and `AccountCoin::check_paired` on the result before signing. |
| Commit to the account's successor | `AccountCoin::successor_output` |
| Add coins and tokens | `Framework::check_coins` and `Kit::address_input`. `Transfer::check_all`, `Transfer::append_inputs`, `Transfer::append_outputs`, and `Transfer::created` for the outputs to sign. |
| Run in the script engine | `TransactionExt::execute`, and `Spend::prove` for the whole check |
| Measure, in a test or a benchmark | `Measurement` of kaa-testing |
| Build what the runtime refuses, in a test | `ArtifactExt::entry_witness` of kaa-devkit-argent |
| Show what a rule of its script stops, in a test | A function that compiles an edited copy, under a feature `test-hooks` that only its tests turn on, as each crate here does with `Contracts::compile_edited` of kaa-devkit-argent. For a rule of the account or the address, `without_rule` of kaa-testing. |

## Testing one

The tests of this crate use an open controller,
[`tests/contracts/open.ag`](../tests/contracts/open.ag), which checks
nothing. Whatever holds with it is the framework's. Everything else is
the controller's, and needs tests of its own:

- **Tamper tests.** Take a validly signed transaction and change one
  thing: an amount, a payee, an added input or output, the account's
  successor, a token output sent to somebody else, a token input
  appended. The controller's script refuses each.
- **Replay tests.** The same signature on the controller's next state, on
  another controller with the same key, and beside another account that
  names the same controller.
- **Necessity tests.** Remove one `require` at a time from a copy of the
  script and show a transaction that then gets through, as
  [`tests/necessity.rs`](../tests/necessity.rs) does for the framework.

## Checklist

- [ ] Every entry of a sigscheme authenticates every input and output it
      does not prove harmless, the account's successor and every token
      output included.
- [ ] The signed message fixes the account and the controller.
- [ ] Every entry returns exactly one successor of the same actor, in an
      app with that one actor.
- [ ] Every tagged hash has a tag of its own, one byte, spelled only in
      its one Rust function and its one Argent function. Every key
      derivation domain carries the crate's full name.
- [ ] Wherever the script compares a held ID with the covenant ID of one
      input it picks, that ID cannot be zero.
- [ ] The controller says who may make the account name another
      controller, and what happens when its keys are lost.
- [ ] Its opening is verified before its ID is written anywhere. For a
      policy, so is the opening of every controller it names, down to the
      last, and every sigscheme among them authenticates everything the
      transaction does with what the account holds.
- [ ] Tamper, replay and necessity tests exist and pass.
