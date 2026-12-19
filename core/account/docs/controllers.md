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

The examples are
[kaa-examples-sigscheme-ots-contract](../../../examples/sigscheme/ots/README.md),
[kaa-examples-sigscheme-schnorr-contract](../../../examples/sigscheme/schnorr/README.md),
[kaa-examples-sigscheme-schnorr-masked-contract](../../../examples/sigscheme/schnorr-masked/README.md),
[kaa-examples-sigscheme-slh-dsa-contract](../../../examples/sigscheme/slh-dsa/README.md),
and
[kaa-examples-policy-recovery-contract](../../../examples/policy/recovery/README.md).
No library among them depends on another: only their tests and the
recovery policy's example combine them.

## What a controller may rely on

The account and the address script enforce these in every transaction,
whatever the controller is. [security.md](security.md#what-the-scripts-establish)
lists the tests.

1. **Nothing of the account moves without the account, and the account
   moves only beside its controller.** A coin is spent only in a
   transaction that spends its account, and so is a token the account
   owns. The account is spent only with the output it names among the
   inputs, wherever the two stand.
2. **A controller reads what its caller does.** The account requires
   that its controller's signature script start with a
   [reference](../README.md#the-caller-reference) to the account: the
   input the account stands at, and whether the account is changed, that
   is, comes back naming another controller or closes. So beside the
   account that names it, a controller reads the truth about that
   account in the first argument of its entry. A caller reference names
   one input, so a controller answers one caller in a transaction. Spent
   without its caller, a controller reads whatever its witness says:
   nothing holds its witness to the truth then, and nothing relies on
   the answer.
3. **The one output the account's input
   [authorizes](../README.md#the-account) is its next state.** An output
   that starts a new lineage is bound to its input too, but not
   authorized by it. The account comes back as exactly one output, bound
   to its input under the account ID, with its script, at any output.
   Only the controller ID inside it can differ. Its value is not the
   account's to fix: the controller decides it. It is the only output
   the account's input authorizes, so a script finds it with
   `OpAuthOutputIdx(input, 0)`. Or the account closes, and its input
   authorizes no output at all. A controller that authenticates the
   script of that output has authenticated which controller the account
   names next.
4. **The account's script is one for all.** Only the controller ID
   inside it varies, so anyone computes the script an account holds for
   any controller ID (`Account::new(controller).pay_to_script_hash_script()`).

## What a controller owes

### 1. It authenticates everything the transaction does with what the account holds

The controller's presence releases every coin and every token of the
account. Presence is not approval. A controller that checks a
signature over "pay 5 KAS to Bob" and nothing else lets anybody add
another coin of the account as an input and an output to themselves.

There are two ways:

- **Sign the whole transaction:** every input and every output, the
  account's successor with its value included. This is complete without
  knowing what a coin or a token is. Every sigscheme of this repository
  does it.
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
only key-locked inputs beyond the signed part refuses it, as it refuses
a coin. Two things belong in a controller's library, not its script: a
sigscheme whose keys sign once refuses token inputs that are open to
borrowed receive ([tokens.md](../../devkit/docs/tokens.md#receiving)),
and a controller with bounds on inputs and outputs counts the token
inputs and outputs against them.

### 2. It takes the reference to its caller and says which callers it answers

Every entry takes the caller reference as its first argument,
`byte[2] caller_ref`, so that its signature script starts with the three
bytes its caller compares: `OpData2` and the two bytes of
`2 * index + spent`. An entry with another first argument is never
asked: the caller refuses.

The last bit is 1 for a caller that is only spent and 0 for one that is
changed, and each entry decides which of the two it answers:

- A sigscheme answers every caller. Its signature covers the caller's
  successor, so whoever signs has approved the change.
- A policy path that must leave its caller as it is requires
  `int(caller_ref) % 2 == 1`. Without that rule the path changes
  whatever the controller it asks lets through.
- A policy that asks a controller in turn passes the change on
  ([policies](#policies)).

The engine takes a push in more than one form, and the caller reads the
bytes of the witness. So whoever writes the witness pushes the caller
reference with `OpData2`, as `CallerRef::script` of kaa-core-account
does.

### 3. It returns exactly one successor of its own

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

### 4. Its lineage starts as one output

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
| May one controller serve several accounts? | It works if the signed message names the account. One key state then serves them all, and a spend of one advances it for all. A controller answers one caller in a transaction, so it acts for one of them per transaction. |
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
  its format, such as `kaa-examples-sigscheme-ots-wallet/v1/journal/slot`. Then no two
  crates derive the same key from one secret.

## Policies

A policy does what an account does, one level down: it names other
controllers and asks one of them. A `cov_id` in its state and one rule
are all it takes:

```
require(OpTxInputScriptSigSubstr(OpCovInputIdx(spend, 0), 0, 3)
    == byte[](byte[1](0x02) + OpNum2Bin(2 * this.activeInputIndex + spent, 2)));
```

`OpCovInputIdx(spend, 0)` is the first input of the covenant the slot
`spend` names, and there is none unless that controller is in the
transaction. Its signature script starts with the reference to the
policy: the input the policy stands at, and in `spent` whether the
policy asks about a spend, 1, or about a change, 0. The policy checks no
signature. A transaction carries only the policies on its path, so a
recovery path costs a payment nothing ([root
README](../../../README.md#policies-compose)).

What to get right:

- **Presence is still not approval.** A policy approves nothing by
  itself, and rule 1 falls to what it names. A sigscheme it names
  authenticates everything the transaction does with what the account
  holds, the policy's own successor included. A policy it names leaves
  that to what it names in turn, down to the last.
- **Say what each path may change.** A path that answers a caller that
  is changed lets whoever opens it make the account name another
  controller, or close it. The recovery policy answers only a caller
  that is only spent on its spend path, and every caller on its recovery
  path.
- **Pass the change on.** A policy asks about a change when its caller
  is changed, or when the policy is changed itself by its own rules. A
  policy that kept either to itself would hide the change from the
  controller it asks: behind it, a path that answers only a caller that
  is only spent would move the account, or replace the policy's names.
- **Know the caller by the reference to it alone.** A policy names no
  account. It knows what its caller does only from the caller reference,
  and only beside that caller is the reference held to the truth. So
  each path is sound for every caller reference it answers, whoever
  wrote it: spent without its caller, a policy does only what the
  controller it asks lets through.
- **Fix no input index.** A script that finds the controller it asks by
  covenant ID and its successor by its binding, and fixes no place of
  its own, serves wherever its inputs stand.
- **Verify every opening.** An account ID leads to a controller, and a
  policy to further IDs. Whoever relies on the account verifies each
  opening, down to the last.

A sigscheme and a policy meet without knowing each other. The sigscheme
signs the whole transaction, so it covers every policy without reading
one, and it answers every caller. The policy asks for a covenant ID, so
any sigscheme can stand behind it.

In the library a policy's crate implements `Policy`: for each way
through its script, the entry, its arguments, what the policy holds
afterwards, which controller it asks and whether it answers a caller
that is changed. `Live::call` makes a `PolicyCall` of a live policy and
one such way, and the sigscheme's `Spend` lays it into the transaction:
the account, the policies of the path and the sigscheme, each right
after the input that asks it. The spend writes each controller the
reference to the input before it, as changed if the account is changed
or a policy before it on the path is (`PolicyCall::changed`: its
successor holds another script than it does). It holds each policy to
`Policy::asks`: a policy asks for the controller right after it, the
last one for the signing sigscheme, and any other order is refused. And
it refuses a policy that is asked about a change and whose entry answers
none (`Policy::answers_change`). What a policy's crate says of it, the
spend takes as said: it cannot read the script. The policy's own script
refuses a transaction without the controller it asks, and
`Spend::assemble` runs every script before it hands out a transaction.

## Names

A name is a covenant ID held in a state: the controller an account
names, the controllers a policy names. No script checks that a name is
right. Every 32 bytes are a possible covenant ID, and a wrong one looks
like a right one:

- **An ID that no output carries** is a dead name: the path that names it
  never opens. An account that names one is frozen.
- **The ID of an account** is a dead name too: an account's witness
  starts with the controller it names next, 33 bytes, or with the empty
  push that closes it, and never with a caller reference. An account
  that names itself or another account is frozen.
- **A policy's own ID** in a slot makes the policy its own caller there.
  Beside the account that names it, the policy receives the reference to
  the account and not one to itself, so that path is closed. Spent
  without the account, it receives one to itself, and the path is open
  to anybody. Where the path changes the policy, as a recovery path
  does, anybody then takes the policy and the account behind it.

A wrong name is the mistake of whoever holds the authority to write it,
and they catch it by verifying the opening behind it.

Zero is the one name every script can rely on to be dead. No input
counts as an input of covenant zero, so zero names no controller, and a
slot that holds it never opens. An account never comes to name it: a
next controller that reads as false is refused, unless it is the empty
push, which closes the account. A policy may use zero for a slot that
names nobody, as the recovery policy does for a recovery slot that never
opens.

Scripts carry no other rule against a developer's mistake. The libraries
refuse some mistakes before anything is signed:
`Live<Account>::next_account` refuses zero and the account's own ID,
`AddressExt::try_new` refuses account ID zero, and a spend refuses an
account that comes back naming itself, a changed policy that names the
account, and an output to a script the engine's `is_unspendable` names,
to the address of account ID zero, or to the address of an account the
spend closes. What a name leads to outside the spend no library knows:
whoever writes an ID that no output carries into an account freezes the
account for good. A controller that can approve a close (`Spend::close`)
can end the account the same way, and that is the point of closing.

## Building one with the devkit

A controller's crate depends on `kaa-core-account` and
[kaa-core-devkit](../../devkit/README.md), and ships its own
app compiled: the artifact the Argent compiler writes for its sources,
checked in beside them. The scripts in it are what every output of the
controller is locked to, so they are the same bytes wherever the crate
is built, and nothing is compiled when the library runs.

An actor is named `<app in snake case>::<Actor>` (`Controller::ACTOR`), and `Controller::app` gives the app the crate ships.

| To | Use |
| --- | --- |
| Describe the controller | Implement `Controller` for what it holds: its actor, its compiled app (`ARTIFACT`, the artifact the crate checks in), and how its state is written for the Argent runtime. `check` refuses a state its library must never open or install. It then has `script_public_key`, `genesis`, `verify_genesis`, `signature_script` and `signature_script_after_caller_ref`, and its output is a `Live` of kaa-core-devkit, with `check` and `successor`. |
| Refuse for a reason of its own | An error type of the crate, which `Error::controller` of kaa-core-devkit takes. The devkit carries it as `Error::Controller`, and `Error::controller_ref` gives it back to a caller as the crate's type. |
| Open and verify it | `Controller::genesis` and `Controller::verify_genesis` |
| Sign, as a sigscheme | Implement `SigScheme`: the entry its witness calls, `authorize` unless it says otherwise, its `message` from the engine's signing hash, how its key signs it (`sign`), the `arguments` of its witness after the caller reference, which the spend puts first, and its own refusals in `check_spend`. `Spend::new` then gives a `Spend`, `TxContextExt::spend` lays it into a transaction, and `Spend::message` runs every check on that transaction before the key signs. |
| Stand on the path, as a policy | Implement `Policy`: a `Call` type for the ways through its script, and for each the `entry`, its `arguments` after the caller reference, the `next_state`, the controller it `asks` and whether it `answers_change`, and the controllers a state `names`. `Live::call` then gives a `PolicyCall` for a spend's path: it checks the live output and the state it holds afterwards, encodes the witness and works out whether the policy is changed. |
| Ask and be asked | `CallerRef` of kaa-core-account: `CallerRef::new(index, changed)` and its `script`, and `Account::is_changed_by` for whether an operation changes an account. |
| Find a successor | `Coin::successor`: the one output bound to the coin's input under its covenant ID, at any index. |
| Build a transaction by hand | `TxContextExt::account` for the account and its successor, `TxContext::actor_input` and `actor_output` for the controller, with the reference to its caller as the first argument of its entry. `TxContextExt::unsigned` gives the transaction to sign, over the apps of its actors, `Live<Account>::check_continued` checks it before signing, and `TxContextExt::assemble` builds it. |
| Commit to the account's successor | `Live<Account>::successor_output` |
| Add coins and tokens | `AddressExt::check_coins` and `TxContextExt::coin`. `Transfer::check_all`, `Transfer::append`, and `Transfer::created` for the outputs to sign. |
| Run in the script engine | `TransactionExt::execute`, and `Spend::assemble_relayable` for the whole check |
| Measure, in a test or a benchmark | `Measurement` of kaa-testing |
| Build what the runtime refuses, in a test | `ArtifactExt::entry_signature_script` of kaa-core-devkit |
| Keep the shipped app what the compiler writes for the sources, in a test | `assert_generated_current` of kaa-testing |

## Testing one

The tests of this crate use an open controller,
[`contracts/open.ag`](../../../testing/contracts/open.ag) of
kaa-testing, which checks nothing. Whatever holds with it is the
framework's. Everything else is the controller's, and needs tests of its
own:

- **Tamper tests.** Take a validly signed transaction and change one
  thing: an amount, a payee, an added input or output, the account's
  successor, a token output sent to somebody else, a token input
  appended. The controller's script refuses each.
- **Replay tests.** The same signature on the controller's next state, on
  another controller with the same key, and beside another account that
  names the same controller.
- **Caller reference tests.** A reference that names another input, and
  one that says the opposite of what its caller does: the caller refuses
  each. For a policy, each path with every caller reference it answers,
  beside its caller and without it.
- **Rule tests.** For each `require` of the script, a transaction that
  breaks that rule and nothing else, signed as the script expects where
  it checks a signature. The script refuses each.

## Checklist

- [ ] Every entry of a sigscheme authenticates every input and output it
      does not prove harmless, the account's successor and every token
      output included.
- [ ] The signed message fixes the account and the controller.
- [ ] Every entry takes the reference to its caller as its first
      argument, and says which callers it answers.
- [ ] A policy asks the controller it names with the reference to
      itself, as changed when the policy or its caller is changed.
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
- [ ] Tamper, replay, caller reference and rule tests exist and pass.
