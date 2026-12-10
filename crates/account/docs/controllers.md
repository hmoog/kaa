# Writing a controller

A controller is what an account or a policy names, and its script
decides whether a spend is fine ([root
README](../../../README.md#the-controller-decides)). It is a sigscheme,
which checks a signature, or a policy, which names other controllers.
Anyone can write one, and the account and the address do not change for
it. This document is the interface between the framework and a
controller: what a controller may rely on, what it owes, what it
decides, and how to build and test one with this crate.

The examples are [kaa-sigscheme-ots](../../sigscheme-ots/README.md),
[kaa-sigscheme-schnorr](../../sigscheme-schnorr/README.md),
[kaa-sigscheme-schnorr-masked](../../sigscheme-schnorr-masked/README.md),
[kaa-policy-recovery](../../policy-recovery/README.md) and
[kaa-policy-closed](../../policy-closed/README.md). No library among
them depends on another: only their tests combine them.

## What a controller may rely on

The account and the address script enforce these in every transaction,
whatever the controller is. [security.md](security.md#what-the-scripts-establish)
lists the tests.

1. **Nothing of the account moves without the account, and the account
   moves only with its controller right after it.** A coin is spent only
   in a transaction that spends its account, and so is a token the
   account owns. The account is spent only with the output it names at
   the input right after it, wherever the account stands.
2. **The account stands right before the controller it names.** A
   controller the account names directly stands at the input right after
   the account. A policy reads the input right before it as the account
   it serves. Other accounts may be in the transaction, each right before
   its own controller.
3. **The one output bound to the account's input is its next state.**
   The account comes back as exactly one output, bound to its input under
   the account ID, with its script and its value, at any output. Only the
   controller ID inside it can differ. A script finds it with
   `OpAuthOutputIdx(input, 0)`: the engine gives an input only the
   outputs bound to it under the covenant ID it carries, and the
   compiler's rule for `emits next` makes the successor the only one. A
   controller that authenticates the script of that output has
   authenticated which controller the account names next.
4. **The account's script is one for all.** Only the controller ID
   inside it varies, so anyone computes the script an account holds for
   any controller ID (`Account::script`).

## What a controller owes

### 1. It authenticates everything the transaction does with what the account holds

The controller's presence releases every coin and every token of the
account. Presence is not authorization. A controller that checks a
signature over "pay 5 KAS to Bob" and nothing else lets anybody add
another coin of the account as an input and an output to themselves.

There are two sound ways:

- **Sign the whole transaction:** every input and every output, the
  account's successor included. This is complete without knowing what a
  coin or a token is. Every sigscheme of this repository does it.
- **Sign a part, and prove the rest harmless:** sign a leading part of
  the inputs and outputs, and require that every input outside it is
  locked by a plain key. A key-locked input has no script logic, so it
  cannot be a coin or a token of the account. This lets a sponsor add a
  fee without a new signature.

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
  names an ID that no output carries, and is stuck for good.
- An entry that returns two makes two controllers under one ID.
- An entry that returns a successor with another script hands the
  account to that script.

In Argent this is `emits next: YourActor` on every entry, in an app that
holds that one actor. The compiler then requires that the input
authorizes exactly one output, and takes that output as `next`, wherever
it stands. A controller adds no rule about its successor's place.

### 3. Its lineage starts as one output

"This controller runs this script" is a statement about its whole
history. It is true if the lineage started with exactly one output of
the script and every entry returns one successor of it. Nothing on chain
checks the start. Whoever writes a controller's ID into an account or a
policy verifies its opening first, with `Controller::verify_genesis`,
which rests on `verify_singleton_genesis`.

### 4. Its tags, signatures and keys are its own

Controllers of several crates meet in one transaction, and their wallets
sit side by side. Three rules keep what one crate hashes, signs or
derives from serving another crate or another controller.

- **Tags.** Each hash a crate tags has a tag of its own: one private
  byte, distinct from every other tag of the crate. It has exactly one
  function in the crate's Rust library and, if a script computes it, one
  Argent function in an importable file. The crate's own script may write
  the hash out with its tag. Another crate never spells the tag: it calls
  the Rust function or imports the Argent one. A format that changes gets
  a new byte, and a byte that is retired is never used again.
- **Signatures.** Every signed message binds the controller that
  verifies it, by holding that controller's covenant ID or by being the
  engine's signing hash of that controller's own input. A signature for
  one controller then opens no other, also not one with the same key. A
  policy checks no signature, so this falls to the sigscheme it names.
- **Keys.** A key derived from a wallet's secret is derived under a
  readable domain that holds the crate's full name and the version of
  its format, such as `kaa-sigscheme-ots/v1/wallet/slot`. Then no two
  crates derive the same key from one secret.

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

## Policies

A policy does what an account does, one level down: it names other
controllers and asks for one of them among the inputs. A `cov_id` in its
state and `require(spend.co_spent());` are all it takes. It checks no
signature. A transaction carries only the policies on its path, so a
recovery path costs a payment nothing ([root
README](../../../README.md#policies-compose)).

What to get right:

- **Presence is still not authorization.** A policy authorizes nothing
  by itself. Rule 1 falls to what it names, which must authenticate the
  whole transaction, the policy's own successor included.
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
  in front of the account. A script that
  finds its successor by its binding, and fixes no place of its own,
  serves in every one of these places.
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
account never comes to name zero. Where a script asks for a name at any
input, with `co_spent()`, zero is a dead name like any other: no input
counts as an input of covenant zero, and the path that names it never
opens.

Scripts carry no other rule against a developer's mistake. The libraries
refuse, before anything is signed, every mistake they can detect from
what they are handed: `Account::next` refuses zero and the account's own
ID, `Kit::address_script` refuses account ID zero, and the spend builder
refuses an account that comes back naming an account of the spend and a
changed policy that names one. What a name leads to outside the spend no
library knows. That includes the closed policy: whoever writes its ID
into an account closes the account for good.

## Emitting further outputs

Every controller of this repository emits one output per entry. A
controller may want an entry that emits further outputs from its input.

- **The successor comes first.** A script that reads another input's
  successor, as the recovery policy's spend path does, reads
  `OpAuthOutputIdx(input, 0)`: the first output, in the order of the
  outputs, bound to that input under its covenant ID. So the successor
  stands before every further output of its own covenant that its input
  authorizes.
- **What Argent supports.** An entry may declare several outputs of its
  own covenant in `emits`, singly or as one range such as
  `KCC20[1..=3]`. The compiler lays them over the outputs the input
  authorizes in the order of the outputs: those declared before the range
  from the first on, the range next, those after it from the last back.
  It asks for exactly as many outputs as are declared, or, with a range,
  for a count within its bounds (`current_output_prelude` in
  `upstream/argent/src/compiler/codegen/sil/body.rs`). The KCC-20
  reference's `transfer` is such an entry. A controller that declares its
  successor first gets it at authorized output 0.
- **Further outputs under its own ID are its lineage.** Then "an input
  with this ID" means one of several outputs, and an account that names
  the ID follows any of them. The library refuses a lineage of more than
  one output (`Coin::continued_at`), so such a controller needs its own
  reading of its successors. Outputs that start a covenant of their own,
  bound to the input under a new ID, are not its lineage: the engine does
  not count them for that input, so they never take place 0. Neither does
  an ordinary output.

## Building one with this crate

A controller's crate depends on `kaa-account` and compiles its own app.

```rust
let framework = Framework::compile(build_dir)?;                // the account and the address
let mine = argent::build_file("contracts/mine.ag", build_dir)?; // the controller's own app
let kit = framework.kit(&[&mine])?;                            // one builder over all three
```

An actor in a kit is named `<app in snake case>::<Actor>`.

| To | Use |
| --- | --- |
| Describe the controller | Implement `Controller`: its state, its actor, and how its state is written for the Argent runtime. It then has `script`, `genesis`, `verify_genesis`, `check`, `check_named_by` and `successor`. `check_state` refuses a state its library must never open or install. |
| Open and verify it | `Controller::genesis`, which uses `Kit::launch`, and `Controller::verify_genesis` |
| Sign, as a sigscheme | Implement `SigScheme`: the entry its witness calls, its `message` from the engine's signing hash, the `arguments` of its witness, and its own refusals in `check_spend`. `Account::spend` then gives a `Spend`, and every check runs before a signing hash leaves it. Implement `Signer` as well if the caller holds the key. |
| Stand on the path, as a policy | Hand out a `Policy`: its output, its witness, the script of its successor, and `holds_input_before`, `asks_for` and `names` as far as the crate knows them. |
| Find a successor | `Coin::continued`: the one output bound to an input under its covenant ID, at any index. |
| Build a transaction by hand | `Account::begin` or `Account::enter` for the account and its successor, `TxContext::actor_input` and `actor_output` for the controller, and `Account::check_paired` on the result before signing. |
| Commit to the account's successor | `Account::created` |
| Add coins and tokens | `Kit::check_coins` and `Kit::address_input`. `Transfer::check_all`, `Transfer::append_inputs`, `Transfer::append_outputs`, and `Transfer::created` for the outputs to sign. |
| Run and measure | `vm::execute`, `vm::Measurement` |
| Build what the runtime refuses, in a test | `framework::entry_witness` |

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

- [ ] Every entry authenticates every input and output it does not prove
      harmless, the account's successor and every token output included.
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
      policy, so is the opening of every controller it names, and each of
      those authenticates the whole transaction.
- [ ] Tamper, replay and necessity tests exist and pass.
