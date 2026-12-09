# kaa-sigscheme-ots

A one-time-signature sigscheme for [kaa-account](../account). It
holds the head of a chain of hash-based one-time keys and is spent by
one signature of the next key of that chain, over the whole
transaction. The signature scheme, its on-chain verifier, the key chain
and its link rule are a copy of those of
[kaspa-ots-chain](https://github.com/michaelsutton/kaspa-ots-chain) at
commit `1ceab42`, in [`src/ots.rs`](src/ots.rs) and
[`contracts/ots.ag`](contracts/ots.ag). The structure is kept. The tags
are this package's own, one byte each, and what a key signs carries one
tag where it carried two ([docs/protocol.md](docs/protocol.md#tags)).

It is a sigscheme: it names no other controller and decides by itself,
by checking a signature. An account names it directly, and then its key
chain decides everything the account does. Or a policy stands in front of
it: a policy, which the account names and which
names this one. A
[recoverable policy](../policy-recoverable/README.md) is
such a policy. This package ships no policy, and its crate knows none.

> **Status: experimental research code.** It is not audited and it is
> not production-ready financial infrastructure. Do not use it with real
> funds and do not deploy it to mainnet. Everything here is shown by
> running Rusty Kaspa's script engine locally with covenant rules on.
> That is not acceptance by a node, and nothing has been submitted to a
> node or to any network. Neither this controller nor the signature
> construction it reuses has had an independent cryptographic review,
> and no claim of post-quantum security is made.

This package holds one script. The recoverable policy and the
placeholder are a package of their own,
[kaa-policy-recoverable](../policy-recoverable/README.md).
This crate does not build on that one. That one takes this crate as a
dev-dependency, for its tests and its example.

![Where the one-time-signature sigscheme stands: named by the account, right after it, or behind a policy that holds no key.](docs/images/composition.svg)

| Output | The rule of its script | Script |
| --- | --- | --- |
| Coin at the address, one per payment received | spent only beside its account | 59 bytes, kaa-account's |
| Account | spent only beside the controller it names, right after it | 153 bytes, kaa-account's |
| One-time-signature sigscheme | spent by one signature of the next one-time key over the whole transaction | 6,567 bytes, this package's |

## How it composes

The controller names nobody and does not know who names it. Whoever
names it checks no signature: an account, or a policy, asks for this
output among the inputs and leaves the rest to this script. Its one
entry signs every input and every output, so it authenticates
everything the transaction does without knowing what stands beside it.
[kaa-account's `docs/types.md`](../account/docs/types.md#controllers-sigschemes-and-policies)
defines the words sigscheme, policy and path.

- **Named by the account.** The controller stands right after the
  account, and its witness says where the account stands. The path is
  empty. In the layout of the tests, the demo and the benchmark of this
  package the account is input 0, the controller input 1 and the coins
  follow from input 2. The account may stand further back
  (`the_witness_says_where_the_account_stands_and_the_signature_holds_it_there`
  in [`tests/layouts.rs`](tests/layouts.rs)).
- **Behind policies.** The account names the first policy, each policy names
  the next, and the last names this controller. In the library's
  layout the controller stands one input further back for each policy,
  and its signature covers every policy like everything else in the
  transaction
  (`the_controller_signs_from_behind_a_policy_it_does_not_know`,
  `the_controller_signs_from_behind_two_policies` and
  `the_signature_covers_every_policy` in
  [`tests/path.rs`](tests/path.rs)). Those tests use a test fixture as
  the policy: [`tests/contracts/pass.ag`](tests/contracts/pass.ag), which
  names one output and asks for it among the inputs. A real policy is run
  in the sibling package, in its
  [`tests/signed_paths.rs`](../policy-recoverable/tests/signed_paths.rs).

Two things follow from this.

**The script does not fix the input the controller stands at.** It has
one rule about position: its successor stands at the output with the
index the controller is spent at
(`the_controllers_successor_stands_at_its_own_index` in
[`tests/necessity.rs`](tests/necessity.rs) and in
[`tests/adversarial.rs`](tests/adversarial.rs)). So the controller can
stand at any input, and two one-time-signature sigschemes can stand in
one transaction, each signing the whole of it under its own ID
(`a_second_controller_may_sign_along` in
[`tests/necessity.rs`](tests/necessity.rs)). Nobody gains by that: each
signature covers the whole transaction, and the account still asks for
the controller it names right after it. With the two controllers
exchanged the account refuses. Two accounts, each right before a
controller of its own, pay in one transaction, and each signature is
needed. Two accounts that name one controller never act in one
transaction: each needs it right after itself
(`two_accounts_with_controllers_of_their_own_pay_in_one_transaction`
and `two_accounts_that_name_one_controller_never_act_in_one_transaction`
in [`tests/layouts.rs`](tests/layouts.rs)).

The controller can also stand at input 0 with no account in the
transaction. With its witness pointing at input 0, its key then signs
with the controller's own ID where the account ID stands, and its
script passes. Nothing of an account moves
that way: a coin asks for its account among the inputs and refuses. A
key is used up (`the_account_cannot_be_left_out` in
[`tests/adversarial.rs`](tests/adversarial.rs)). The library's `Spend`
does not build such a transaction.

**The key chain of an account that names the controller directly can
point the account at another controller.** The signature covers the
account's successor, and nothing else has a say
(`the_key_points_the_account_at_another_controller` in
[`tests/spend.rs`](tests/spend.rs), demo step 9). Such an account has
no recovery path. A stopped key chain is the end of it
(`a_stuck_chain_stays_stuck` in
[`tests/wallet_journal.rs`](tests/wallet_journal.rs)). A recovery path
exists only behind a recoverable policy, and that is the subject of
[kaa-policy-recoverable](../policy-recoverable/README.md).

## One payment

![One payment: the account, the one-time-signature sigscheme and a coin are the inputs, and one signature covers every input and every output.](docs/images/payment.svg)

A payment of an account that names the controller has, as the library
lays it out, the account at input 0 and the one-time-signature
sigscheme at input 1. The coins it pays from follow. Outputs 0 and 1
are the two successors: the account as it was, and the
one-time-signature sigscheme holding the guard of the next key
(`an_account_receives_at_its_address_and_pays_by_one_signature` in
[`tests/spend.rs`](tests/spend.rs)).

One signature covers the engine's own signing hash of the controller's
input: every input by outpoint and sequence, the controller's own
amount, every output by value, script and covenant binding, and the
transaction's other fields. It leaves out the amounts of the other
inputs, which their outpoints fix
([docs/security.md](docs/security.md#what-the-signing-hash-covers)).
The transaction holds nothing else, so nobody can add to it or change
it after the signature
(`nothing_can_be_appended_to_the_signed_transaction` in
[`tests/adversarial.rs`](tests/adversarial.rs)). The fee is fixed when
the owner signs. Nobody can pay it or raise it afterwards
(`a_spend_pays_its_own_fee_and_nobody_raises_it_afterwards` in
[`tests/wallet_journal.rs`](tests/wallet_journal.rs)).

With one coin, one payee and change, a payment has 3 inputs and 4
outputs and is 9,584 bytes. The one-time-signature sigscheme's
witness is 8,791 of them: its script, the 2,048-byte proof, the salt
and the arguments, the account's input, `m` and the helper signature
among them. [docs/measurements.md](docs/measurements.md) has
every number and how to reproduce it.

## Recovery

This controller has no recovery path, and neither has an account that
names it directly. A recovery path exists only behind a recoverable
policy: a policy that names one controller for spending and one for
recovery. Its two slots, chains of levels, repairs and what a level
costs are the subject of
[kaa-policy-recoverable](../policy-recoverable/README.md).
Its [`tests/signed_paths.rs`](../policy-recoverable/tests/signed_paths.rs)
and [`tests/signed_chain.rs`](../policy-recoverable/tests/signed_chain.rs)
run this controller in those slots with real signatures, and its
[`examples/chain.rs`](../policy-recoverable/examples/chain.rs)
walks through an account that moves behind a recoverable policy
and is repaired.

## Compared with kaspa-ots-chain

![kaspa-ots-chain's vault beside kaa-account with this controller named by the account: the same signature, and other places for everything else.](docs/images/compared.svg)

| | kaspa-ots-chain's vault | kaa-account with this controller, named by the account |
| --- | --- | --- |
| Signature scheme, verifier, key chain, link rule | its own | a copy, with tags of this package's own |
| Receive | a donor spends the vault, or an inbox address swept by a second transaction | an ordinary 267-byte payment to a fixed address |
| Pay an ordinary address | 9,530 bytes (published there) | 9,584 bytes |
| Somebody else pays the fee | yes | no |
| Several payers share a transaction | yes | yes, each account right before a controller of its own; built by hand in a test, not by the library |
| Tokens | none | KCC-20 tokens under the same account ID, moved by the same signature |
| A key chain that has stopped | no skip or recovery branch | none either. A repair exists only behind a recoverable policy, which is the sibling package's subject. |

The vault signs a payment intent and computes its own debit. Here the
balance sits in outputs of its own, and one signature covers every
input and every output. A payment is 54 bytes larger than
kaspa-ots-chain's (+0.6%). Behind one recoverable policy the same
payment is 9,979 bytes, 449 more than kaspa-ots-chain's (+4.7%): that
is measured in
[kaa-policy-recoverable](../policy-recoverable/README.md).
[docs/type.md](docs/type.md#compared-with-kaspa-ots-chain) has the full
comparison.

## How it works

A one-time-signature sigscheme holds one 32-byte **guard**: a
commitment to the next key of a chain.

![A chain of three guards behind a one-time-signature sigscheme, and what each signature does.](docs/images/chain.svg)

The one entry of its script
([`contracts/sigscheme.ag`](contracts/sigscheme.ag)) takes
`m` from its witness and checks that it is the engine's own signing
hash of the transaction: one signature by a helper key, whose secret is
public, must pass against the engine's hash and against `m`. That this
ties `m` to the transaction is an argument, not reviewed
([docs/security.md](docs/security.md#the-binding-step)). The script
then verifies the one-time signature over a message that ends in `m`
with `recover_key`, this package's copy of kaspa-ots-chain's verifier,
checks the key against the guard,
and returns one successor holding the next guard.
[docs/type.md](docs/type.md) goes through it rule by rule, and
[docs/protocol.md](docs/protocol.md) gives every byte.

**Why the whole transaction is signed.** Whoever names this controller
checks no signature. A coin asks only for its account among the
inputs, and the account only for the controller it names. So the
controller's presence releases everything the account holds. A
signature over "pay 60 KAS to this address" would leave anybody free to
add another coin of the account as an input and an output to
themselves. Here the added coin's own script has no objection, and the
controller refuses (`coins_cannot_be_swapped_added_or_removed` in
[`tests/adversarial.rs`](tests/adversarial.rs)).

**Tokens.** The script has no rule for KCC-20 tokens and needs none: a
token output is an output, the signature covers every output with the
covenant it belongs to, and the transaction holds nothing unsigned
(`where_the_tokens_go_is_signed` and `no_token_rides_along_unsigned` in
[`tests/tokens.rs`](tests/tokens.rs)).
[docs/type.md](docs/type.md#tokens) has the details and the limits.

**Keys are stateful.** A one-time key must never sign two messages. The
chain cannot enforce that before a transaction confirms
(`the_script_accepts_two_transactions_under_one_key_and_only_the_journal_prevents_them`
in [`tests/replay.rs`](tests/replay.rs)). The signing journal
([docs/wallet.md](docs/wallet.md)) does, locally, and its limits are
real: never restore an old copy of a journal, never run two.

## Try it

This package is one of three in the kaa workspace. The
[root README](../../README.md) says how to get the upstream submodules
and lists the pinned versions. This package needs both of them: Argent,
and the KCC-20 reference token for its token tests, the demo and the
benchmark.

`kaa-policy-recoverable` is not needed to build or to test this
package. `Cargo.toml` names no such dependency, and no test, binary
or contract reads a file of it.

From this folder:

```sh
cargo test                       # 124 tests
cargo run --bin demo             # the walkthrough below
cargo run --bin bench            # the tables of docs/measurements.md
```

The first build takes several minutes: it compiles Rusty Kaspa's script
engine. The demo and the tests use public test keys and synthetic
funding. Nothing is submitted anywhere.

The demo goes through nine steps with an account that names the
controller directly, and prints what each one shows.

1. Compile the framework and the one-time-signature sigscheme.
2. Create a signing journal with six one-time keys.
3. Open a one-time-signature sigscheme that holds the head guard, and
   verify it.
4. Open the account that names the controller, and verify it. The
   receive address is derived from the account ID alone.
5. Two ordinary wallets pay the address: 100 KAS and 50 KAS, two
   coins.
6. Pay 120 KAS out of both coins with one signature: 4 inputs, 4
   outputs, 9,703 bytes. The journal returns the same signature for
   the same spend and refuses a different spend under the same key.
7. A token holder pays 500 KCC-20 tokens to the account ID.
8. Pay 300 tokens and 5 KAS with one signature: 4 inputs, 6 outputs,
   14,071 bytes.
9. Hand the account to a second key chain with one signature: 3 inputs,
   3 outputs, 9,532 bytes. The account's ID and address stay. The
   first chain has keys left, and its journal refuses to pay from the
   account without using one. The second chain pays.

The demo ends with a note: a stopped key chain is the end of an account
that names its controller directly.
[`examples/chain.rs`](../policy-recoverable/examples/chain.rs)
in the sibling package walks through an account behind a controller
with a recovery path.

## What is and is not established

Every result is an execution in Rusty Kaspa's script engine with
covenant rules on, measured offline with the pinned mainnet mass
parameters. [docs/security.md](docs/security.md) states each property
with the tests that show it, the assumptions, and what is not verified.

Shown by the tests:

- A signed transaction cannot be changed and nothing can be appended to
  it, however the witness is rewritten
  ([`tests/adversarial.rs`](tests/adversarial.rs)). A signature has no
  bound on the inputs and outputs it covers
  ([`tests/bounds.rs`](tests/bounds.rs)).
- A signature serves one transaction of one account under one
  controller at one guard ([`tests/replay.rs`](tests/replay.rs)).
- An account that names the controller directly belongs to its key
  chain: the key pays, and the key points the account at another
  controller ([`tests/spend.rs`](tests/spend.rs),
  `a_key_of_the_chain_can_move_the_account` in
  [`tests/wallet_journal.rs`](tests/wallet_journal.rs)).
- The controller signs from behind policies it does not know, and its
  signature covers every policy. The policy in these tests is a fixture
  ([`tests/path.rs`](tests/path.rs)).
- The library signs for a policy that comes back changed only when the
  spend says it is a repair. A spend that does not say so changes no
  controller but the one that signs
  (`the_library_refuses_what_it_can_see_is_wrong_with_a_path` in
  [`tests/path.rs`](tests/path.rs), and with a real policy
  `a_payment_repairs_nothing_on_the_side` in the sibling package's
  [`tests/signed_paths.rs`](../policy-recoverable/tests/signed_paths.rs)).
- Tokens move only as signed ([`tests/tokens.rs`](tests/tokens.rs)).
- Each rule of the script has a transaction that gets through without
  it, or a recorded reason why none was found
  ([`tests/necessity.rs`](tests/necessity.rs)).
- The journal releases one message per key, on one machine with one
  copy of its file ([`tests/wallet_journal.rs`](tests/wallet_journal.rs)).

Shown in the sibling package, with this controller and real
signatures, and not here:

- Behind a recoverable policy, the key chain that pays moves
  neither the account nor a name. A key chain named for recovery
  repairs a stopped account and is a master key
  ([`tests/signed_paths.rs`](../policy-recoverable/tests/signed_paths.rs)).
- Three levels in a chain are repaired from below
  ([`tests/signed_chain.rs`](../policy-recoverable/tests/signed_chain.rs)).

Not established:

- Acceptance by a node. No node, no mempool and no reorganization is
  exercised.
- That only one of two transactions that spend the same outputs
  confirms: two payments under one key, or a payment and a repair
  behind a recoverable policy. Each passes the script engine. That
  an output is spent once is the rule of the UTXO set, which no script
  run shows.
- That the helper signature ties `m` to the transaction. That is an
  argument, not reviewed
  ([docs/security.md](docs/security.md#the-binding-step)).
- That no other transaction gets through. The composition of the
  scripts was tested with concrete transactions, not proven.
- A recovery that is limited in what it can do. Behind a recoverable
  policy, a key chain named for recovery, or of a level below, is a
  master key.
- Any independent review, and any claim of post-quantum security.

## Limits

[docs/type.md](docs/type.md#limits) has the full list. The ones that
matter first:

- **A transaction that never confirms uses up its key.** The fee is
  fixed at signing and nobody raises it. An input that disappears in a
  reorganization takes the transaction with it. Then the chain stops.
  There is no skip branch.
- **A stopped chain is the end of an account that names this controller
  directly.** Nothing else can spend the account, and everything it
  holds stays where it is for good (`a_stuck_chain_stays_stuck` in
  [`tests/wallet_journal.rs`](tests/wallet_journal.rs)). A repair exists
  only behind a recoverable policy whose recovery path leads to
  something that can sign.
- **The key chain owns such an account.** One signature of one key
  hands the account to another controller, for good
  (`the_key_points_the_account_at_another_controller` in
  [`tests/spend.rs`](tests/spend.rs)).
- **Behind a recoverable policy, a key chain that can repair can
  also take.** Nothing limits a repair by a delay or a veto
  (`the_key_chain_named_for_recovery_is_a_master_key`). A repair voids
  a payment signed before it, and that payment's key is used up all the
  same (`a_payment_signed_before_a_repair_is_void_after_it`). Both
  tests are in the sibling package's
  [`tests/signed_paths.rs`](../policy-recoverable/tests/signed_paths.rs).
  Which of a payment and a repair confirms is a race that no script run
  decides.
- **A spend that says it is a repair is signed for every policy that
  changes on an account's way to the controller.** The library reads
  what a policy says it asks for and names, and refuses a name of an
  account of the spend, but not what the other names lead to. Whoever
  sets `repair` has to read each changed policy
  ([docs/security.md](docs/security.md#what-the-library-can-and-cannot-check-about-a-path)).
- **The journal is the keys.** A lost journal stops the chain. A
  restored older copy, or a second copy, can sign twice with one key
  (`a_restored_snapshot_can_sign_twice_and_the_journal_cannot_know` in
  [`tests/wallet_journal.rs`](tests/wallet_journal.rs)). Never restore
  an old copy, never run two.
- **A key can be used up where no account is.** The script lets the
  controller stand at input 0 with no account in the transaction
  (`the_account_cannot_be_left_out` in
  [`tests/adversarial.rs`](tests/adversarial.rs)). The library's
  `Spend` does not build such a transaction. One built by hand passes
  the controller's script.
- **Every opening has to be verified.** Nothing on chain checks what a
  named ID is the ID of.
- **The signature leaves out the amounts of the other inputs.** A
  wallet told a wrong amount for a coin pays another fee than it
  means to. It takes each amount from the transaction that created the
  outpoint
  ([docs/security.md](docs/security.md#what-the-signing-hash-covers)).
- **One signature per spend of the library.** A `Spend` holds one
  account, and further accounts only where the caller names them and
  this one signature covers them all. Two accounts with controllers of
  their own in one transaction are built by hand. The script sets no
  bound on inputs or outputs. The mass limits do.

## Pinned versions

The [root README](../../README.md#pinned-versions) has the table for
the whole workspace. This package adds no pin of its own: the signature
is a copy in this package, not a dependency.

A test fails if the checked-in generated Silverscript is stale
(`checked_in_silverscript_is_current` in
[`tests/generated.rs`](tests/generated.rs)), and the verifier is one
file of this package that `sigscheme.ag` imports
(`the_verifier_is_imported_from_its_own_file` in the same file).

## Package layout

| Folder | What is in it |
| --- | --- |
| [`contracts/`](contracts/README.md) | The script: `sigscheme.ag`, and `ots.ag`, the verifier and the tagged hashes it imports. Its generated Silverscript is `generated/SigScheme.sil`. |
| [`src/`](src/README.md) | The Rust crate: the script's output and its opening, the signed bytes, the assembly of a transaction, the signing journal, the demo and the benchmark. |
| [`tests/`](tests/README.md) | An account that names the controller directly: its life, tampering, the helper signature, replay, tokens, spends past the old bounds, the journal, and what each rule of the script stops. And the controller behind policies it does not know. |
| [`docs/`](docs/README.md) | How the controller works, the exact protocol, the journal, measurements, security properties and open questions. |

## Related packages

| Package | What it is |
| --- | --- |
| [kaa-account](../account) | The framework: the account and the address. Its [`docs/types.md`](../account/docs/types.md) says what a controller owes it, and what a sigscheme and a policy are. |
| [kaa-policy-recoverable](../policy-recoverable/README.md) | The recoverable policy and the placeholder: a policy with a recovery path. This crate does not depend on it. Its tests and its example take this crate as a dev-dependency and put this controller in its slots. Its [`docs/controller.md`](../policy-recoverable/docs/controller.md) gives its rules, and its [`docs/security.md`](../policy-recoverable/docs/security.md) says what whoever opens the recovery path can do. |
| kaspa-ots-chain | The project this controller's signature is copied from, at commit `1ceab42` of `github.com/michaelsutton/kaspa-ots-chain`. Not a dependency and not a submodule. |
