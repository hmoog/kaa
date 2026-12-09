# The signing journal

A one-time key must sign once. The one-time-signature sigscheme's
script makes sure a key *opens the controller* once. Nothing on chain
can stop a signer from producing two signatures with one key before
either transaction confirms. Two signatures under one hash-based
one-time key can reveal enough to forge a third.

The journal in [`src/wallet.rs`](../src/wallet.rs) is the only thing that
prevents this. It is a local file, and everything it guarantees is local.
Read the limits below before relying on it for anything.

One file is one chain of one-time keys, and a chain stands behind one
one-time-signature sigscheme. The journal does not know which one that
is, whether an account names it directly, or what stands between an
account and it. It signs for whichever spend presents its next guard,
so give a chain's head to one one-time-signature sigscheme only.

The design is kaspa-ots-chain's signing journal (`chain-wallet` in that
project's CLI): one exclusively locked file, one preallocated record per
key, a keyed tag over every record, and a synced reservation before a
signature leaves the process. That journal lives in kaspa-ots-chain's
binary, not in its library, so it is reimplemented here to the same
design. Two
things differ. The record holds the exact signed message and points at
the stored plan, so an interrupted payment can be rebuilt. And
`Wallet::authorize` runs a spend in the script engine before it binds
the key.

## What it guarantees

On one local filesystem that honors file locks and durable writes, with
exactly one copy of the file:

- **One message per key.** A signature is returned only after a record
  binding its key to the exact 160-byte message has been written and
  synced to disk. A bound key never signs another message. Asking again
  for the same message returns the identical signature.
- **No unreserve.** No function frees a record. A key bound to a
  transaction that never confirms is used up.
- **No key for a spend that did not run.** `Wallet::authorize` checks
  the spend, signs in memory, and runs the complete transaction in the
  script engine under its committed budgets, the mass limits and the
  default relay fee floor. Only then is the key bound and the signature
  returned. A spend that fails any of that leaves the key free, and the
  signature made for it is dropped without leaving the process. This
  holds for every spend `authorize` takes: a payment, a move of the
  account to another controller, and a spend from behind policies, a
  repair with the account in it included. See
  [Spends behind policies, and repairs](#spends-behind-policies-and-repairs).
  It does not hold for `Wallet::sign`, which checks the spend as
  `authorize` does and runs nothing.
- **Chain order.** A key signs only after the key before it has signed.
- **Fail closed.** A record whose tag does not verify never signs again.
  A damaged header or guard table refuses to open.
- **Resumable.** The spend is stored beside the reservation. After a
  crash, `Wallet::pending` returns it, and authorizing it again returns
  the same signature.

## What it does not

> **Never restore an older copy of a journal file. Never run a second
> writable copy of one.** A copy taken before a signature has no memory
> of that signature and will sign a different message with the same key.
> A local file cannot detect either case.

- It does not solve filesystem rollback, virtual machine snapshots or
  synchronization between devices.
- **The master secret is stored unencrypted** and is not wiped from
  memory. Anyone who can read the file derives every key. On Unix the
  file is created with mode 0600. Encrypt and restrict access at the
  storage layer.
- It does not talk to a node. The engine runs on the UTXO entries the
  caller supplies, so the journal cannot know that an input exists or is
  unspent. A key bound to a transaction that never confirms is used up,
  and the chain stops there. There is no skip branch, here or in
  kaspa-ots-chain. So give it only inputs that are final: a deposit
  that is reorganized away, or double-spent by its sender, takes a
  signed spend with it.
- **The fee of a signed transaction cannot be raised.** Not by signing
  again: the same payment with a higher fee is another message. And not
  by anybody else: the signature covers the whole transaction, so a
  coin that somebody adds makes a transaction the one-time-signature
  sigscheme refuses. `authorize` requires the default relay fee floor
  before it binds a key. A fee at that floor is not a confirmation.
- It does not know which one-time-signature sigscheme it serves. One
  chain behind two of them signs for one, and the other has no key.
- A crash while a record is being written can leave that key's slot
  damaged. No signature was released for it, and none will be.

**A stopped chain is final for an account that names the controller
directly.** The controller's guard is opened by exactly one key: the
next one. If that key's record is damaged, or the key is bound to a
transaction that can no longer confirm, nothing opens the guard, and no
later key fits it.

Such an account has no recovery path. Nothing but that controller
spends the account, and only a signature of the stuck key changes the
controller the account names. The account stays stuck with everything
it holds (`a_stuck_chain_stays_stuck`).

A recovery path exists only where a recoverable policy stands
between the account and this one. Then a second controller can replace
a stopped chain. That one has a key chain and a journal of its own,
with every limit on this page, and its key chain is a master key for
the account. See
[kaa-policy-recoverable](../../policy-recoverable/README.md).
An account that names this controller directly moves behind a
recoverable policy only while its own chain still signs:
[Moving the account](#moving-the-account).

## Using it

```rust
let mut wallet = Wallet::create(path, 64)?;          // 64 one-time keys, fresh random master
let opening = OtsState { guard: wallet.head() };     // open the one-time-signature sigscheme with this guard

// Later, with the live account and the one-time-signature sigscheme
// it names:
let previous = wallet.previous(signer.state.guard, None)?;
let spend = account
    .spend(signer, OtsState { guard: previous })     // no policy, and the account keeps naming the controller
    .coins(coins)                                    // inputs 2.. in order
    .outputs(outputs);                               // outputs 2.. in order
let authorized = wallet.authorize(&kit, &spend)?;    // binds one key
// authorized.transaction is ready to submit; authorized.signature is the proof
let (account, signer) = spend.successors(&authorized.transaction)?;
```

A `Spend` is kaa-account's spend builder with this controller as the
sigscheme. It names the account, the path between the account and the
controller that signs, and that controller. The path is empty where the
account names the controller itself. `authorize` and `sign` run every
check of the builder first
([crates/account/docs/security.md](../../account/docs/security.md#properties-established)),
and this controller's own. Among them, `authorize` refuses a spend in
which the account or the controller is not the live output it claims to
be, or in which the account does not name the controller
(`a_spend_that_cannot_be_valid_leaves_the_key_free`). `successors`
returns the two as they stand after the spend: the account as the spend
left it, the one-time-signature sigscheme one key on.

| Function | What it does |
| --- | --- |
| `Wallet::create(path, slots)` | A new journal with a fresh random master and between 1 and 4,096 keys. Refuses to overwrite a file. |
| `Wallet::open(path)` / `try_open(path)` | Opens and locks exclusively. `open` waits for another signer, `try_open` refuses at once. The lock is held until the value is dropped. |
| `head()` | The guard to open a one-time-signature sigscheme with, or to install at another chain's last key. |
| `previous(guard, replacement)` | The `previous` word for a signature by the key that opens `guard`: the guard the controller holds afterwards. |
| `authorize(kit, spend)` | Check, sign, run, bind, return. The way to sign a spend. It always applies the relay fee floor. |
| `sign(kit, spend)` | Check the spend as `authorize` does, then bind and sign its message without running anything, and store the spend as the plan. A spend whose transaction can never confirm uses the key up all the same. The journal signs no bare message. |
| `pending(guard)` | The stored plan of a bound key, to rebuild an interrupted payment. |
| `status(guard)` | Where a guard sits in the chain and whether its key is bound. |

`Wallet::create_with_master` takes the master from the caller. It exists
for reproducible demos and tests. A master anyone else knows protects
nothing.

### Spends behind policies, and repairs

Other controllers can stand between the account and the one that signs.
A `Spend` takes them as its `path`: one policy for each, made by the
library of that controller. `authorize` treats such a spend like any
other. It checks what the library can see, signs in memory, runs every
input, the policies included, and binds the key only if all of them pass.

That order matters, because the library reads of a policy only what the
policy's crate says of it. A policy that says it asks for a controller the
spend does not hold (`Policy::asks_for`) is refused before anything is
signed. A policy that does not say so is no error to the library's own
checks: if its path does not lead to this journal's controller, the
policy's script refuses the transaction in the engine, and `authorize`
binds no key (`the_journal_runs_a_path_before_it_binds_a_key` in
[`tests/path.rs`](../tests/path.rs) shows both). What the library does
see, it refuses with a reason
(`the_library_refuses_what_it_can_see_is_wrong_with_a_path` there).

One thing it sees is whether a policy comes back changed. A policy's script
passes wherever the output it names is among the inputs, whether or not
the account leads to it. A path could therefore carry somebody else's
controller on a path that changes it, and the engine would accept the
transaction. `authorize` refuses a policy that comes back under another
script than it has, unless the spend says `repair: true`. So a journal
that is asked for a payment changes no controller but its own
(`a_payment_repairs_nothing_on_the_side` in the sibling package's
[`tests/signed_paths.rs`](../../policy-recoverable/tests/signed_paths.rs)).
With `repair: true` it signs for every changed policy of the path that
leads from an account of the spend to its controller. A changed policy on
no such way is refused: in that test the repair of the other account's
controller is signed only once the spend names that account as well
(`Spend::beside`). The builder also refuses every account among the
inputs that the caller did not name. A wallet has to show which policies
change, and into what, before it sets that.

A repair with the account in it is the same assembly as a payment, with
`repair: true`. A recoverable policy on its recovery path is one
more policy, which comes back naming another controller. So the journal
of the key chain that repairs runs the repair before it binds a key,
and applies the mass limits and the relay fee floor as for a payment.
This package ships no recoverable policy. The other package
shows it:
`the_journal_assembles_a_repair_like_a_payment` in its
[`tests/signed_paths.rs`](../../policy-recoverable/tests/signed_paths.rs),
and its [`examples/chain.rs`](../../policy-recoverable/examples/chain.rs).

A transaction without an account is not signed through the journal. A
`Spend` starts at an account, and both `authorize` and `sign` take a
`Spend`: the journal signs no bare message, because a message carries
the signing hash of a transaction the journal cannot see, which could
hold an account the caller did not name. The repair of a lower level
alone is such a transaction. The other package builds one by hand and
signs it with a key held in memory, outside the journal and its
one-time guarantee (`a_lower_level_is_repaired_without_the_account` in
its [`tests/signed_chain.rs`](../../policy-recoverable/tests/signed_chain.rs)).
See [open-questions.md](open-questions.md), question 4.

### The last key

The last key of a chain commits to no successor. Its signature must
install the head of another chain, passed as `replacement`:

```rust
let fresh = Wallet::create(next_path, 64)?;
let previous = wallet.previous(signer.state.guard, Some(fresh.head()))?;
```

Only the last key can do this. The controller's script accepts a guard
from outside the chain from no other key. The journal checks that the
replacement is nonzero and not one of its own guards. It cannot check
that a journal for it exists, is unused and is yours. **A wrong
replacement locks the one-time-signature sigscheme for good.** An
account that names it directly is locked with it.

The one-time-signature sigscheme stays the same output with another
guard. Whatever names it, an account or a policy, names it by ID, and no
ID changes
(`the_last_key_installs_the_head_of_a_fresh_chain_and_no_other_key_can`).

This renews the keys behind the same controller. It works only while
the chain is not stopped.

### Moving the account

A spend can point the account at another controller:
`next_controller: Some(id)`. `authorize` signs such a move like any
other spend and binds one key to it
(`a_key_of_the_chain_can_move_the_account`). The test signs it with the
first of three keys: a move does not need the last key.

Where the account names this controller directly, nothing else has a
say. The key chain decides which controller the account names next.
The account ID and the address stay. The chain that signed the move has
no account afterwards: its journal refuses to sign for that account,
with the reason "the account does not name this controller", and uses
no key for it.

**A move is as final as a payment.** The library refuses zero as the
next controller, as the account's script does, and the account's own
ID, which the account's script takes and which would freeze the account
(`the_key_points_the_account_at_another_controller` in
[`tests/spend.rs`](../tests/spend.rs)). It cannot check that the ID
named is carried by a live controller, that this controller is what it
is taken for, or that its keys are yours. Whoever holds the next key of
the chain can sign such a move, and no script lets anybody take the
account back.

Behind a recoverable policy the key chain that spends cannot move
the account: that controller's script refuses, `authorize` finds that
when it runs the transaction, and no key is bound
(`the_journal_runs_the_whole_path_before_it_binds_a_key` in the other
package's
[`tests/signed_paths.rs`](../../policy-recoverable/tests/signed_paths.rs)).

### Spends that move tokens

A spend with KCC-20 transfers is one message like any other: one key
covers its KAS and its tokens, and the stored plan holds the transfers.
`authorize` refuses a transfer the token's own script refuses before it
binds a key, because it runs the whole transaction first. It also
refuses a token output that is open to borrowed receive, where a
stranger's top-up could void the signature after the key is bound. See
[type.md](type.md#tokens).

## File layout

The file starts with the package's name and the version of its format,
`kaa-sigscheme-ots/v1/wallet`, 27 bytes of ASCII. All integers
little-endian.

| Part | Bytes | Content |
| --- | ---: | --- |
| Header | 95 | magic (27), slot count (4), master (32), tag over the guard table (32) |
| Guard table | 32 per slot | the guard of each slot. Slot 1 holds the last key, the highest slot is the head. |
| Records | 205 per slot | state (1: free or bound), the signed message (160), plan offset (8), plan length (4), tag (32) |
| Plans | variable | appended: each stored plan, followed by its 32-byte tag. `authorize` and `sign` store the spend as JSON. |

The signed message in a record is the one in
[protocol.md](protocol.md#the-message). Its last 32 bytes are `m`, the
engine's signing hash of the controller's input, so a record binds its
key to one transaction. The stored plan is what rebuilds that
transaction: the spend with its coins, their outpoints and amounts, its
outputs and its transfers.

Every seed and every tag is keyed BLAKE3 under the file's master, with a
domain that carries the package's full name and the version of the
format, so that no key is shared between packages or versions:

| Domain | Derives |
| --- | --- |
| `kaa-sigscheme-ots/v1/wallet/slot` | the seed of one one-time key, from the slot number |
| `kaa-sigscheme-ots/v1/wallet/table` | the tag over the guard table |
| `kaa-sigscheme-ots/v1/wallet/record` | the tag over one record, including its slot number |
| `kaa-sigscheme-ots/v1/wallet/plan` | the tag over one stored plan |

One file has one master, so two journals share no key. A stored plan is
a public description of a transaction and holds no secret. The sizes
above are asserted in `a_journal_is_created_once_and_reopens_as_it_was`,
and the slot domain in
`each_key_comes_from_the_master_by_slot_under_the_crates_full_name`.

**Journals of the earlier format are not read.** A file that starts with
`KOAWLT01`, written before this package's tags changed, is refused as
an unrecognized file, and so is a file of another version or another
package (`a_damaged_header_or_guard_table_refuses_to_open`). Its keys
were derived under other domains and signed another message format.
Every key here is a test key, so nothing converts an old journal.

## Tests

[`tests/wallet_journal.rs`](../tests/wallet_journal.rs), 23 tests. In
each the account names the one-time-signature sigscheme directly.

| What is shown | Tests |
| --- | --- |
| The file is created once, with mode 0600 on Unix, and reopens as it was. One signer holds it at a time. | `a_journal_is_created_once_and_reopens_as_it_was`, `one_signer_holds_the_file_at_a_time` |
| Each key comes from the master by slot, under a domain with the package's full name. The chain links each key to the guard that follows it and the last key to zero. Two journals share no key. | `each_key_comes_from_the_master_by_slot_under_the_crates_full_name`, `journals_derive_independent_keys` |
| One message per key. A retry returns the same signature, and every other spend is refused, by `authorize` and by `sign`, also after a restart and by two processes at once. | `authorize_signs_a_spend_the_scripts_accept_and_a_retry_returns_the_same_signature`, `a_bound_key_refuses_every_other_message`, `two_processes_racing_for_one_key_release_one_message` |
| A spend that cannot be valid, or that the script refuses, leaves the key free. | `a_spend_that_cannot_be_valid_leaves_the_key_free`, `a_spend_the_script_would_refuse_is_never_released` |
| Keys sign in chain order. One chain behind two one-time-signature sigschemes signs for one of them. | `keys_sign_in_chain_order_and_the_journal_follows_the_controllers_guard` |
| The last key installs the head of a fresh chain, and no other key can. | `the_last_key_installs_the_head_of_a_fresh_chain_and_no_other_key_can` |
| A key of the chain can move the account to another controller. The key is bound to the move, and the journal signs for that account no more. | `a_key_of_the_chain_can_move_the_account` |
| A spend pays its own fee, and nobody raises it afterwards. | `a_spend_pays_its_own_fee_and_nobody_raises_it_afterwards` |
| Crash points: an interrupted payment is rebuilt from the stored plan, a crash after the reservation resumes with the same spend and no other, and a crash between the plan and the reservation leaves the key free. | `an_interrupted_payment_is_rebuilt_from_the_stored_plan`, `a_crash_after_the_reservation_resumes_with_the_same_spend_and_no_other`, `a_crash_between_the_plan_and_the_reservation_leaves_the_key_free` |
| Damaged headers, tables, records and plans fail closed. A record from another journal or another slot does not verify. | `a_damaged_reservation_never_releases_a_signature`, `a_record_from_another_journal_or_another_slot_does_not_verify`, `a_damaged_header_or_guard_table_refuses_to_open`, `a_damaged_stored_plan_blocks_nothing_but_its_own_retrieval` |
| No secret appears in errors, `Debug` output or stored plans. | `no_secret_appears_in_errors_debug_output_or_stored_plans` |

Two tests record limits stated above instead of hiding them.
`a_restored_snapshot_can_sign_twice_and_the_journal_cannot_know` restores
an older copy and signs a second message with a used key.
`a_stuck_chain_stays_stuck` damages the record of the next key and
shows that no other key fits the guard. It then builds in full the
transaction that would repair the account: a controller on a fresh
journal stands at input 1, right after the account, and signs for the account to name it. The
fresh journal refuses to sign that and keeps its key. Signed with no
journal, the account refuses it and no other input does.

Tests in two other files use the journal.
`the_journal_signs_a_spend_with_tokens_once` in
[`tests/tokens.rs`](../tests/tokens.rs) covers a spend that moves
tokens: one key, the same signature on a retry and after reopening the
file, the transfers in the stored plan, and no second destination for
the tokens under the same key. `the_token_keeps_its_own_rules` in the
same file shows a transfer that the token's script refuses leaving the
key free. `the_journal_runs_a_path_before_it_binds_a_key` in
[`tests/path.rs`](../tests/path.rs) covers a spend from behind a policy.
