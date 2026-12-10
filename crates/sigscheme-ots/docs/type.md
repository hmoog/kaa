# The one-time-signature sigscheme

How the script of this package works, where it stands, why its one
signature covers the whole transaction, and how it compares with
kaspa-ots-chain, the project its signature is copied from.

Read [kaa-account's `docs/types.md`](../../account/docs/types.md)
first for what a type is and what it owes the framework. Its section
[Controllers: sigschemes and policies](../../account/docs/types.md#controllers-sigschemes-and-policies)
defines the words this document uses for where a controller stands.

Every statement about behavior below names a test or a step of the
demo. Those are executions in Rusty Kaspa's script engine with covenant
rules on. That is not acceptance by a node, and nothing was submitted
to one.

## In one paragraph

A one-time-signature sigscheme is one output that holds a 32-byte
guard: a commitment to the next key of a chain of hash-based one-time
keys. It is spent by one signature of that key over every input and
every output of the transaction, and comes back holding the guard of
the key after it. It holds no funds and knows nothing about accounts,
coins or tokens. It answers one question: did the holder of the key
chain sign this transaction. It is a sigscheme: it names nobody and
does not know who names it. An account names it directly, or a policy
stands between the two.

| | |
| --- | --- |
| Source | [`contracts/sigscheme.ag`](../contracts/sigscheme.ag), which imports [`contracts/ots.ag`](../contracts/ots.ag) |
| Actor, state, entry | `SigScheme`, `SigSchemeState`, `authorize` |
| Compiled script | 6,533 bytes |
| Place in a transaction | any input, with its successor bound to that input at any output. Right after the account when the account names it, input 1 in the library's layout. Behind policies the library puts it at input 1 plus the number of policies. |
| Rule | spent by one signature of the next one-time key over the whole transaction |

## Where it stands

![Where the one-time-signature sigscheme stands: named by the account, right after it, or behind a policy that holds no key.](images/composition.svg)

An account names one controller and is spent only beside it: the
account's script asks for the covenant ID it names at the input right
after its own. What it names is a sigscheme or a policy.

- A **sigscheme** checks a signature and names no other controller. It
  decides by itself. This controller is one.
- A **policy** names other controllers and checks no signature. It holds
  no key and asks for the output it names among the inputs. A policy
  that wants a signature names a sigscheme.
- The **path** is the policies from the account to the sigscheme that
  signs, in the order of the names. It is empty when the account names
  the sigscheme itself. In a payment the library lays the path out
  between the account and the sigscheme, in that order. In a transaction
  that changes a policy it puts the later policies that come back as
  they were in front of the account (see
  [Behind policies](#behind-policies)).

Neither the account nor a policy checks a signature. So the sigscheme has
to authenticate everything the transaction does, and this one does: it
signs every input and every output.

| | Named by the account | Behind policies |
| --- | --- | --- |
| The controller's input | right after the account: 1 in the library's layout | 1 plus the number of policies in the library's layout |
| What its key chain decides | everything the account does, the controller the account names afterwards included | what the policies allow: each policy's own script says what a transaction beside it may change |
| Recovery path | none | only where a policy has one |
| Shown here by | every test file but one, the demo and the benchmark | [tests/path.rs](../tests/path.rs), with a test fixture as the policy |

The script is the same in either place. It does not read where it
stands or who named it. Its witness says where the account stands, and
the account ID it reads there is signed.

## Named by the account

The account stands right before the controller, and nothing stands
between them. In the library's layout the account is input 0 and the
controller input 1. The key chain then decides everything the account
does.

- **It pays.** See [One payment](#one-payment).
- **It points the account at another controller.** The signature covers
  the account's successor like every other output. The account follows
  whatever the controller beside it approves, and nothing else has a
  say. So one signature hands the account to another controller, and
  the account ID and the address stay. The chain that signed has keys
  left and no account any more: the library refuses to sign with it,
  and the account's script refuses the transaction if it is built
  anyway (`the_key_points_the_account_at_another_controller` in
  [tests/spend.rs](../tests/spend.rs),
  `a_key_of_the_chain_can_move_the_account` in
  [tests/wallet_journal.rs](../tests/wallet_journal.rs), demo step 9).
  Only the key does this. Somebody who holds a signed spend cannot
  point the account elsewhere
  (`only_the_key_changes_the_accounts_successor` in
  [tests/adversarial.rs](../tests/adversarial.rs)).
- **It has no recovery path.** Nothing but the named controller spends
  the account, and only a signature of the key chain changes the name
  the account holds. A key chain that has stopped is the end of the
  account, with everything it holds (`a_stuck_chain_stays_stuck` in
  [tests/wallet_journal.rs](../tests/wallet_journal.rs)).

A recovery path exists only behind a recovery policy. That is
the sibling package's subject: see [Recovery](#recovery). An account
that names this controller directly moves behind a recovery
policy by one signature of its key chain
(`an_account_that_names_a_key_chain_directly_moves_behind_a_recoverable_controller`
in the sibling package's
[tests/signed_paths.rs](../../policy-recovery/tests/signed_paths.rs)).

## One payment

![One payment: the account, the one-time-signature sigscheme and a coin are the inputs, and one signature covers every input and every output.](images/payment.svg)

This is the payment of an account that names the controller.

| Position | Input | Output |
| --- | --- | --- |
| 0 | the account | the account, unchanged |
| 1 | the one-time-signature sigscheme | the one-time-signature sigscheme, holding the guard of the next key |
| 2 and on | the coins the account spends, then token inputs | the outputs the signer chose, then token outputs |

Besides the coins, two scripts run: the account's and the
one-time-signature sigscheme's. The account's witness holds no secret,
and anyone can write another
(`only_the_key_changes_the_accounts_successor` in
[tests/adversarial.rs](../tests/adversarial.rs)). The controller's
witness holds the signature.

The account's script asks for the controller it names at the input
right after the account. The one-time-signature sigscheme's script
fixes no input for itself. The two exchanged with each other, or one of
them exchanged with a coin, are refused: by the account, which finds
no controller of its name right after it, and by the controller, which
signed another order of the inputs. When the owner's key signs a
transaction with the controller at input 2 and its successor at output
2, the controller is content there, and the account alone refuses
(`the_account_and_its_controller_stand_together` in
[tests/adversarial.rs](../tests/adversarial.rs)). The account may stand
further back, behind a coin, with the controller right after it, and
the witness saying so
(`the_witness_says_where_the_account_stands_and_the_signature_holds_it_there`
in [tests/layouts.rs](../tests/layouts.rs)).

In a payment with one coin the one-time-signature sigscheme's witness
is 8,757 bytes and its script runs about 377,000 units. The transaction
has 3 inputs and 4 outputs and is 9,544 bytes
([measurements.md](measurements.md)).

`an_account_receives_at_its_address_and_pays_by_one_signature` in
[tests/spend.rs](../tests/spend.rs) runs the life of an account: the
two openings, deposits at the address, two payments, the last key of
the chain installing the head of a fresh chain, and the fresh chain's
first signature.

## The script

[`contracts/sigscheme.ag`](../contracts/sigscheme.ag) has one
actor, `SigScheme`, with one entry,
`authorize(account_input, previous, salt, proof, m, helper)`. In order, it:

1. reads its own covenant ID and requires it nonzero;
2. requires that the guard moves on: `previous` is neither zero nor the
   current guard;
3. reads the covenant ID of input `account_input` and requires it
   nonzero. Whatever stands there is the account the signature is for;
4. checks the helper signature twice with the helper key, whose secret
   is public: with `OpCheckSig` against the engine's own signing hash
   of this input, hash type "all", and with `OpCheckSigFromStack`
   against `m`. One signature passes both only if `m` is the engine's
   hash. That step is an argument, not reviewed
   ([security.md](security.md#the-binding-step));
5. forms the 160-byte message, which ends in `m`, and the digest the
   key signs, as `spend_digest` does;
6. recovers the one-time public key from the proof, as `recover_key`
   does;
7. checks the key against the guard with the link rule, as `link`
   does;
8. returns exactly one successor with the same value, holding
   `previous`: the one output bound to its input, wherever it stands.

`spend_digest`, `recover_key` and `link` are functions of
[`contracts/ots.ag`](../contracts/ots.ag), this package's copy of
kaspa-ots-chain's verifier with tags of its own. The script writes
their bodies out with its own arguments instead of calling them, which
saves the cost of a function call, and the bytes are the same
(`each_tagged_hash_gives_the_same_bytes_in_rust_in_its_argent_function_and_in_the_script`
in [tests/tags.rs](../tests/tags.rs)).
[protocol.md](protocol.md) gives every byte.
[tests/necessity.rs](../tests/necessity.rs) removes the rules one by
one and records, for each, the transaction that gets through without
it, or why none was found.
[security.md](security.md#each-rule-is-necessary) lists them.

Whoever names this controller checks no signature and asks only for
this output among the inputs. So this script owes what
[kaa-account's `docs/types.md`](../../account/docs/types.md) asks of
a type: its one entry authenticates everything the transaction does
with what the account holds, it returns exactly one successor of its
own lineage, and its lineage starts with one output of this script
(`the_app_holds_one_actor_with_one_entry` in
[tests/generated.rs](../tests/generated.rs),
`the_controller_genesis_is_one_output_of_this_script` in
[tests/spend.rs](../tests/spend.rs)).

### The key chain

![A chain of three guards behind a one-time-signature sigscheme, and what each signature does.](images/chain.svg)

The chain and its rule are kaspa-ots-chain's, with this package's link
tag. A guard
commits to one key and to the guard that follows. Spending reveals the
following guard, proves knowledge of the key by signing with it, and
installs the following guard. A key therefore opens the controller
exactly once (`a_signature_is_useless_after_the_guard_moves`,
`keys_sign_in_chain_order` in [tests/replay.rs](../tests/replay.rs)).

The last key of a chain commits to zero instead of a following guard.
Its signature may install any nonzero guard but its own, and that guard
is part of what it signs: this is how a fresh chain is started without
moving anything (`the_last_key_installs_the_head_it_signs_and_no_other`,
`the_guard_must_move`). It is the only renewal the controller itself
has, and it needs a chain whose last key can still sign.

**What the chain does not prevent:** the same key signing two different
transactions before either confirms. Only one of them can confirm, but
two signatures under one hash-based one-time key can reveal enough to
forge a third. Nothing on chain can stop a signer from doing that
(`the_script_accepts_two_transactions_under_one_key_and_only_the_journal_prevents_them`).
The signing journal exists for this: see [wallet.md](wallet.md).

### What is signed, and why all of it

The signature covers `m`, the engine's own signing hash of the
controller's input. That hash covers every input by outpoint and
sequence, the controller's own input with its amount and script, every
output by value, script and covenant binding, and the version, lock
time, subnetwork, gas and payload
([protocol.md](protocol.md#m-the-engines-signing-hash)). Without `m` in
the message the signature serves any transaction
(`the_signing_hash_in_the_message_ties_the_signature_to_the_transaction`
in [tests/necessity.rs](../tests/necessity.rs)). The transaction can
hold nothing else: the hash covers as many inputs and outputs as the
transaction has, and the witness holds no count of them. This is the
only form a signature has, whatever the transaction does and wherever
the controller stands.

The hash leaves out the amounts of the other inputs. Their outpoints
fix them, but a signer that is told a wrong amount signs all the same,
and pays another fee than it means to
([security.md](security.md#what-the-signing-hash-covers)).

The reason is the framework's trust statement. The controller's
presence releases everything the account holds: a coin asks only for
its account among the inputs, and the account only for the controller
it names. A signature over "pay 60 KAS to this address" would leave
anybody free to add another coin of the account as an input and
another output to themselves. Here the added coin's own script has no
objection, and the controller refuses
(`coins_cannot_be_swapped_added_or_removed` in
[tests/adversarial.rs](../tests/adversarial.rs)).

The successors are signed like every other output. The script of the
account's successor fixes which controller the account names afterwards, and the
script of a policy's successor fixes what that policy names afterwards. So
nobody who holds a signed transaction changes either
(`only_the_key_changes_the_accounts_successor` in
[tests/adversarial.rs](../tests/adversarial.rs),
`the_signature_covers_every_policy` in
[tests/path.rs](../tests/path.rs)). What the key itself may sign is
another matter. Named by the account, it may sign any successor for the
account. Behind a policy, the policy's own script has a say as well.

The message a key signs also names two covenant IDs: the controller's
own, and that of whatever stands at the input the witness points at. In
a spend of an account that input is the account, so the message says
which account the signature is for
(`the_account_id_alone_separates_otherwise_identical_transactions` in
[tests/replay.rs](../tests/replay.rs)). A witness that points at
another input than the one the key signed for fails the signature
(`the_witness_says_where_the_account_stands_and_the_signature_holds_it_there`
in [tests/layouts.rs](../tests/layouts.rs)). An ordinary coin there is
refused, because it carries no covenant ID
(`an_ordinary_coin_cannot_stand_in_for_the_account` in
[tests/adversarial.rs](../tests/adversarial.rs)). Without that rule a
careless owner's key signs with an ordinary coin where the account
should be. Nobody is robbed, and a key is used up
(`a_controller_acts_for_an_account_in_front_of_it` in
[tests/necessity.rs](../tests/necessity.rs)).

What this costs is the fee. It is fixed at signing. Nobody can add an
input to raise it (`nothing_can_be_appended_to_the_signed_transaction`
in [tests/adversarial.rs](../tests/adversarial.rs)), and the owner
cannot sign the same payment again with a higher fee: that is a second
message under one key
(`a_spend_pays_its_own_fee_and_nobody_raises_it_afterwards` in
[tests/wallet_journal.rs](../tests/wallet_journal.rs)). A transaction
that never confirms has used up its key.

kaspa-ots-chain's vault signs less: an amount, a destination and an
allowance. It can, because the vault holds its whole balance in the
output that runs the script. Here the balance sits in other outputs, so
the script must fix which of them are spent.

### No rule about position

The script has no rule about where things stand. The controller's one
successor is the output bound to its input under its covenant ID,
wherever it stands. No rule says at which input the controller stands,
and the input of the account is whatever the witness says. Earlier
versions of the script fixed input 2 and output 2, or read the account
at input 0, and the version before this one required the successor at
the output with the index the controller is spent at.

So one script serves in every place: right after the account when the
account names it, and behind the policies otherwise. A wallet finds the
controller's next state by its binding (`Controller::successor` of
kaa-account). The signature covers where every output stands: with the
successor moved behind the payee after signing, the controller refuses,
and with the owner's key signing that order, every input passes and the
library finds the successor there
(`the_controllers_successor_stands_where_the_key_signed_it` in
[tests/adversarial.rs](../tests/adversarial.rs)).

Three things follow from there being no rule about the input.

- **Two one-time-signature sigschemes can stand in one transaction.**
  The one the account names stands right after it and a second one
  behind that. Each signs the signing hash of its own input under its
  own ID, and every input passes the shipped script. Nobody gains by
  it. The second controller adds nothing that the first has not signed,
  decides nothing for the account, and uses up a key of its own chain.
  With the two exchanged, both signatures are good and the account
  refuses: it asks for the controller it names right after it
  (`a_second_controller_may_sign_along` in
  [tests/necessity.rs](../tests/necessity.rs)). Two accounts, each
  with a controller of its own, pay in one transaction the same way,
  and each signature is needed
  (`two_accounts_with_controllers_of_their_own_pay_in_one_transaction`
  in [tests/layouts.rs](../tests/layouts.rs)).
- **The controller can stand at input 0 with no account in the
  transaction.** With its witness pointing at input 0, the message
  names the controller's own covenant ID where the account ID stands,
  and its script passes when its key signs that. Nothing of an account
  moves that way: a coin asks for its account among the inputs and
  refuses. A key is used up (`the_account_cannot_be_left_out` in
  [tests/adversarial.rs](../tests/adversarial.rs)). The library's
  `Spend` does not build such a transaction.
- **What refuses a controller the account does not name is the
  account.** This script has no rule about who names it. The account's
  script asks for the covenant ID it names right after it. A controller
  under another ID passes its own script when its key signs, and the
  account refuses
  (`the_controller_id_alone_separates_otherwise_identical_transactions`
  in [tests/replay.rs](../tests/replay.rs),
  `a_signature_is_for_one_controller_by_more_than_the_field` in
  [tests/necessity.rs](../tests/necessity.rs)).

## Behind policies

A policy stands between the account and this controller. The account
names the first policy, each policy names the next, and the last names the
controller. This package ships no policy and its library knows none.
A `Spend` takes the policies as a path of `kaa_account::Policy`s: for each
one its output, the complete script that spends it, the script of its
successor, and what the policy's crate says it asks for and names, made
by the policy's own crate. `Spend` is kaa-account's spend builder with
this controller as the sigscheme.

[tests/path.rs](../tests/path.rs) shows the following with a test
fixture, [tests/contracts/pass.ag](../tests/contracts/pass.ag): a
controller that names one output, asks for it among the inputs and
comes back as it is, as the one output bound to its input.

- **The controller signs at whatever input the path leaves it.** Behind
  one policy it is input 2 and the first coin is input 3. Each comes
  back as the output bound to its input, in the builder's order at the
  output with the index of its input. The policy's witness
  holds no signature. The next key then signs from there
  (`the_controller_signs_from_behind_a_policy_it_does_not_know`). Behind
  two policies the controller is input 3
  (`the_controller_signs_from_behind_two_policies`).
- **The signature covers every policy.** The policy's successor with
  another script or another value, or another output of the policy's
  script in its place, is refused by the controller. It does not rely
  on a script it has never seen (`the_signature_covers_every_policy`).
- **A token moves from behind a policy**
  (`a_token_moves_from_behind_a_policy`).
- **The library refuses what it can see is wrong.** `Spend::check`
  refuses a path whose first policy the account does not name, a
  controller that stands twice, a policy whose output does not carry its
  covenant ID, and a path in front of a controller the account names
  itself (`the_library_refuses_what_it_can_see_is_wrong_with_a_path`).
- **A spend changes a policy only when it says it is a repair.** A policy's
  script passes wherever the output it names is among the inputs,
  whether or not the account leads to it. `Spend::check` refuses a policy
  that comes back under another script than it has, unless the spend
  says `repair: true` (same test). Without it a spend changes no
  controller but the one that signs. With it the library signs for
  every changed policy on an account's way to this controller, and
  reading them is the caller's part.
- **In a spend that changes a policy, the later policies that come back as
  they were stand in front of the account.** The library puts them at
  input 0 and on, in the order of the path, then the account, then the
  other policies, then this controller. A recovery policy on its
  spend path holds the input right before it, so it has to stand at
  input 0 or right after an input that comes back with its script.
  With recovery policies this is run in the sibling package
  (`a_recovery_controller_that_is_itself_a_controller_repairs_the_level_above`
  and `the_last_level_repairs_every_level_above_it_in_one_transaction`
  in its [tests/signed_chain.rs](../../policy-recovery/tests/signed_chain.rs)).
  This controller still stands at input 1 plus the number of policies.
- **The library reads what a policy says of itself, and nothing more.**
  It does not know a policy's type. A policy that says it asks for another
  controller than the spend holds (`Policy::asks_for`) is refused before
  anything is signed. A policy that names another controller and does not
  say so refuses the transaction in the script engine.
  `Wallet::authorize` runs every input there before it binds a key, and
  the key stays free. `Wallet::sign` and `Spend::message` run the
  library's checks and no script: a key that signs such a spend through
  `Wallet::sign` is used up
  (`the_journal_runs_a_path_before_it_binds_a_key`).

The fixture has no rule about the account. A real policy says what each
of its paths may change. A recovery policy is one, and the tests
of the two together are in the sibling package.

## Recovery

This controller has no recovery path. The recovery path, the spend slot
and the recovery slot of a recovery policy, chains of levels,
repairs and what a level costs are the subject of
[kaa-policy-recovery](../../policy-recovery/README.md):
its [`docs/controller.md`](../../policy-recovery/docs/controller.md)
and [`docs/security.md`](../../policy-recovery/docs/security.md),
its [`tests/signed_paths.rs`](../../policy-recovery/tests/signed_paths.rs)
and [`tests/signed_chain.rs`](../../policy-recovery/tests/signed_chain.rs)
with this controller in the slots, and its
[`examples/chain.rs`](../../policy-recovery/examples/chain.rs).

## Tokens

An account holds KCC-20 tokens the way the framework describes
([kaa-account's `docs/tokens.md`](../../account/docs/tokens.md)). A
token output names the account ID as its owner, and the token's own
script then lets the output move only beside the account. The token
verifies no signature. Receiving needs nothing from the account: a
sender makes an ordinary KCC-20 transfer to the account ID
(`tokens_reach_an_account_without_its_keys` in
[tests/tokens.rs](../tests/tokens.rs)).

**The script has no rule for tokens**, and it was not written to carry
them. Two things it does are enough.

- *Every output is signed with its covenant binding.* A token
  output is an output under the token's covenant whose script holds an
  amount and an owner. So the signature fixes how many tokens go to
  whom. The token itself would accept the same total paid to somebody
  else. The one-time-signature sigscheme does not
  (`where_the_tokens_go_is_signed`).
- *Nothing unsigned can be a token.* A token input or a token output
  that somebody adds to a signed transaction is refused by the
  one-time-signature sigscheme (`no_token_rides_along_unsigned`).

A transfer sits inside an ordinary payment (`Spend::transfers`): token
inputs follow the coins, token outputs follow the other outputs, and
one signature covers KAS and tokens together
(`one_signature_moves_kas_and_tokens`). A spend with tokens has no bound
on its inputs and outputs either (`a_spend_with_tokens_has_no_bound`).
Tokens that
name the account ID need no KAS beside them
(`tokens_held_by_covenant_id_move_beside_the_account`).

Tokens name the account, not its controller. When the key chain of an
account that names this controller points the account at another
controller, the tokens go with it, and the chain that signed the move
no longer moves them
(`tokens_follow_the_account_wherever_the_key_moves_it`).

### Tokens sent to the address need KAS at the address

A sender who was given only the address names it as the owner. Such a
token asks for an input locked to the address's script, and only a
coin of the account is one. In a spend the library builds, the token
points at the first coin: input 2 when the account names the
controller. An account that holds such tokens and no KAS cannot move
them, and a coin from elsewhere does not help. Any amount of KAS paid
to the address, by anybody, does
(`tokens_at_the_address_need_a_coin_there_and_any_deposit_will_do`).
[open-questions.md](open-questions.md) has a question about this.

### Borrowed receive is refused by the signer, not by the script

KCC-20 lets a token output be marked as open to *borrowed receive*:
whoever meets the output's condition may replace it with one that holds
more tokens for the same owner. A signature of this controller names
the outputs it spends. A top-up of an open output while a signed
transfer of it is unconfirmed voids that transfer, and its key has
signed (`a_top_up_voids_a_signature_over_an_open_token_output`). That
would stop the chain, and with it every payment of the account.

So the library refuses to sign for a token output that is open to
borrowed receive, and refuses to leave one of the account's own token
outputs open (`Transfer::check_closed_to_borrowing`, called by
`Spend::check` through this controller's `SigScheme::check_spend`). This is a rule for the signer. The script has no such
rule and needs none: nobody can take anything by it. Whoever sends
tokens chooses how the output is marked, and what follows from that is
a question in [open-questions.md](open-questions.md).

## Compared with kaspa-ots-chain

![kaspa-ots-chain's vault beside kaa-account with this controller named by the account: the same signature, and other places for everything else.](images/compared.svg)

The signature scheme, its verifier, the key chain and its link rule are
kaspa-ots-chain's, copied with tags of this package's own. The rest
differs, and the two do not offer the same.

| | kaspa-ots-chain (receive vault, KOC2) | kaa-account with this controller, named by the account |
| --- | --- | --- |
| Signature scheme and verifier | hash-chain one-time signature, `recover_key` | a copy of the same code, with one-byte tags |
| Key chain | guard links, last key installs a fresh head | the same rule, with this package's link tag |
| Where the balance is | in the vault output | in coins at the account's address |
| Receive address | the deposit inbox, swept into the vault by a second transaction; or a donor spends the vault through its `receive` entry | the account's address; a deposit is final as an ordinary payment |
| A deposit touches the owner's output | yes: it replaces the vault, so donors race for its outpoint | no |
| Pay | three routes: direct, by a receipt settled in a second transaction, or as a credit with both vaults in one transaction | a signed output, anywhere in the transaction. Another account is paid at its address. |
| What the signature fixes | amount, destination, allowance for fees | every input and every output |
| Fee paid by somebody else | yes: a sponsor's input beside the vault | no: nothing can be added to a signed transaction |
| Several payers in one transaction | yes | yes, each account right before a controller of its own, each signature over the whole transaction. Built by hand in a test; the library builds one account's spend. |
| A signed payment survives a deposit arriving first | yes: the intent does not name the vault's outpoint | yes: a deposit spends nothing of the account |
| A key used up on a transaction that never confirms | no recovery or skip branch | no skip branch, and no recovery path for an account that names this controller. Behind a recovery policy a repair: the sibling package's subject. |
| Change the signature scheme | open another vault and move the funds | one signature of the key chain points the account at another controller, and the account and its address stay. Run here only with controllers of this script. |
| Tokens | none: the vault holds KAS | KCC-20 tokens under the same account ID, moved by the same signature |

A one-coin payment to an ordinary script is 9,544 bytes here and
9,530 bytes there, as that project publishes it: 14 bytes more
(+0.1%). [measurements.md](measurements.md) has the table.

A form in which somebody else pays the fee answers a real problem: a
one-time key cannot sign twice, so a transaction that does not confirm
uses up a key. Here it would let somebody other than the owner change a
signed transaction. This controller keeps one plain rule, a signature
covers the whole transaction, and has no remedy of its own for a
stopped chain. A remedy is a policy with a recovery path in front of it.
[open-questions.md](open-questions.md) lists the other answers.

## Opening an account

Each output is opened by a funding transaction that starts a lineage
with exactly one output, and each opening is verified. The order
follows from who names whom: the controller names nobody, so it is
opened first. The demo opens its account like this (steps 2 to 4):

1. Create a key chain and its journal. The head of the chain is the
   first guard. Give it to one one-time-signature sigscheme only.
2. Open the one-time-signature sigscheme holding the head guard, and
   verify it with `Ots::verify_genesis`. The check refuses
   another guard, a zero guard and two outputs under one ID
   (`the_controller_genesis_is_one_output_of_this_script` in
   [tests/spend.rs](../tests/spend.rs)).
3. Open the account that names the controller's covenant ID, and verify
   it with kaa-account's `Account::verify_genesis`.
4. Give out the account ID. The address for KAS is derived from it.

Behind policies the order is the same, from the sigscheme outward: the
controller, then each policy, the one that names the controller first,
and the account last. `behind` in [tests/path.rs](../tests/path.rs)
does that with the fixture. How an account behind a recovery
policy is opened is in the sibling package.

Nothing on chain checks what a named ID is the ID of. An account cannot
see what its controller's ID leads to, and a policy cannot see what the
ID it names leads to. Somebody who is given an account ID and relies on
it therefore checks every opening, down to the last:

| Opening | What the check establishes |
| --- | --- |
| The account | one output, the framework's account script, naming the controller's ID |
| The one-time-signature sigscheme | one output, this script, holding a guard |
| Each policy, where there are any | what the check of the policy's own package establishes. This package has none. |

Each check also needs the funding transaction to have been accepted on
the intended network, which the caller establishes separately. The
account ID must be pinned: anyone can open another account that names
the same controller
(`a_signature_cannot_be_used_for_another_account_that_names_the_same_controller`
in [tests/replay.rs](../tests/replay.rs)).

The checks say what each output was opened as. What an output holds
moves on: a one-time-signature sigscheme's guard with every signature,
and the controller an account names whenever its key chain signs
another one into it. An account that was verified at its opening may
name another controller by now.

Every output holds a reserve. A payment recreates the account and the
one-time-signature sigscheme with theirs.

## Limits

- **Experimental.** Research code, not audited, no real funds, no
  mainnet. Not reviewed: neither this script nor the signature
  construction it reuses has had an independent cryptographic review,
  and no claim of post-quantum security is made.
- **Local execution only.** Everything here is shown by execution in
  Rusty Kaspa's script engine with covenant rules on. That is not
  acceptance by a node. No node, no mempool and no reorganization was
  exercised.
- **Stateful keys.** Losing the journal, restoring an old copy of it,
  or running two copies stops the chain or breaks the one-time
  property. Never restore an old copy, never run two. See
  [wallet.md](wallet.md).
- **One signature, one transaction, one fee.** Nobody can raise the fee
  of a signed transaction: not the owner by signing again, and not
  anybody else by adding to it. If the transaction never confirms, its
  key is used up and the chain stops. There is no skip branch.
  kaspa-ots-chain has none either.
- **Sign only over inputs that are final.** The signature names every
  outpoint it spends. A deposit that is reorganized away, or
  double-spent by its sender while unconfirmed, takes the signed
  transaction with it, and the key is used up. This is reasoned, not
  tested: nothing here runs a node. kaspa-ots-chain's vault has no such
  exposure, because its signature names no outpoint.
- **A stopped chain is the end of an account that names this controller
  directly.** Nothing else can spend the account, and everything it
  holds stays where it is for good (`a_stuck_chain_stays_stuck` in
  [tests/wallet_journal.rs](../tests/wallet_journal.rs)). A recovery
  path exists only behind a recovery policy.
- **The key chain owns an account that names this controller
  directly.** One signature of one key points the account at another
  controller, for good
  (`the_key_points_the_account_at_another_controller` in
  [tests/spend.rs](../tests/spend.rs)). Behind a recovery policy
  the key chain that spends cannot do that
  (`the_key_chain_that_spends_cannot_move_the_account` in the sibling
  package's
  [tests/signed_paths.rs](../../policy-recovery/tests/signed_paths.rs)).
- **One renewal.** The last key of a chain installs the head of a fresh
  chain. That works only while the chain is not stopped, and a wrong
  replacement head locks the controller.
- **Behind a recovery policy, a key chain that can repair is a
  master key.** Named for recovery, or as the key chain of a level
  below, it installs any controller for spending and can pay out what
  the account holds. Nothing limits a repair by a delay or a veto
  (`the_key_chain_named_for_recovery_is_a_master_key` in the sibling
  package's
  [tests/signed_paths.rs](../../policy-recovery/tests/signed_paths.rs)).
- **A repair voids a payment signed before it.** Both spend the
  recovery policy's output, so one of them confirms, and no
  script run shows which. The payment's key is used up all the same
  (`a_payment_signed_before_a_repair_is_void_after_it`, in the same
  file).
- **The journal runs what the library assembles, and nothing else.**
  `Wallet::authorize` runs a `Spend` in the script engine before it
  binds a key: a payment, a move of the account, or a repair that has
  the account in it, which is the same assembly with a recovery
  policy's recovery policy in the path and `repair: true`
  (`the_journal_assembles_a_repair_like_a_payment` in the sibling
  package's
  [tests/signed_paths.rs](../../policy-recovery/tests/signed_paths.rs)).
  A transaction with no account is no `Spend`. It is assembled by hand
  and signed with a key held in memory: the journal signs a spend and
  no bare message, so it does not sign one. A spend holds several
  accounts only where one signature covers them all and the caller
  names each (`Spend::beside`).
- **A key can be used up where it decides nothing.** The script lets
  the controller stand at input 0 with no account in the transaction,
  and it lets a second controller sign along in a transaction that
  another one signs. Neither moves anything of an account, and each
  uses up a key (`the_account_cannot_be_left_out` in
  [tests/adversarial.rs](../tests/adversarial.rs),
  `a_second_controller_may_sign_along` in
  [tests/necessity.rs](../tests/necessity.rs)).
- **Every opening has to be verified.** An account can name a
  controller of any script, and a policy can name an output of any
  script. An output anybody can spend, named by the account or by a
  policy on its path, gives the account to anybody: at the least
  everything it holds. This follows from the rules of the account and
  of a policy: each asks only for the ID it names among the inputs. No
  test here opens such an account.
- **Cost of the structure.** An account that names this controller
  takes two openings, and two outputs are recreated by every payment.
  Storage mass penalizes small outputs: with 20 KAS in each of the two,
  a one-coin payment has a storage mass of 2,631, and with 1 KAS in
  each 77,966 ([measurements.md](measurements.md)). What a controller
  holds never leaves it: its script returns one successor with the same
  value (`the_controller_keeps_its_reserve` in
  [tests/necessity.rs](../tests/necessity.rs)). So the reserve of a
  controller that no account names any more stays locked.
- **No bound in the script, one signature per spend of the library.** The script
  sets no bound on inputs or outputs: a spend of 32 inputs and one of
  14 outputs pass (`a_spend_of_more_than_sixteen_inputs_passes`,
  `a_spend_of_more_than_eight_outputs_passes` in
  [tests/bounds.rs](../tests/bounds.rs)). The mass limits of a
  transaction bound it. Each policy in front of the controller takes one
  input and one output. A `Spend` holds one account and the further
  accounts the caller names beside it, all under this one signature.
  Two accounts with controllers of their own pay in one transaction
  built by hand
  (`two_accounts_with_controllers_of_their_own_pay_in_one_transaction`
  in [tests/layouts.rs](../tests/layouts.rs)), and two accounts that
  name this one controller never act in one transaction
  (`two_accounts_that_name_one_controller_never_act_in_one_transaction`).
- **The amounts of the other inputs are not signed.** The engine's
  signing hash covers the outpoint of every input and the amount of the
  controller's own only. A wallet told a wrong amount for a coin
  pays another fee than it means to
  ([security.md](security.md#what-the-signing-hash-covers)).
- **Tokens.** Tokens that a sender paid to the address, and not to the
  account ID, move only beside KAS at the address. Token outputs open
  to borrowed receive are not signed for. The one token program tested
  is the KCC-20 reference implementation's, and KCC-20 is a draft.
