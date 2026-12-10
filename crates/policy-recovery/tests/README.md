# Tests

81 tests in eight files. Every transaction in them runs in Rusty Kaspa's
script engine with covenant rules on. That is local execution, not
acceptance by a node. Every key and coin is a public test value.

The library of this package holds no signature scheme and knows no
sigscheme and no other policy. The tests come in two kinds, and two
files mix them. Where a slot is closed, the tests name a closed policy
of [`kaa-policy-closed`](../../policy-closed/README.md), a
dev-dependency.

- **With a fixture in the slots**: `paths.rs`, `chain.rs`,
  `generated.rs`, and `necessity.rs` but for one test. Both slots of
  every recovery policy hold a fixture that checks nothing, so
  anybody can build every transaction. Whatever still holds is enforced
  by the recovery policy's script alone.
- **With a real signature scheme in the slots**: `signed_paths.rs` and
  `signed_chain.rs`. They take
  [`kaa-sigscheme-ots`](../../sigscheme-ots/README.md) as a
  dev-dependency: the one-time-signature sigscheme, which
  signs the whole transaction. The library itself knows no
  sigscheme. These two files are where the two libraries
  meet, each through its own kit, and they show what the two scripts
  enforce together.
- **Both, test by test**: `pairing.rs` lays out the inputs of payments
  and repairs in every order, and `relative.rs` runs copies of the
  scripts of a design that was not shipped. The test of `necessity.rs`
  about the condition around the rule for the input before the
  controller signs with key chains as well.

```sh
cargo test                               # everything
cargo test --test necessity              # one file
cargo test --test chain -- --nocapture   # prints the sizes it measures, with the fixture
cargo test --test signed_chain -- --nocapture   # prints the sizes with a key chain at every level
KAA_UPDATE_GENERATED=1 cargo test --test generated   # rewrites contracts/generated/
```

| File | Tests | What it shows |
| --- | ---: | --- |
| [`paths.rs`](paths.rs) | 22 | The two paths of one recovery policy, and slots closed by the closed policy. A controller is opened as one output that holds two names, and the opening of a closed policy is no opening of one. The spend path opens only beside the output named for spending, wherever that output stands, and returns the account and the controller as they were: the account does not move, neither name changes, and the controller's value stays. The recovery path opens only beside the output named for recovery and replaces both names with the two in its witness. Zero, or a name that no output carries, closes the path that names it: a path that names zero opens for nothing. It needs neither the account nor the spend controller in the transaction. It may also move the account to another controller, and it also spends what the account holds. A payment and a recovery spend the same controller output. On either path the controller comes back as one output of its own script. A path that names a closed policy is closed. Last, what the script does not refuse: a recovery that installs the controller's own ID in a slot, which opens that path to anybody, a recovery that installs the account's ID as the spend name, which opens the account to anybody, and one output in both slots. Where the library refuses such names (zero, the controller's own ID, one output in both slots), the test asserts the refusal first and builds the transaction past the library, with `open_recoverable_unchecked` of `common/mod.rs` for an opening. |
| [`chain.rs`](chain.rs) | 9 | A recovery controller that is itself a recovery policy. Three levels, the last naming a closed policy. The second level repairs the first, with two controllers of this script in one transaction. A level is opened only by the controller below it, and that one only beside the output it names. The last level repairs every level above it in one transaction. A lower level is repaired without the account. Nothing repairs the last level. A controller stands at any input and its successor at any output: every order of the outputs of a repair passes. Beside a controller on its spend path, the input right before it comes back with the script it had, whatever stands there, and an ordinary coin there authorizes no output and is refused. The account stands right before the level that is repaired, not before the lower level, so a repair through a lower level of this script moves the account in the same transaction. The last test prints what the controller costs. |
| [`necessity.rs`](necessity.rs) | 8 | Each of the five `require`s of `contracts/policy.ag`, removed in a compiled copy: the transaction the shipped script refuses and the copy accepts. The table at the top of the file lists rule, test and what gets through. One test counts the `require`s of the source against the cuts. Two more say what the rule about the input before the controller rests on: without the condition around it, a copy that refuses input 0 needs one more covenant input in a repair through a lower level, and a decoy with the account's script at the account's index does not meet it, because it reads the account's successor by its binding. One more puts the controller's successor at another output: a spend and a recovery pass, every other rule follows the successor there, and no transaction was found in which anybody gains; the file records what was tried. |
| [`generated.rs`](generated.rs) | 3 | The checked-in Silverscript of the script is current, the app holds one actor with the expected entries, and the script has the recorded size. The closed policy's are checked in kaa-policy-closed. |
| [`signed_paths.rs`](signed_paths.rs) | 19 | The two paths with a key chain in each slot. A payment runs three scripts beside the coin, and one of them checks a signature. Without the controller that signs the account is not spent, and another key chain does not open the spend path. The key chain that spends cannot move the account (the signing library refuses to sign that move as well), cannot change the two names or take the controller's value, cannot give the controller a second successor or none, and does not open the recovery path, although its key signs each of those transactions exactly. A payment passes in each of the 120 orders of its five outputs, and the library finds every successor where it stands. A signature for one account is not good for another behind the same key chain. The two libraries meet over the same scripts. A second key chain named for recovery repairs a stopped account, and it is a master key. A payment signed before a repair spends the same outputs as the repair. An account that names a key chain directly moves behind a recovery policy. Last, what the two libraries check: a policy is made only of a controller that is what it says, and of no repair that installs zero, one output in both slots or the controller's own ID; a policy that comes back naming an account of the spend is refused; two policies that ask for each other are refused; the signing journal runs the whole path before it binds a key, after the library has refused the policies that ask for a key chain the spend does not hold; a payment repairs nothing on the side, because the journal signs for a policy that comes back changed only when the spend says that it is a repair, and for a controller of another account only when the caller names that account as well; and the journal assembles a repair like a payment. |
| [`signed_chain.rs`](signed_chain.rs) | 6 | Three levels with a key chain at every level, the last naming a closed policy. The second level repairs the first under one signature. A level is opened only by the controller below it, and that one only by its own key chain. The last level repairs every level above it in one transaction. A lower level is repaired without the account, in a transaction built by hand. What the key chain of each level does in one transaction: it repairs every level above its own and moves the account, and reaches no level of its own or below. The last test prints what a repair costs. |
| [`pairing.rs`](pairing.rs) | 7 | The account and the controller it names stand together. The inputs of a payment, of a repair by the second level and of a repair by the third, in every order, each with the outputs in each rotation forwards and backwards: the inputs that refuse are exactly those the account's rule and the spend path's rule name. In a payment the key chain that spends never moves the account. In a repair through a lower level the account moves in the same orders in which it stays. A level on its spend path keeps itself wherever it stands. One key chain named for spending by two controllers spends from both accounts in one transaction, and one named for recovery by a second controller moves the second account in a payment of the first. The signing library builds either only when the caller names both accounts. Last, what the signing library asks of a further account named beside the spend's own. |
| [`relative.rs`](relative.rs) | 7 | The design this one replaced, in compiled copies: the account asks for its controller anywhere and the spend path holds input 0. The key chain that spends moves the account away from its recovery controller, and an index of the account in the spend path's witness does not close it. The shipped scripts refuse the same moves, the libraries refuse each layout before anything is signed, and the shipped account beside the old spend path does not. Also for the rejected design: one signature moves two accounts that name the same controller, an account that names its own ID is open to anybody, and one that comes to name zero is frozen. |

`generated.rs` runs no transaction. It compares files, sizes and
sources.

Two test names stand in both `chain.rs` and `signed_chain.rs`:
`the_last_level_repairs_every_level_above_it_in_one_transaction` and
`a_lower_level_is_repaired_without_the_account`. A document that cites
one gives the file.

## What was measured

### With the fixture in the slots

`what_the_controller_costs` in `chain.rs` prints these and fails if one
of them changes. Transaction bytes are the estimated serialized size.
Every spend controller and every recovery controller in them is the
fixture, whose witness is 76 bytes, so the totals say nothing about an
account behind a controller that verifies a signature. No mass is
given: a transaction built by hand commits no compute budget.

| What | Bytes |
| --- | ---: |
| Script of the recovery policy | 237 |
| Witness of the recovery policy on its spend path | 244 |
| Witness of the recovery policy on its recovery path | 310 |
| A payment of one coin through the controller, 4 inputs | 1195 |
| The same payment by an account that names the fixture directly, 3 inputs | 810 |
| A recovery beside the fixture, without the account, 3 inputs | 934 |
| The second level repairs the first, beside the account, 5 inputs | 1647 |
| The third level repairs the second and the first, beside the account, 6 inputs | 2098 |
| The third level repairs the second, without the account, 4 inputs | 1319 |

The controller adds 385 bytes to a payment, and one more level adds 451
bytes to a repair.

### With a key chain in the slots

`what_a_repair_costs` in `signed_chain.rs` prints these with
`--nocapture` and asserts the four byte counts. A signature is the same
size whatever it signs, so they are fixed. The script units differ from
one signature to the next and are not asserted. The signing library
assembles each of the four transactions.

| Transaction | Inputs | Outputs | Bytes | Script units of each input, in order |
| --- | ---: | ---: | ---: | --- |
| A payment of one coin by an account that names the key chain directly | 3 | 4 | 9,544 | `[1545, 376462, 192]` |
| The same payment behind a recovery policy | 4 | 5 | 9,929 | `[1545, 718, 376483, 192]` |
| The second level repairs the first | 5 | 5 | 10,328 | `[632, 1557, 2006, 376670, 192]` |
| The third level repairs both above it | 6 | 6 | 10,779 | `[632, 1557, 2006, 2006, 376553, 192]` |

One level adds 385 bytes to a payment, as with the fixture. In the two
repairs the level that agrees stands at input 0 and the account at
input 1. The test also prints the three script sizes: 237 bytes for the
recovery policy, 109 for the closed policy and 6,533 for the
one-time-signature sigscheme. The units of the controller that signs
change with the signature. `cargo run --example chain` prints the same byte counts with
other units, and with the fee and the relay fee floor of each
transaction: see [`examples/`](../examples/README.md).

## Fixtures

[`contracts/open.ag`](contracts/open.ag) is a controller that checks
nothing. Anybody can spend an output of it. The tests with the
fixture name such an output wherever a recovery policy takes a
spend controller or a recovery controller, to show what each path does
once the output it names is among the inputs. They show nothing about
any signature scheme and nothing about any recovery scheme.

**Never name an output of `open.ag` in a real account, and never in a
slot of a real recovery policy.** Whoever does gives the account
to anybody.

[`common/mod.rs`](common/mod.rs) holds the rest: the compiled framework,
the recovery policy, the closed policy and the fixture, funding coins,
the openings (`open_recoverable`, `open_placeholder` for a closed
policy, `open_account_naming`, and
`open_recoverable_unchecked`, which opens a controller past the
library's checks of its names, to show what the script does with it),
deposits, and `Scene`, an account behind one recovery policy
with a coin of 10 KAS. `Layout` and `raw` build transactions by hand,
with the witnesses the library hands out and without the Argent
runtime, so that a test can build what a wallet would not.

The account, each recovery policy, each closed policy and each
fixture output hold 2 KAS (`RESERVE`), and a transaction leaves
5,000,000 sompi unspent (`FEE`). The script engine does not look at
fees. A transaction built by hand commits no compute budget, and every
input runs with no limit on script units. So the tests with the fixture
say nothing about fees, mass or budgets.

[`keys/mod.rs`](keys/mod.rs) is shared by the files that sign. It
holds what `common/mod.rs` cannot, because it needs the dev-dependency:

- `Kits`: one kit of each library over the same apps, the framework's
  two, the recovery policy, the closed policy and the
  one-time-signature sigscheme.
- `Chain` and `Keys`: a chain of three one-time keys from fixed public
  seeds, and the one-time-signature sigscheme that holds its guard,
  opened and verified. A test calls that pair a key chain.
- `agreeing` and `repaired`: a recovery policy handed out as a `Policy` on its
  spend path and on its recovery path, made by `Recoverable::spend_policy`
  and `Recoverable::recovery_policy`.
- `Keys::plan` and `Keys::signed`: a transaction of an account with a
  path of policies, signed by the next key and assembled by the signing
  library. That library runs every input when it assembles, so this is
  for a transaction that passes. `Keys::plan` marks the plan as a
  repair whenever a policy comes back changed. The signing library
  refuses a changed policy otherwise, and most tests ask what the scripts
  do, not what that library refuses. The tests that ask the library
  write the mark out themselves.
- `Keys::signed_unrun`: the same transaction built by hand with nothing
  run, for a transaction that an input refuses. It checks that the
  signature is over exactly the transaction it built. It signs the
  message of `unchecked`, made without the signing library's checks, so
  that it also signs a plan that library refuses, and a test can show
  that a script refuses it as well.
- `Keys::built_with`: the same transaction built by hand with a given
  signature in the witness, whatever that signature was made for. A
  test uses it to try a signature made for another transaction.
- `Keys::sign_exactly`: signs whatever a test made of a transaction, as
  a careless or coerced holder of the key chain might, for the account
  at the input the test names.

The keys of `keys/mod.rs` are held in memory. Only three tests of
`signed_paths.rs` sign through a signing journal, which they create in
a temporary directory from a public test master:
`the_journal_runs_the_whole_path_before_it_binds_a_key`,
`a_payment_repairs_nothing_on_the_side` and
`the_journal_assembles_a_repair_like_a_payment`. In the
files that sign, a one-time-signature sigscheme holds 2 KAS like the
account and the recovery policies, and the fee is the same
5,000,000 sompi.

## How a refusal is checked

A test that expects a refusal names the inputs whose scripts must
refuse. `assert_refused_by` runs every input of the transaction. Each
named input must be rejected by its own script: a failed `require`, or
a read of an input or an output the transaction does not have. Every
other input must pass. A transaction that fails for an unrelated reason
therefore fails the test, and a rule that is enforced by another script
than the test says does too.

Before that, the helper checks that the covenant bindings of the
transaction are well formed. A transaction that fails there runs no
script at all, and its failure would say nothing about any script.

Most refused transactions are a layout that passes elsewhere in the
same file, with one thing changed.

The two files that sign check a refusal the same way. A refused
transaction there is built by hand, input for input what the signing
library would build, so that the test can name the input that refuses.
The signing library refuses such a plan before it signs, where a policy
says what it asks for. Where a policy does not say so, the library runs
every input when it assembles and hands out no transaction that an
input refuses
(`another_key_chain_does_not_open_the_spend_path` in `signed_paths.rs`).

`necessity.rs` goes one step further. Each case lays out the same
transaction against the shipped script, which must refuse it at the
controller's input and nowhere else, and against a copy with one rule
cut out, which must accept every input of it. A cut fails loudly if its
text does not stand in the source exactly as often as stated, and if
the generated Silverscript of the copy is anything but the shipped one
without the one line the rule compiles to. A copy is another script, so
each case opens its own outputs.

## What these tests do not show

- Acceptance by a node. No node, no mempool and no relay is exercised.
  The tests with the fixture compute no fee floor and no mass. In the
  two files that sign, the signing library commits compute budgets and
  the storage mass for a transaction it assembles, and its journal
  checks the mass limits and the default relay fee floor before it
  binds a key (the three journal tests of `signed_paths.rs`). That is
  the library's own arithmetic, not a node's.
- Anything about the signature scheme itself. The two files that sign
  take kaa-sigscheme-ots as it is. Its own tests and documents say
  what is established about it. No other scheme is tested in a slot.
- That only one of a payment and a recovery confirms. Each passes the
  script engine, and both spend the controller's one output. That an
  output is spent once is the rule of the UTXO set.
- That the place of a successor guards nothing. `necessity.rs` lists
  the transactions that were tried with the controller's successor at
  another output. That is not a proof.
- A repair without the account that a journal runs before it binds a
  key. `a_lower_level_is_repaired_without_the_account` in
  `signed_chain.rs` builds that repair by hand and signs it with a key
  held in memory.
- A lower level that pays out what the account holds, or moves the
  account, with a real key chain. `chain.rs` shows both with the
  fixture.
- Any check of which policies a repair may change beyond the way from a
  named account, or of what a new name leads to outside the spend.
  Marked as a repair and with the other account named, a plan is signed
  with a changed policy of that account
  (`a_payment_repairs_nothing_on_the_side` in `signed_paths.rs`), and a
  repair that installs the account's own ID gets its policy from
  `recovery_policy`
  (`a_recovery_that_installs_the_accounts_id_opens_the_account_to_anybody`
  in `paths.rs`). The spend builder refuses it only when that account
  is in the spend
  (`a_repair_that_names_an_account_of_the_spend_is_refused` in
  `signed_paths.rs`).
- Tokens, more than three levels, a recovery policy in a spend
  slot, and several accounts that name one recovery policy.

## Build time

The first build compiles Rusty Kaspa's script engine and takes several
minutes. The four files with the fixture run in seconds. `necessity.rs`
compiles a copy of the contracts for each rule it removes. The two
files that sign take longer.
