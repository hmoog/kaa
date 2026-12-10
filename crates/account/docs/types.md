# Writing an account type

An account type is a script that decides who may spend an account. This
document is the interface between the framework and a type: what a type
may rely on, what it owes, and how to build and test one with this crate.

Two worked examples are sibling packages:
[`kaa-sigscheme-ots`](../../sigscheme-ots), a sigscheme that
verifies hash-based one-time signatures, and
[`kaa-policy-recovery`](../../policy-recovery), a
policy that holds no key and names two further controllers. Neither
depends on the other.
[Controllers: sigschemes and policies](#controllers-sigschemes-and-policies)
says how two such types meet in one transaction.

## What a type is

A type is one script, compiled as an app of its own. A **controller** is
a live output that runs it, in a covenant lineage of its own. An account
names one controller by covenant ID.

The framework never sees a type's script. The account checks one thing:
the input right after it carries the covenant ID the account holds. From
there on the controller's script is the only thing between anybody and
everything the account holds.

## What a type may rely on

These hold for every transaction, whatever the type is. Each is enforced
by the account or the address script and shown by a test in
[`tests/`](../tests/README.md).

1. **Nothing of an account moves without its controller.** A coin is
   spent only in a transaction that spends its account. The account is
   spent only with the output it names at the input right after it, at
   whatever input the account stands
   (`the_account_stands_at_any_input_with_its_controller_right_after_it`).
2. **The account stands right before the controller it names.** A
   controller that the account names directly runs at the input right
   after the account's. Any coin in the transaction that names the
   account's ID is released by this spend. Other accounts may be in the
   same transaction, each beside a controller of its own, and each of
   their coins is released by its own account
   (`two_accounts_with_controllers_of_their_own_pay_in_one_transaction`
   in kaa-sigscheme-ots).
3. **The one output bound to the account's input is its next state.**
   The account comes back as exactly one output, bound to its input under
   the account ID, with its script and its value, at any output. The only
   thing that can differ is the controller ID it holds. A script finds it
   with `OpAuthOutputIdx(input, 0)`: the engine gives an input only the
   outputs bound to it under the covenant ID that input carries
   (`the_engine_finds_for_an_input_only_the_outputs_bound_to_it_under_its_own_covenant_id`),
   and the compiler's rule for `emits next` makes the successor the only
   one (`the_compiler_requires_one_authorized_output_and_makes_it_the_successor`).
   An output that holds the account's script at another place, bound or
   not, is never it
   (`a_reader_finds_the_accounts_successor_by_its_binding_in_every_order`).
   So a controller that authenticates the script of that output has
   authenticated which controller the account names next. The account's
   successor may stand at any output, and so may the controller's
   (`the_account_comes_back_as_one_output_bound_to_it_with_its_value`).
4. **The account's script is constant.** It is the same 147 bytes under
   every type. Only the controller ID inside it varies, so anyone can
   compute, off chain, the script the account holds for any controller ID
   ([`Kit::account_script`](../src/framework.rs)).

## What a type owes

### 1. Every entry authenticates everything the transaction does with what the account holds

The controller's presence releases every coin of the account. Presence
is not authorization. An entry that verifies a signature over "pay 5 KAS
to Bob" and nothing else lets anybody add a second coin as an input and
a second output to themselves.

So an entry must be complete. There are two sound ways:

- **Sign the whole transaction.** Commit to every input and every output,
  the account's successor included. This is complete without
  knowing what a coin or a token is.
- **Sign a part, and prove the rest harmless.** Commit to a leading part
  of the inputs and outputs, and require that every input outside it is
  locked by a plain key and nothing else. A key-locked coin has no script
  logic. It cannot be a coin of this account. This is how a sponsor can
  add a fee without a new signature from the owner.

Anything looser needs an argument for why an input the entry did not look
at cannot be the account's. "It is not a coin" is not enough: a token
held by the account is released the same way, and a type cannot recognize
every token script.

The signed message must also name:

- **The account.** A controller can be named by several accounts. A
  signature for one must not serve another. The account's outpoint or
  its covenant ID fixes it. A controller that learns from its witness
  where the account stands must sign what it reads there: then a witness
  that points at another input fails the signature
  (`the_witness_says_where_the_account_stands_and_the_signature_holds_it_there`
  in kaa-sigscheme-ots).
- **The controller.** Two controllers of one type can hold the same key.
  The controller's covenant ID or outpoint fixes it.
- **The account's successor.** Otherwise whoever relays the transaction
  chooses which controller the account names next.

### When the account holds tokens

An account can hold KCC-20 tokens ([tokens.md](tokens.md)). A token is
released the way a coin is: by the account's presence, and for a token
held at the address by any one coin beside it. The token's script then
checks that amounts are conserved. It does not check where the tokens
go, and no witness of a token input holds a secret. So rule 1 covers
tokens, and two parts of it carry the weight:

- **Token outputs are authenticated like any output.** The new owner of
  a token is in the script of its output. An entry that authenticates the
  value, the covenant ID and the script of every output has fixed who
  gets which tokens. One that authenticates only "the payments" has not.
- **No input the entry did not authenticate can be a token of the
  account.** If anything may follow the authenticated inputs, it must be
  of a form that cannot be a token: locked by a plain key. A token input
  is a script, so that rule refuses it, as it refuses a coin.

Nothing here needs a type to know what a token is. A type that signs the
whole transaction, or signs a part and admits only key-locked coins
beyond it, holds tokens safely without a line about them.

Two things a type may want to add in its wallet, not in its script:

- A type whose keys sign once should refuse token inputs that are open
  to KCC-20's borrowed receive: anybody can replace such an output before
  the transaction confirms, and the key is then spent for nothing.
  [`Transfer::check_closed_to_borrowing`](../src/kcc20.rs) is that check.
- A token input is about 4 KB of witness with the reference program. A
  type with bounds on inputs and outputs counts token inputs and outputs
  against them.

### 2. Every entry returns exactly one successor of the same type

The account names a covenant ID. That ID must keep meaning "one output
that runs this type's script".

- An entry that returns **no** successor ends the lineage. The account
  then names an ID that no output carries, and is stuck for good.
- An entry that returns **two** makes two controllers under one ID.
- An entry that returns a successor running **another script** hands the
  account to that script.

In Argent this is `emits next: YourActor` on every entry, in an app that
holds that one actor. The compiler then writes that the input authorizes
exactly one output, and takes that output as `next`: the value rule and
the successor's script and state are checked on it, wherever it stands
(`the_compiler_requires_one_authorized_output_and_makes_it_the_successor`).
The successor is the one output bound to the controller's input under
the controller's covenant ID. A type adds no rule about its place, and a
reader, a policy or a library finds it by that binding.

#### A type that emits more than its successor

Every entry of this workspace emits one output. A later type may want an
entry that emits further outputs from its input as well. What it must do:

- **The successor is the first output its input authorizes, and the
  others follow.** A reader of another input's successor, such as the
  spend path of kaa-policy-recovery, reads `OpAuthOutputIdx(input, 0)`:
  the first output, in the order of the outputs, that is bound to that
  input under the covenant ID it carries. So the successor stands before
  every further output the input authorizes.
- **What Argent supports today**, read from the pinned compiler's
  source (`current_output_prelude` in
  `upstream/argent/src/compiler/codegen/sil/body.rs`, and Argent's own
  test of the plan in `upstream/argent/src/compiler/model/entry/tests.rs`).
  An entry may declare several outputs of its own covenant in `emits`,
  singly or as one range such as `KCC20[1..=3]`. The compiler lays them
  over the outputs the input authorizes in the order of the outputs:
  those declared before the range from the first on, the range next,
  those after it from the last back. It asks for exactly as many
  authorized outputs as it declares, or, with a range, for a count that
  keeps the range within its bounds: `emits next` asks for exactly one.
  The KCC-20 reference's `transfer` is such an entry. A leader over the
  other inputs of its token, it also
  asks that every output under the token's ID is one it authorizes, and
  checks its k-th next state at `OpAuthOutputIdx(leader, k)`
  (`token_outputs_stand_anywhere_in_the_order_of_their_transfer` in
  kaa-sigscheme-schnorr-masked). So a type that declares its successor
  first gets it at authorized output 0.
- **Further outputs under its own covenant ID are further outputs of its
  lineage.** Then "an input with this covenant ID" no longer means one
  controller, and an account that names the ID follows any of them. The
  library of this crate refuses a lineage of more than one output
  (`Coin::continued_at`), so such a type needs its own reading of its
  successors as well. Outputs that start a covenant of their own, bound to
  the input under a new ID, are no outputs of its lineage: the engine
  does not count them for that input, so they never take place 0
  (`the_engine_finds_for_an_input_only_the_outputs_bound_to_it_under_its_own_covenant_id`),
  and neither does an ordinary output.

What a reader may rely on, for the account and for every controller of
this workspace: authorized output 0 of an input is the one successor of
that input, wherever it stands. For a type that emits more, it is the
first of that input's outputs in the order of the outputs, and the
successor only if the type declares the successor first.

### 3. The lineage starts as one output of this type

"This controller is of type T" is a statement about the controller's
whole history. It is true if the lineage started with exactly one output
running T's script and every entry of T returns one successor of T.

The start is checked off chain, by whoever writes the controller's ID
into an account: [`verify_singleton_genesis`](../src/genesis.rs) with
the type's script. Nothing on chain checks it. An account cannot see what
an ID leads to.

### 4. Its tags, its signatures and its keys are its own

[Sigschemes and policies](#controllers-sigschemes-and-policies) of
several packages meet in one transaction, and their wallets sit side by
side. Three rules keep what one package hashes, signs or derives from
serving another package, or another controller.

**(a) A package spells its own tags, and another package uses its
functions.** Each hash a package tags has a tag of its own: a private
one-byte constant, distinct from every other tag of the package.
Packages number their tags for themselves, so one byte can stand for
two hashes in two packages. Each tagged hash has exactly one function in
the package's Rust API and, if a script computes it, one Argent function
in an importable file of the package. The package's own script may
write such a hash out with its tag, which saves the cost of a function
call; what it writes is the body of the Argent function. Another
package never spells the tag: its script imports the package's Argent
function, and its Rust code calls the package's Rust function. Nothing
but the two functions and the package's own script spells the tag. A
format that changes gets a new byte, and a byte that is retired is never
used again. Whoever encodes data of their own by hand uses tags of their
own and keeps them apart from the package's.

In kaa-sigscheme-ots,
`every_tag_is_one_private_byte_spelled_in_its_two_functions_and_in_the_packages_script`
reads the sources: six tags, each declared once as a private byte and
spelled once, in its Rust function, no two the same. The three that the
script computes are spelled once in `contracts/ots.ag`, in the function
of the same hash, and `contracts/sigscheme.ag` writes each out as the
body of that function with the script's arguments, and hashes nothing
else.
`each_tagged_hash_gives_the_same_bytes_in_rust_in_its_argent_function_and_in_the_script`
runs each of the three Argent functions, and the script's own expression
of each, in the script engine against the bytes of the Rust function. In
kaa-sigscheme-schnorr-masked,
`the_tag_is_one_private_byte_spelled_in_its_two_functions_and_in_the_packages_script`
and `the_script_and_key_commitment_make_the_commitment_the_library_makes`
do the same for its one tag.

**(b) Every signed message binds the signer.** A signature for one
controller must not open another, also not one of the same type that
holds the same key. The message binds the controller that verifies it,
by holding that controller's own covenant ID, or because it is the
engine's signing hash of the controller's own input, which covers the
outpoint the controller is spent from. This is rule 1's demand that the
message name the controller. A policy checks no signature, so the rule
falls to the sigscheme it names. A signature for one controller does
not open a second that holds the same key, in each sigscheme of the
workspace:
`a_signature_cannot_be_used_on_another_controller_with_the_same_guard`
and `the_controller_id_alone_separates_otherwise_identical_transactions`
in kaa-sigscheme-ots,
`the_same_signature_does_not_serve_another_controller_with_the_same_key`
in kaa-sigscheme-schnorr, and
`a_second_controller_with_the_same_key_does_not_take_the_signature` in
kaa-sigscheme-schnorr-masked.

**(c) Key derivation domains carry the full package name.** A key
derived from a wallet's secret, off chain, is derived under a readable
domain that holds the package's full name and the version of its
format, such as `kaa-sigscheme-ots/v1/wallet/slot`. Then no two packages
derive the same key from one secret. These domains cost no script byte.
`each_key_comes_from_the_master_by_slot_under_the_crates_full_name` in
kaa-sigscheme-ots checks the domain of its keys and that the domain of
its earlier format gives other keys. The two Schnorr sigschemes hold no
key and derive none: their keys come from the caller.

## What a type decides

The framework has no opinion on any of these. A type should have one, and
say so.

| Question | Why it matters |
| --- | --- |
| **How is replay prevented?** | A controller is an output, so each state is spent once. A type whose key signs more than once needs the signed message to fix the controller's state or the transaction's inputs. |
| **Who may move the account to another controller?** | Whoever can make an entry accept another script for the account's successor. If the everyday key signs that output like any other output, the everyday key can. A type that wants a separate role for this needs a separate entry. |
| **What if the keys or the state are lost?** | The framework has no way out past the controller. Recovery is a rule of the type, or there is none. |
| **Who pays the fee?** | A type that signs the whole transaction fixes the fee at signing time. A type that lets a sponsor append key-locked inputs does not. |
| **May one controller serve several accounts?** | It works if the signed message names the account. Then one key state serves them all, and a spend of one advances the state for all. A controller they name directly acts for one of them per transaction: each account asks for it right after itself, and it stands at one input (`two_accounts_that_name_one_controller_never_act_in_one_transaction` in kaa-sigscheme-ots). |
| **How large may a transaction be?** | Script loops are unrolled at compile time. The bounds on inputs and outputs are part of the script and of its size. |

## Controllers: sigschemes and policies

Names lead from the account to a controller, and from there perhaps to
another. **Controller** is the word for anything that stands on that
path. A controller is of one of two kinds:

- A **sigscheme** checks a signature and names no other controller. It
  decides by itself.
- A **policy** names other controllers and checks no signature. It asks
  for the output it names among the inputs. A policy that wants a
  signature names a sigscheme.

Every path of names ends in a controller that names nothing: a
sigscheme, or a policy that names nothing. The closed policy of
[kaa-policy-closed](../../policy-closed/README.md) is such a policy. It
refuses every transaction, so its output never moves
(`the_closed_policy_is_one_output_and_refuses_to_be_spent` in
kaa-policy-closed). It is the building block that closes something
for good:

- A slot of a policy that names a closed policy is closed. The
  recovery policy closes a slot that way
  (`a_controller_that_names_the_placeholder_for_recovery_cannot_take_its_recovery_path`
  in kaa-policy-recovery).
- An account that names a closed policy can never move again
  (`an_account_that_names_the_closed_policy_never_moves_again` in
  kaa-policy-closed). Neither can an account that names a recovery
  policy whose two slots both name closed policies. That follows from
  the tests of the two paths, and no test runs both slots closed.
- What such an account holds stays where it is: the coins at its
  address, and its tokens, because a token of an account moves only
  beside the account ([tokens.md](tokens.md)). No test holds a token
  there.

That is a burn. Nothing on chain tells a closed policy from any other
controller, and neither do the libraries: see
[A wrong name is not caught](#a-wrong-name-is-not-caught).

Write the two as separate types and neither needs to know the other.
The sigscheme signs the whole transaction, so it covers every policy
without reading one. A policy asks for a covenant ID, so any sigscheme can
stand behind it. The same sigscheme serves an account that names it
directly, with two scripts beside a coin, and an account that names a
policy in front of it. For that, a sigscheme's script must not fix the
input it stands at. It stands right after the account when the account
names it, and behind the policies otherwise. It finds its successor by
its binding in every place, and a witness that says where the account
stands holds in every place too, when the account ID read there is
signed.

In the library the two meet in [`Policy`](../src/framework.rs) and in
the spend builder, [`Spend`](../src/spend.rs), which every signing
library of this workspace shares. A `Policy` is the policy's output, the
complete script that spends it, and the script of its successor. A
policy's witness holds no signature, so it is known before anything is
signed. The crate of a policy makes its `Policy`, and the builder lays out the
account and the policies in the transaction the sigscheme signs: the first
policy right after the account, as the account asks, and the others where
their own rules let them stand. A policy of kaa-policy-recovery on
its spend path holds the input right before it, so the builder puts
such a policy at input 0, in front of the account, or right after an
input that comes back as it was. It refuses a spend that would leave
the policy behind an input that changes, such as an account that moves
(`the_library_refuses_a_policy_that_holds_the_input_before_it_behind_an_input_that_changes`
in kaa-sigscheme-ots).

A policy also says what its crate knows of it: the controller its script
asks for among the inputs (`Policy::asks_for`) and the covenant IDs its
successor names (`Policy::names`). The builder follows each policy to the
one it asks for. It refuses a policy that asks for a controller the spend
does not hold
(`another_key_chain_does_not_open_the_spend_path` in
kaa-policy-recovery), a policy that no account of the spend leads
through to the signing controller
(`a_payment_repairs_nothing_on_the_side`), and two policies that ask for
each other (`a_way_that_goes_round_in_a_circle_is_refused`). What a policy
does not say, the builder cannot read. The policy's own script refuses a
transaction without the output it names, so a signer that must not
waste a key runs the whole transaction before it signs.

It can also read whether the policy comes back under the script it had
(`Policy::changed`). A policy that comes back as it was leaves its
controller as the transaction found it. A policy that comes back changed
does something lasting, and it may be a controller the account does not
lead to at all: a policy's script passes wherever the output it names is
among the inputs. So the builder signs over a changed policy only when its
caller says that the spend is a repair (`a_payment_repairs_nothing_on_the_side`).

Every account that stands as an input is one the caller named: the
spend's own account, or a further account named beside it
(`Spend::beside`), which stands right before the policy it names. One
signature covers several accounts only when the caller names each of
them. An account handed over as a policy is refused, and so is a further
account that names no policy of the path or a policy another account
names
(`one_key_chain_named_by_two_controllers_spends_from_both_accounts_in_one_transaction`
and `a_further_account_is_signed_for_only_as_the_spend_names_it` in
kaa-policy-recovery).

The library checks a layout before anything is signed, and gives a
reason where a script would only fail. `Account::check_paired` takes a finished
transaction and the accounts in it. It refuses an account that is not
followed by the controller it names, and one with no successor, with two,
or with one bound to another input. It finds the successor at any output
(`the_library_refuses_an_account_not_followed_by_the_controller_it_names`).
It refuses two accounts that name one controller, which the scripts
refuse in every order
(`the_library_refuses_two_accounts_that_name_one_controller`).
`Account::enter` refuses an index the transaction does not stand at
(`the_library_refuses_to_enter_an_account_where_the_transaction_does_not_stand`).
A policy says with `Policy::holds_input_before` that its script asks the
input right before it to come back as it was, and `Policy::check_laid_in`
refuses a layout that breaks it: behind an input whose first authorized
output holds another script, behind one that authorizes no output, and
behind one outside every covenant, which authorizes none
(`a_policy_that_holds_the_input_before_it_is_refused_behind_an_input_that_changes`).
Each of these layouts is run in the same tests, and a script refuses it
too, except where the open test type asks nothing.

## A policy: a controller that names another

A controller does not have to hold a key. A policy does what an account
does, one level down: it names another output and asks for it among the
inputs.

| Output | Rule |
| --- | --- |
| The account | spent only beside its controller |
| The policy | spent only beside the output it names, or beside one of several it names, each on a path of its own |
| What it names | verifies whatever it verifies: a signature, or another rule |

A `cov_id` in the policy's state and one line are all it takes:

```
require(spend.co_spent());
```

This buys two things. A transaction carries only the scripts it uses: a
controller with a spend path and a recovery path, each behind an output
of its own, never reveals the recovery script in an everyday spend. And
the parts are separate types. The policy knows nothing about
signatures, and what it names can be replaced without touching the
account or its address.

It costs one input and one output per level: 388 bytes of every
transaction for the fixture in
[`tests/contracts/router.ag`](../tests/contracts/router.ag), measured in
[`tests/router.rs`](../tests/router.rs).
[`kaa-policy-recovery`](../../policy-recovery)
ships this pattern as a type of its own, with a spend path and a
recovery path. Its script fixes no input index, so controllers of it
nest. On its spend path it holds the input right before it, where the
account that names it stands.

Three things to get right:

- **Presence is still not authorization.** A policy checks no
  signature. Rule 1 moves to whatever it names: that output must
  authenticate everything the transaction does, the policy's own
  successor included. A policy that asks for an output which merely
  exists has authorized nothing.
- **Say what each path may change.** A path that leaves the account's
  successor open lets whoever opens that path move the account. The
  fixture holds the input right before it on its spend path, where the
  account stands, and leaves it open on its recovery path.
- **Hold the account by where it stands.** A policy names no account. It
  knows which input is the account it serves only because the account
  names it and stands right before it. A rule about any other input can
  be met by an input that is not the account: a policy that held input 0
  while the account stood elsewhere let the key behind it move the
  account away from the policy
  (`in_the_rejected_design_the_key_chain_that_spends_moves_an_account_away_from_its_recovery_controller`
  in kaa-policy-recovery).
- **Verify every opening.** An account ID leads to a controller, and that
  one to further IDs. Nothing on chain checks what a named ID is the ID
  of. Whoever relies on the account verifies each opening, down to the
  last.

## A wrong name is not caught

A name is a covenant ID held in a state: the controller an account
names, the two outputs a recovery policy names, the account a
coin names. No shipped script checks that a name is right. Every 32
bytes are a possible covenant ID, and a wrong one looks like a right
one, so a list of wrong names would never be complete. The account's own ID freezes the account, because the account
never stands right after itself
(`an_account_that_names_itself_is_frozen`). A recovery policy's
own ID in one of its slots opens that path to anybody
(`a_recovery_that_installs_the_controllers_own_id_opens_that_path_to_anybody`
in kaa-policy-recovery). A wrong name is the mistake of whoever
already holds the authority to write it. They catch it by verifying the
opening behind a name before they write it (rule 3 above).

Zero is the one value that is handled, and only where a script reads the
covenant ID of one input it picks. A coin with no covenant binding reads
as zero there. The binding is optional and easy to forget, so a held ID
of zero would be met by any ordinary coin at that input. The account
reads the covenant ID of the input right after it and never comes to
name zero (`an_account_never_comes_to_name_zero`). The one-time-signature
sigscheme reads the covenant ID of the input its witness points at and
refuses zero there (`an_ordinary_coin_cannot_stand_in_for_the_account`
and `a_controller_acts_for_an_account_in_front_of_it` in
kaa-sigscheme-ots). Where a script asks for a name at any input, with
`co_spent()`, zero is a dead name like any other: no input counts as an
input of covenant zero, so a path that names zero never opens
(`a_path_that_names_zero_opens_for_nothing` in
kaa-policy-recovery). The fixture in
[`tests/contracts/router.ag`](../tests/contracts/router.ag) asks for its
names in the same way and does not refuse zero either. A recovery that
installs zero passes, and the path that names it does not open again
(`installing_zero_closes_a_path_of_the_router_like_any_dead_name` in
[`tests/router.rs`](../tests/router.rs)).

All of this holds for scripts. The libraries, which run off chain, are
held to another rule. The owner of this work stated it so: "We should
only avoid mistakes for developer errors in on-chain code, but the
signing libraries that dont run in scripts or these kind of things
should guard against all possible mistakes." So a script carries no
rule against a developer's mistake except zero at an input it picks,
and a library refuses, before anything is signed, every mistake it can
detect from what it is handed. It still trusts what a wallet hands it
about the chain: coins, amounts and the transactions that created them.
Of names, the libraries refuse:

- An account that would name itself, and one that would name zero:
  `Account::next` refuses both
  (`an_account_that_names_itself_is_frozen`, and
  `the_key_points_the_account_at_another_controller` in
  kaa-sigscheme-ots).
- A coin of account ID zero: `Kit::address_script` and everything
  derived from it refuse it
  (`the_receive_address_depends_on_the_account_id_alone`).
- A recovery policy that names zero, one output in both slots,
  or itself: its library opens none, takes no opening of one, and makes
  no recovery policy that installs one
  (`a_path_that_names_zero_opens_for_nothing`,
  `one_output_in_both_slots_opens_both_paths`,
  `a_recovery_that_installs_the_controllers_own_id_opens_that_path_to_anybody`
  and `a_policy_is_made_only_of_a_controller_that_is_what_it_says` in
  kaa-policy-recovery).
- In the spend builder, an account that comes back naming another
  account of the spend, and a policy that comes back changed naming one,
  as far as the policy's library says what it names
  (`a_further_account_is_signed_for_only_as_the_spend_names_it` and
  `a_repair_that_names_an_account_of_the_spend_is_refused` in
  kaa-policy-recovery).

What a name leads to outside the spend is not known to a library. A
name that is the ID of some other output, or of nothing, passes all of
them, and verifying the opening behind it stays the job of whoever
writes it.

That includes the ID of a closed policy. The libraries name a
controller by its covenant ID (`AccountState::naming`, `Account::next`,
`Spend::next_controller`), so they cannot tell that an ID belongs to a
closed policy. `Account::next` refuses only the account's own ID and
zero (the tests above), and no library guards against a closed policy.
Whoever writes that name closes the account for good.

## Things that go wrong

Found while building the prototype of this framework and its first type.
Each is a mistake a type can make, not one the framework can prevent.

- **Zero is a covenant ID.** `OpInputCovenantId` returns zero for every
  ordinary coin. A check like "input 2 carries the ID I hold" passes for
  any coin if the held ID is zero. Refuse zero wherever a held ID is
  compared with the covenant ID of one input.
- **Reading a place.** The output at some index is whatever the
  transaction puts there. No script of this workspace says where a
  successor stands, so a type that reads "the output with the account's
  index" reads whatever stands there. Read a successor through its
  binding instead: `OpAuthOutputIdx(input, 0)` gives the output bound to
  that input under the covenant ID it carries, and nothing else
  (`the_engine_finds_for_an_input_only_the_outputs_bound_to_it_under_its_own_covenant_id`).
  The signing hash covers each output's binding as well as its place:
  for a transaction of version 1, which the library builds, the
  engine's signing hash writes every output, in the order of the
  outputs, with its authorizing input and its covenant ID (`hash_output`
  in kaspa-consensus-core 2.1.0). A one-time-signature sigscheme refuses
  a binding added or taken away after signing, and two successors
  exchanged
  (`covenant_bindings_cannot_be_added_or_removed` and
  `outputs_cannot_be_added_removed_or_reordered` in kaa-sigscheme-ots).
- **Appended inputs.** If anything may follow the signed inputs, then
  what may follow must be closed: key-locked coins only. A check that
  stops after a fixed number of appended inputs is a hole one input wide.
- **A decoy successor.** A type that authenticates "some output holds
  the account script naming C" without fixing which output can be shown
  a decoy while the real successor names something else. The output bound
  to the account's input is the real one. A decoy at the account's index
  does not fool a policy that reads the successor by its binding
  (`with_a_decoy_at_the_accounts_index_the_pin_holds_the_real_successor`
  in kaa-policy-recovery).

## Building a type with this crate

A type's own crate depends on `kaa-account` and compiles its own app.

```rust
let framework = Framework::compile(build_dir)?;          // account + address
let my_type = argent::build_file("contracts/my_type.ag", build_dir)?;
let kit = framework.kit(&[&my_type])?;                    // one builder over all three
```

| Step | Use |
| --- | --- |
| Describe your controller | Implement [`Controller`](../src/controller.rs): its state, actor and artifact. It then has `script`, `genesis`, `verify_genesis`, `check`, `check_named_by` and `successor`, and `check_state` refuses a state it must never hold |
| Open a controller | `Controller::genesis`, which uses [`Kit::launch`](../src/framework.rs) with the type's actor and state |
| Verify it | `Controller::verify_genesis`, which uses [`verify_singleton_genesis`](../src/genesis.rs) with the controller's script |
| Open the account that names it | `Account::genesis`, then `Account::verify_genesis` |
| Sign for the account, if your type is a sigscheme | Implement [`SigScheme`](../src/spend.rs): the message made from the signing hash, the witness arguments, and the type's own checks. `Account::spend` then starts a [`Spend`](../src/spend.rs): set the path, the repair switch, further accounts, coins, outputs, transfers and lock time, and finish into `unsigned`, `signing_hash`, `message`, `assemble` or `prove`. Every check runs before a signing hash leaves it. `Signer` adds `Spend::sign` for a type whose key the library holds |
| Stand on the way to a sigscheme, if your type is a policy | Hand out a [`Policy`](../src/framework.rs): its witness, the script of its successor, and what it asks for and names (`Policy::asks_for`, `Policy::names`) |
| Build a transaction by hand | `Account::begin`: the account as input 0 and its successor as output 0. `Account::enter` puts the account at another input, and its successor, bound to that input, as the next output. `TxContext::actor_input` and `actor_output` add the controller, `TxContext::input` with a policy's witness and `Policy::created` add a policy. The outputs may stand in any order |
| Find a successor | `Coin::continued` and `Coin::continued_at`: the one output bound to an input under its covenant ID, at any index. `Account::successor`, `Controller::successor` and `Policy::successor` use it |
| Check your own output | `Coin::check_live`, `Coin::continued` |
| Check the layout before signing | `Account::check_paired` for the accounts, `Account::check_input` for one, `Policy::check_laid_in` for each policy |
| Add coins | `Kit::check_coins`, `Kit::address_input` |
| Add token transfers | `Framework::kit_holding` for the kit, then `Transfer::check_all`, `Transfer::append_inputs`, `Transfer::append_outputs` |
| Commit to the account's successor | `Account::created`: the successor bound to the account's input, as an output description |
| Commit to token inputs and outputs | `Transfer::coins`, `Transfer::created` |
| Run and measure | `vm::execute`, `vm::Measurement` |
| Build what the runtime refuses | `framework::entry_witness`, for tests of refusals |

The actor of a type in a kit is named `<app in snake case>::<Actor>`.

## Testing a type

The tests of this package use an *open* type that checks nothing
([`tests/contracts/open.ag`](../tests/contracts/open.ag)). What holds
with an open controller is the framework's. Everything else is yours, and
needs tests of your own:

- **Tamper tests.** Take a validly signed transaction and change one
  thing: an amount, a payee, an added input, an added output, the
  account's successor. Each must be refused by your script. If accounts
  of your type may hold tokens, include a token output sent to somebody
  else and a token input that somebody appends.
- **Replay tests.** The same signature on the controller's next state, on
  another controller with the same key, on another account that names the
  same controller.
- **Necessity tests.** Remove one `require` at a time from a copy of your
  contract and show a transaction that now gets through.
  [`tests/necessity.rs`](../tests/necessity.rs) does this for the
  framework. A rule nobody can show an attack for is worth a second look,
  in both directions.

## Checklist

- [ ] Every entry authenticates every input and output it does not prove
      harmless, the account's successor and every token output included.
- [ ] The signed message names the account and the controller.
- [ ] Every tagged hash has one tag of its own, one byte, spelled only
      in the one Rust function and the one Argent function that make the
      hash. Every key derivation domain carries the package's full name.
- [ ] Every entry returns exactly one successor of the same actor, in an
      app with that one actor.
- [ ] Wherever the script compares a held ID with the covenant ID of one
      input, that ID cannot be zero.
- [ ] The type says who may move the account, and what happens when keys
      are lost.
- [ ] The controller's opening is verified before its ID is written into
      an account. If the controller is a policy, so is the opening of
      every output it names, and each of those authenticates the whole
      transaction.
- [ ] Tamper, replay and necessity tests exist and pass.
