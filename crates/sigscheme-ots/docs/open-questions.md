# Open questions

What is undecided or unsolved for the one-time-signature sigscheme and
for accounts that use it. Questions about the framework itself are in
[kaa-account's open questions](../../account/docs/open-questions.md).
What a recoverable policy leaves open, with this controller named
in its slots or with anything else, is in
[kaa-policy-recoverable's `docs/security.md`](../../policy-recoverable/docs/security.md).

## 1. An account that names this controller has no recovery path

This is the main open question for an account that uses this controller
alone.

**What exists.** An account names the controller directly, and its key
chain decides everything the account does. That includes the controller
the account names next
(`the_key_points_the_account_at_another_controller` in
[tests/spend.rs](../tests/spend.rs)). If the chain stops, the account
is stuck with everything it holds (`a_stuck_chain_stays_stuck` in
[tests/wallet_journal.rs](../tests/wallet_journal.rs)). A chain stops
when its journal is lost, when the record of its next key is damaged,
or when a key is bound to a transaction that never confirms.

**What does not.** A recovery path in this package. One exists only
behind a recoverable policy, a policy and
stands between the account and this one. Its script, what was run in
its recovery slot and what that leaves open are the subject of
[kaa-policy-recoverable](../../policy-recoverable/README.md).
An account that names this controller directly gets behind one by one
signature of its own chain, while that chain still signs
(`an_account_that_names_a_key_chain_directly_moves_behind_a_recoverable_controller`
in that package's
[`tests/signed_paths.rs`](../../policy-recoverable/tests/signed_paths.rs)).

Two properties of this script matter where a second controller of this
kind is named for recovery. They stay open here:

- **Its keys sign once.** A second chain of one-time keys can stop the
  same way as the first. A level below it is a remedy, and the last
  level has none. Each such key chain is also a master key for the
  account, with no delay, no veto and no limit
  (`the_key_chain_named_for_recovery_is_a_master_key` in that
  package's `tests/signed_paths.rs`).
- **A signature names outpoints.** Every payment spends the recoverable
  policy's output. So a repair signed before a payment is void
  after it, and its key is used up. Somebody who holds the key that
  pays could void each attempt that way. A payment and a repair spend
  the same outputs, one of them confirms, and no script run shows
  which. Signing the IDs and a counter in place of outpoints would
  avoid the first. Not built.

Open for this package:

- Whether a wallet should open an account that names this controller
  directly at all, or only behind a controller with a recovery path.
  The tests, the demo and the benchmark here use the direct layout
  because it shows this controller by itself.
- What a wallet must check and show before a key signs a move of the
  account. The library refuses zero, as the account's script does, and
  no other ID. It cannot check that the controller named is live, is
  what it is taken for, or is the owner's.
- Whether the recovery rule should be a second entry in the script that
  signs, in place of a controller of its own between the account and
  that script. A payment would then have one input less. What that
  saves was not measured here. A recoverable policy adds 395 bytes
  to a payment today ([measurements.md](measurements.md)). Two things
  speak against the second entry. A repair would spend the stopped
  controller and reveal its whole script. And every script that signs
  would have to carry the entry.

## 2. A SPHINCS+ verifier in script

A controller for a hash-based signature whose key signs more than once,
such as SLH-DSA (SPHINCS+), would be another sigscheme, for an account to
name directly or for a recoverable policy to name for recovery.
Whether a verifier for SLH-DSA-SHA2-128s (FIPS 205, the smallest
parameter set) could be written in Argent and run by Kaspa's script
engine was measured, and no controller was built.

The measurement built three slices of the verifier and ran each in the
script engine with covenant rules on. Each accepted a correct input and
refused every wrong one that was tried:

| Part | Script bytes | Script units of a run | Witness bytes |
| --- | ---: | ---: | ---: |
| One WOTS+ layer | 11,124 | 96,131 to 300,707 | 11,744 |
| Authentication path, height 9 | 843 | 10,205 to 10,312 | 1,042 to 1,044 |
| One FORS tree, height 12 | 1,164 | 14,980 to 15,037 | 1,416 to 1,418 |

A whole verifier is seven WOTS+ layers, seven authentication paths, 14
FORS trees and glue that was not built: the message digest, its split
into indices, the address of each layer and the compression of the FORS
roots. Extrapolated from the slices, not measured: about 98,400 bytes of
script (96,800 to 101,500), about 107,600 bytes a transaction, and a
transient mass of about 430,400, so that two such transactions fit in a
block. A payment of the one-time-signature sigscheme is 9,584 bytes.
About 63% of the script would be the chain steps of the WOTS+ layers:
Kaspa Script has no loop, so every step is spelled out.

Not established: agreement with the standard (the slices were checked
against two references written for the measurement from one reading of
FIPS 205, not against its test vectors), the parts that were not built,
the stack depth of a whole verifier, and acceptance by a node.

The measurement's code, its two references and the output of its run
are no longer in the tree. They are in the history at commit `3e273da`,
under `controller/sphincs/`
(`git show 3e273da:controller/sphincs/README.md`).

Open: whether to build such a controller at all, and if so the parts
that were not built, agreement with the standard, what such a signature
would cover, and a wallet for its key. See the next question for the
third.

## 3. Where the binding to the signing hash should live

Partly answered. The script ties its message to the transaction with
two checks of one helper signature, and the library computes `m` and
the helper signature. None of it knows anything about one-time
signatures.

The library half now lives in kaa-account. Its spend builder
([`crates/account/src/spend.rs`](../../account/src/spend.rs)) computes `m`
with the engine's own function (`spend::signing_hash`), lays out the
transaction, checks it, assembles it, refuses it if `m` changed, and
proves it, once for the three signing libraries of this workspace.
This package keeps what is its own: the message, `helper_signature` in
[`src/message.rs`](../src/message.rs), and the witness. The two Schnorr
sigschemes sign the engine's signing hash directly with `OpCheckSig`,
so they need neither the helper signature nor the two checks.

The script half is still open. The two checks are in this controller's
script and nowhere else. Moving them beside the framework's scripts
would give one copy of the binding step, which is the part that is
argued and not reviewed ([security.md](security.md#the-binding-step)).
Against it: it is two lines of script, the framework has no script that
signs, and no second controller that signs a message of its own exists.

## 4. A transaction without an account in the library

The library assembles every spend that starts at an account
([`src/spend.rs`](../src/spend.rs), `Spend`): a payment, a move of the
account to another controller, and a spend from behind policies. A repair
with the account in it is such a spend, with a recoverable policy's
recovery policy in the path. So the journal runs a repair of that kind
before it binds a key
(`the_journal_assembles_a_repair_like_a_payment` in the other
package's
[`tests/signed_paths.rs`](../../policy-recoverable/tests/signed_paths.rs)).
The earlier form of this question, a repair assembly in the library, is
answered that far.

What the library does not assemble is a transaction without an account.
A `Spend` holds one. Two kinds of such a transaction are known:

- The repair of a lower level alone. A recoverable policy stands at
  input 0, the witness points there, and it takes the account's place
  in the message. The other
  package builds one by hand and signs it with a key held in memory
  (`a_lower_level_is_repaired_without_the_account` in its
  [`tests/signed_chain.rs`](../../policy-recoverable/tests/signed_chain.rs)).
- This controller at input 0 with no account: question 15.

For a one-time key that matters. `Wallet::authorize` checks a spend,
signs in memory, runs the whole transaction in the script engine and
only then binds the key. `Wallet::sign` takes a spend as well and runs
the same checks, so the journal signs no bare message: a message
carries the signing hash of a transaction the journal cannot see, which
could hold an account the caller did not name. So a transaction
without an account can no longer be signed through the journal at all.
It is signed with a key held in memory, outside the one-time guarantee,
as the other package's test above does. See
[wallet.md](wallet.md#spends-behind-policies-and-repairs).

Open:

- A plan for a transaction without an account, as `Spend` is one for a
  transaction with one: what stands where, which input the message
  names, which controllers take which path, and who pays the fee.
- The checks a signer needs before it uses a key for one: that each
  controller in it names the next, and that every new name is an
  output whose opening was verified.
- The name of a field of the message in the library. `SpendMessage`
  calls the second field `account_id`. In a repair without the account
  it holds the ID of a recoverable policy.
- What the journal stores as the plan of such a transaction, so that an
  interrupted one can be rebuilt, and how the journal would check it
  before it signs.

## 5. The value of a controller that is left behind

A one-time-signature sigscheme that nothing names any more stays where
it is, with its value. That happens when its key chain points the
account at another controller
(`the_key_points_the_account_at_another_controller` in
[tests/spend.rs](../tests/spend.rs)), and when a repair behind a
recoverable policy replaces it. Its script returns that value to
its one successor with every signature and has no other entry
(`the_controller_keeps_its_reserve` in
[tests/necessity.rs](../tests/necessity.rs) removes that rule). So
nothing reclaims the value: not the key chain if it still exists, and
nobody if it is lost. In the demo the controller left behind in step 9
holds 20 KAS.

What a recoverable policy and a placeholder hold is locked in the
same way. That is stated in
[kaa-policy-recoverable's `docs/security.md`](../../policy-recoverable/docs/security.md).

Open: whether a controller should have an entry that closes it and
releases its value, and who may take that entry. Such an entry is a
second way to spend an output whose every rule has a test today. It
would also have to say what becomes of an account or a policy that still
names the controller.

## 6. The exact transaction, and nothing else

This controller signs the exact transaction and nothing else. That is a
decision. One rule says what a signature means, and it needs no
knowledge of what a coin or a token is, of where the controller
stands, or of what stands between it and the account.

What it costs: nobody else pays a fee and nobody raises one, a
transaction that does not confirm uses up a key, and the wallet has to
know which inputs are final. Where the account names the controller
directly, a stopped chain is not repaired.

Other answers exist. None is built here. Each is an option with a cost,
not a plan.

| Option | What it would give | What it would cost |
| --- | --- | --- |
| A sponsored form, as kaspa-ots-chain's vault has one: somebody else adds inputs to a signed payment and pays the fee, or raises it | A fee from another party, raised without a second signature of the owner | The script has to prove that whatever is added takes nothing of the account. That needs a closed rule for what may be added, and a script cannot recognize every token script ([kaa-account's open questions](../../account/docs/open-questions.md), question 4). |
| An exact debit, as kaspa-ots-chain's vault signs one: a destination, an amount and an allowance, and no outpoint | A signature that survives an input that disappears while enough is left | Here the balance sits in coins the controller does not hold. A script that signs less than the transaction has to prove the rest harmless, as above. |
| A skip branch: the next key of the chain signs again for a position whose transaction never confirmed | A stopped position costs one more key and not the chain | A second way to open a guard. The earlier transaction stays valid until one of the two confirms. It does not help when the journal is lost. kaspa-ots-chain has no skip branch either. |
| A recovery path: a recoverable policy between the account and this one, which names another controller for recovery | The account and its address survive a stopped chain | One more input and output in every payment, a second key that is a master key, and everything in question 1. |

## 7. The reserve

The account and the one-time-signature sigscheme each hold a reserve,
and every payment returns both. Each of the two scripts returns its
output with exactly the value it had (`amounts_cannot_be_changed` in
[tests/adversarial.rs](../tests/adversarial.rs)). So a reserve is
chosen once, at the opening. It is not topped up and not drawn on.

Storage mass penalizes small outputs, and two come back in every
payment. With small reserves, storage mass and not size sets the relay
fee floor. For a payment of one coin to one payee with change, the
floor is 7,796,600 sompi with 1 KAS in each of the two and 1,916,800
sompi from 5 KAS up ([measurements.md](measurements.md), "The
reserve"). Other amounts in the other inputs and outputs change the
figures.

Every policy between the account and this controller is a further output
with a reserve of its own, and it comes back in every spend it stands
in. The benchmark here varies the reserve in the direct layout only.

Not studied: what the smallest practical reserve is, and whether a
controller should let a reserve be topped up.

## 8. Verifying an account you are given

An account that uses this controller is at least two outputs, each in a
lineage of its own: the account names its controller by ID. Nothing on
chain ties a named ID to a script: an ID says which lineage, not what
runs in it.

So whoever relies on an account checks every opening:
[type.md](type.md#opening-an-account) lists the checks. A skipped check
leaves open which script runs under an ID. Whoever can spend the output
the account names controls the account.

An opening shows the first state of a lineage. The account's state
changes when its key chain points it at another controller, so a
relying party has to follow the account's lineage and verify the
opening of every controller the account came to name. Behind policies
there is more to follow: every policy, every output a policy names, and
every repair that changed a name.

Open:

- A light client that is handed an address has no cheap proof that it
  belongs to a well-formed account. That is question 5 of
  [kaa-account's open questions](../../account/docs/open-questions.md).
  Here there are at least two openings to prove, and more for each
  policy.
- How a wallet records the checks and shows their result has not been
  designed. The demo runs them and prints the IDs.
- How a relying party learns that the account was pointed at another
  controller, or that a repair happened, and what it was.

## 9. Several payers in one transaction

kaspa-ots-chain can put several vaults into one transaction: two vaults
batching payments, or one vault crediting another. Each vault computes
its own debit from its own output, so they do not interfere.

Here an account stands at any input and asks for the controller it
names at the input right after it. This controller's witness says where
the account stands, and the account ID it reads there is signed. So two
accounts, each with a controller of its own, pay in one transaction,
and each signature is needed
(`two_accounts_with_controllers_of_their_own_pay_in_one_transaction` in
[tests/layouts.rs](../tests/layouts.rs)). Two accounts that name this
one controller never act in one transaction
(`two_accounts_that_name_one_controller_never_act_in_one_transaction`).
A coin follows only its own account
(`a_coin_at_an_address_follows_only_its_own_account_even_when_the_owner_signs` in
[tests/adversarial.rs](../tests/adversarial.rs)). Paying another
account is a payment to its address, which is simpler than a
vault-to-vault credit. Question 2 of
[kaa-account's open questions](../../account/docs/open-questions.md)
says why the account and its controller stand together.

Open:

- The library builds no such transaction. A `Spend` holds the accounts
  that one signature covers: its own and those the caller names beside
  it (`Spend::beside`). Payers with controllers of their own it does
  not lay out, and the test builds the transaction by hand.
- How the payers sign. Each signs the whole transaction, so each binds
  a one-time key to a transaction that confirms only when every other
  payer has signed too. A payer that signs first and is then left alone
  has used up a key. A protocol for that has not been worked out.

## 10. An opcode for the transaction ID

A proposed extension. Kaspa Script has no opcode that pushes the ID of
the spending transaction. The script reaches the transaction through
the engine's signing hash instead, with a helper signature checked
twice ([protocol.md](protocol.md#the-helper-signature)). An opcode that
pushed the ID would let the script put the ID itself into the message:
no `m` and no helper signature in the witness, and no binding step to
argue.

What the ID is, read in `kaspa-consensus-core` 2.1.0: a field stored
in the transaction, which `Transaction::finalize` sets and `id()`
returns. At version 1 it is a hash over the digest of the payload and
over the rest of the transaction: the version, every input's outpoint
and sequence, every output with its value, its script and its covenant
binding, the lock time, the subnetwork and the gas. It leaves out the
signature scripts, the compute budgets and the storage mass commitment.
It covers no input amount, not even the controller's own, which the
signing hash covers. The rule that the controller's successor holds the
controller's value would still tie that one to an output.

What it would save is an estimate, not a measurement. At commit
`d061e75` a copy of the script without the two helper checks was
measured on the payment of one coin: 9,544 bytes and compute mass
12,714, against 9,595 and 14,765 for the shipped script of that commit
([measurements.md](measurements.md#compared-with-the-loop-built-commitment)).
That copy still carries `m` and the helper signature in its witness, 98
bytes with their pushes. Without them the payment would be about 9,446
bytes, with a compute mass of about 12,616 plus whatever the opcode
costs.

It is a change to consensus, which this project does not make, and the
opcode's price in script units would not be ours to set.

## 11. The journal is a single file

It cannot detect a restored older copy or a second copy of itself, and
it does not replace a design for backups or for more than one device.
kaspa-ots-chain has the same limit. Anything better needs state outside
the file: the chain itself can tell which guard is live, but not which
messages a key has already signed off chain.

Where the account names the controller directly, the file is all there
is: a lost or damaged journal is a stopped chain, and a stopped chain
is the end of the account (question 1).

A key chain that a recoverable policy names for recovery makes this
harder, not easier. Its journal is used rarely and has to be kept for
as long as the account lives, in one copy that is never restored from a
backup.

## 12. Tokens sent to the address need KAS at the address

A sender who has only the address names it as the owner of a token.
Such a token moves only beside a coin at the account's address. An
account with such tokens and no KAS cannot move them. The remedy is
cheap: anybody can pay any amount of KAS to the address, and a sender
can add that output to the transfer. With a coin there, the owner can
also move the tokens to the account ID, and they need no coin from
then on.

What a wallet shows to senders is not decided. The account ID and the
address are both 32 bytes, and tokens sent to the one under the other's
scheme are lost. See
[kaa-account's open questions](../../account/docs/open-questions.md),
question 4.

## 13. Token outputs open to borrowed receive

Whoever creates a token output chooses its fields, the borrow fields
included. A sender can therefore pay tokens to the account in an output
that is open to borrowed receive, whether the owner wants that or not.

The library does not sign for such an output: a top-up replaces it, and
a signature over the replaced output has used up a key for nothing. So
with this controller, tokens received in an open output stay where they
are. Nobody can take them. The owner cannot move them with the library
as it is. The library refuses all three borrow schemes alike: amount
threshold, Schnorr signature and hash chain.

The ways out are all unattractive. The owner can sign anyway, outside
`Spend::check`, and hope no top-up arrives first. A controller whose
keys sign more than once could move such tokens. None exists. The key
chain of an account that names this controller directly could point the
account at one, and behind a recoverable policy only a repair
installs another controller. Or a controller could sign a token
transfer without naming the token's outpoint, which is the exact debit
of question 6 again. None of this is built.

## 14. Review

Neither the script, nor the journal, nor the signature construction
copied from kaspa-ots-chain, nor the binding step that ties the message
to the transaction ([security.md](security.md#the-binding-step)) has
been reviewed by anyone but their authors. kaspa-ots-chain's argument
for its signature was written for its own tags and has not been redone
for this package's ([security.md](security.md#the-one-time-signature)). No controller that limits what a key chain may do exists that
could be reviewed.

No claim about post-quantum security is made. Such a claim would need a
review of the signature scheme and of every other way an account's
funds can move: the framework's two scripts, and every policy between the
account and this controller with whatever that policy names.

## 15. Whether the script should refuse to stand at input 0

Decided: no.

The script fixes no input. It asks for its successor at the output
with the index it is spent at, and it takes the covenant ID of
whatever input its witness names for the account it signs for. At
input 0, with its witness pointing there, that is its own ID. A key that signs such a message passes the script
(`the_account_cannot_be_left_out` in
[tests/adversarial.rs](../tests/adversarial.rs)). Nothing of an account
moves that way, because a coin or a token asks for its account among
the inputs. A key is used up: that test signs a whole transaction of
the controller and an ordinary coin, and every input passes. The
library's `Spend` does not build such a transaction, and the journal
signs nothing but a `Spend`.

The reason is the principle in kaa-account's guide for type authors,
[A wrong name is not caught](../../account/docs/types.md#a-wrong-name-is-not-caught):
the scripts do not guard against the mistakes of whoever already holds
the authority to make them, beyond zero at the input a script reads. A
signature at input 0 is such a mistake: the holder of the key signs with the
controller's own ID where an account's ID belongs. A position is not a
name, but the same reasoning applies.

## 16. What a policy tells the library

Partly answered. A spend takes each controller between the account and
this one as a policy: its output, the script that spends it, the script
of its successor, and now what the policy's crate says of it: the
controller its script asks for among the inputs (`Policy::asks_for`) and
the covenant IDs its successor names (`Policy::names`). The type of a
policy is kaa-account's, so that changed there, and the recoverable
policy's library fills both. The library checks that a policy
carries its covenant ID and that the account names the first one. It
follows each policy to the one it asks for, and refuses, with a reason
and before anything is signed, a policy that asks for a controller the
spend does not hold (`the_journal_runs_a_path_before_it_binds_a_key`
in [tests/path.rs](../tests/path.rs), and
`another_key_chain_does_not_open_the_spend_path` in the other
package's
[`tests/signed_paths.rs`](../../policy-recoverable/tests/signed_paths.rs)).

A policy that does not say what it asks for is still read by nobody but
its script. Then a path that does not lead to the controller that
signs is found only when the transaction runs. `Wallet::authorize`
runs it before it binds a key. A caller who signs through
`Wallet::sign`, or with a key held in memory, finds out after the key
is used (the second half of the same test). `Wallet::sign` no longer
takes a bare message, so it signs only what the library has checked
(question 4).

Open: whether a policy that says nothing should be refused, so that a
signer never depends on a script it cannot read before it signs. That
would close the path to policy types whose crate does not fill the two
fields.
