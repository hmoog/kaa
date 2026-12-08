# Tests

64 tests in six files. Every transaction in them runs in Rusty Kaspa's
script engine with covenant rules on. That is local execution, not
acceptance by a node. Every key and coin is a public test value.

The library of this package holds no signature scheme and knows no
endpoint that checks one. The tests come in two kinds.

- **With a fixture in the slots**: `paths.rs`, `chain.rs`,
  `necessity.rs` and `generated.rs`. Both slots of every recoverable
  controller hold a fixture that checks nothing, so anybody can build
  every transaction. Whatever still holds is enforced by the recoverable
  controller's script alone.
- **With a real signature scheme in the slots**: `signed_paths.rs` and
  `signed_chain.rs`. They take
  [`kaa-controller-ots`](../../ots/README.md) as a
  dev-dependency: a one-time-signature controller, an endpoint that
  signs the whole transaction. The library itself knows no endpoint
  that checks a signature. These two files are where the two libraries
  meet, each through its own kit, and they show what the two scripts
  enforce together.

```sh
cargo test                               # everything
cargo test --test necessity              # one file
cargo test --test chain -- --nocapture   # prints the sizes it measures, with the fixture
cargo test --test signed_chain -- --nocapture   # prints the sizes with a key chain at every level
KAA_UPDATE_GENERATED=1 cargo test --test generated   # rewrites contracts/generated/
```

| File | Tests | What it shows |
| --- | ---: | --- |
| [`paths.rs`](paths.rs) | 23 | The two paths of one recoverable controller, and the placeholder. A controller is opened as one output that holds two names. The spend path opens only beside the output named for spending, wherever that output stands, and returns the account and the controller as they were: the account does not move, neither name changes, and the controller's value stays. The recovery path opens only beside the output named for recovery and replaces both names with the two in its witness, never with zero: a path that names zero opens for nothing. It needs neither the account nor the spend controller in the transaction. It may also move the account to another controller, and it also spends what the account holds. A payment and a recovery spend the same controller output. On either path the controller comes back as one output of its own script. The placeholder refuses to be spent, so a path that names it is closed. Last, what the script does not refuse: a recovery that installs the controller's own ID in a slot, which opens that path to anybody, a recovery that installs the account's ID as the spend name, which opens the account to anybody, and one output in both slots. |
| [`chain.rs`](chain.rs) | 9 | A recovery controller that is itself a recoverable controller. Three levels, the last naming the placeholder. The second level repairs the first, with two controllers of this script in one transaction. A level is opened only by the controller below it, and that one only beside the output it names. The last level repairs every level above it in one transaction. A lower level is repaired without the account. Nothing repairs the last level. A controller stands at any input and its successor at the output of the same index. Beside a controller on its spend path, input 0 comes back with the script it had, whatever stands there. So a repair through a lower level of this script does not move the account in the same transaction, and does in two. The last test prints what the controller costs. |
| [`necessity.rs`](necessity.rs) | 7 | Each of the nine `require`s of `contracts/recoverable.ag`, removed in a compiled copy: the transaction the shipped script refuses and the copy accepts. The table at the top of the file lists rule, test and what gets through. For the index rule no transaction was found in which anybody gains, and the file records what was tried. The zero rules stop zero and no other name that nothing carries, and the file shows that too. One test counts the `require`s of the source against the cuts. |
| [`generated.rs`](generated.rs) | 3 | The checked-in Silverscript of the two scripts is current, each app holds one actor with the expected entries, and the scripts have the recorded sizes. |
| [`signed_paths.rs`](signed_paths.rs) | 17 | The two paths with a key chain in each slot. A payment runs three scripts beside the asset, and one of them checks a signature. Without the controller that signs the account is not spent, and another key chain does not open the spend path. The key chain that spends cannot move the account, cannot change the two names or take the controller's value, cannot put the controller's successor elsewhere and does not open the recovery path, although its key signs each of those transactions exactly. A signature for one account is not good for another behind the same key chain. The two libraries meet over the same scripts. A second key chain named for recovery repairs a stopped account, and it is a master key. A payment signed before a repair spends the same outputs as the repair. An account that names a key chain directly moves behind a recoverable controller. Last, what the two libraries check: a step is made only of a controller that is what it says and of names that could be two controllers, the signing journal runs the whole path before it binds a key, a payment repairs nothing on the side, because the journal signs for a step that comes back changed only when the spend says that it is a repair, and the journal assembles a repair like a payment. |
| [`signed_chain.rs`](signed_chain.rs) | 5 | Three levels with a key chain at every level, the last naming the placeholder. The second level repairs the first under one signature. A level is opened only by the controller below it, and that one only by its own key chain. The last level repairs every level above it in one transaction. A lower level is repaired without the account, in a transaction built by hand. The last test prints what a repair costs. |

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
| Script of the recoverable controller | 257 |
| Script of the placeholder | 109 |
| Witness of the recoverable controller on its spend path | 265 |
| Witness of the recoverable controller on its recovery path | 331 |
| A payment of one asset through the controller, 4 inputs | 1224 |
| The same payment by an account that names the fixture directly, 3 inputs | 818 |
| A recovery beside the fixture, without the account, 3 inputs | 955 |
| The second level repairs the first, beside the account, 5 inputs | 1697 |
| The third level repairs the second and the first, beside the account, 6 inputs | 2169 |
| The third level repairs the second, without the account, 4 inputs | 1361 |

The controller adds 406 bytes to a payment, and one more level adds 472
bytes to a repair.

### With a key chain in the slots

`what_a_repair_costs` in `signed_chain.rs` prints these with
`--nocapture` and asserts the four byte counts. A signature is the same
size whatever it signs, so they are fixed. The script units differ from
one signature to the next and are not asserted. The signing library
assembles each of the four transactions.

| Transaction | Inputs | Outputs | Bytes | Script units of each input, in order |
| --- | ---: | ---: | ---: | --- |
| A payment of one asset by an account that names the key chain directly | 3 | 4 | 10,524 | `[1594, 192291, 192]` |
| The same payment behind a recoverable controller | 4 | 5 | 10,930 | `[1594, 758, 195850, 192]` |
| The second level repairs the first | 5 | 5 | 11,350 | `[1594, 2356, 758, 197093, 192]` |
| The third level repairs both above it | 6 | 6 | 11,822 | `[1594, 2356, 2356, 758, 201845, 192]` |

One level adds 406 bytes to a payment, as with the fixture. The test
also prints the three script sizes: 257 bytes for the recoverable
controller, 109 for the placeholder and 7,604 for the one-time-signature
controller. The units of the controller that signs change with the
signature. `cargo run --example chain` prints the same byte counts with
other units, and with the fee and the relay fee floor of each
transaction: see [`examples/`](../examples/README.md).

## Fixtures

[`contracts/open.ag`](contracts/open.ag) is a controller that checks
nothing. Anybody can spend an output of it. The four files with the
fixture name such an output wherever a recoverable controller takes a
spend controller or a recovery controller, to show what each path does
once the output it names is among the inputs. They show nothing about
any signature scheme and nothing about any recovery scheme.

**Never name an output of `open.ag` in a real account, and never in a
slot of a real recoverable controller.** Whoever does gives the account
to anybody.

[`common/mod.rs`](common/mod.rs) holds the rest: the compiled framework,
the two scripts and the fixture, funding coins, the openings
(`open_recoverable`, `open_placeholder`, `open_account_naming`),
deposits, and `Scene`, an account behind one recoverable controller
with an asset of 10 KAS. `Layout` and `raw` build transactions by hand,
with the witnesses the library hands out and without the Argent
runtime, so that a test can build what a wallet would not.

The account, each recoverable controller, each placeholder and each
fixture output hold 2 KAS (`RESERVE`), and a transaction leaves
5,000,000 sompi unspent (`FEE`). The script engine does not look at
fees. A transaction built by hand commits no compute budget, and every
input runs with no limit on script units. So the tests with the fixture
say nothing about fees, mass or budgets.

[`keys/mod.rs`](keys/mod.rs) is shared by the two files that sign. It
holds what `common/mod.rs` cannot, because it needs the dev-dependency:

- `Kits`: one kit of each library over the same apps, the framework's
  two, this package's two and the one-time-signature controller.
- `Chain` and `Keys`: a chain of three one-time keys from fixed public
  seeds, and the one-time-signature controller that holds its guard,
  opened and verified. A test calls that pair a key chain.
- `agreeing` and `repaired`: a recoverable controller as a step on its
  spend path and on its recovery path, made by `Recoverable::spend_step`
  and `Recoverable::recovery_step`.
- `Keys::plan` and `Keys::signed`: a transaction of an account with a
  path of steps, signed by the next key and assembled by the signing
  library. That library runs every input when it assembles, so this is
  for a transaction that passes. `Keys::plan` marks the plan as a
  repair whenever a step comes back changed. The signing library
  refuses a changed step otherwise, and most tests ask what the scripts
  do, not what that library refuses. The tests that ask the library
  write the mark out themselves.
- `Keys::signed_unrun`: the same transaction built by hand with nothing
  run, for a transaction that an input refuses. It checks that the
  signature is over exactly the transaction it built.
- `Keys::built_with`: the same transaction built by hand with a given
  signature in the witness, whatever that signature was made for. A
  test uses it to try a signature made for another transaction.
- `Keys::sign_exactly`: signs whatever a test made of a transaction, as
  a careless or coerced holder of the key chain might.

The keys of `keys/mod.rs` are held in memory. Only three tests of
`signed_paths.rs` sign through a signing journal, which they create in
a temporary directory from a public test master:
`the_journal_runs_the_whole_path_before_it_binds_a_key`,
`a_payment_repairs_nothing_on_the_side` and
`the_journal_assembles_a_repair_like_a_payment`. In the two
files that sign, a one-time-signature controller holds 2 KAS like the
account and the recoverable controllers, and the fee is the same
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
The signing library itself runs every input when it assembles and hands
out no transaction that an input refuses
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
  take kaa-controller-ots as it is. Its own tests and documents say
  what is established about it. No other scheme is tested in a slot.
- That only one of a payment and a recovery confirms. Each passes the
  script engine, and both spend the controller's one output. That an
  output is spent once is the rule of the UTXO set.
- That the index rule guards nothing but the layout. `necessity.rs`
  lists the transactions that were tried. That is not a proof.
- A repair without the account that a journal runs before it binds a
  key. `a_lower_level_is_repaired_without_the_account` in
  `signed_chain.rs` builds that repair by hand and signs it with a key
  held in memory.
- A lower level that pays out what the account holds, or moves the
  account, with a real key chain. `chain.rs` shows both with the
  fixture.
- Any check of which steps a repair may change, or of what a new name
  leads to. There is none. Marked as a repair, a plan is signed with a
  changed step that the account does not lead to
  (`a_payment_repairs_nothing_on_the_side` in `signed_paths.rs`), and a
  repair that installs the account's own ID gets its step
  (`a_recovery_that_installs_the_accounts_id_opens_the_account_to_anybody`
  in `paths.rs`).
- Tokens, more than three levels, a recoverable controller in a spend
  slot, and several accounts that name one recoverable controller.

## Build time

The first build compiles Rusty Kaspa's script engine and takes several
minutes. The four files with the fixture run in seconds. `necessity.rs`
compiles a copy of the contracts for each rule it removes. The two
files that sign take longer.
