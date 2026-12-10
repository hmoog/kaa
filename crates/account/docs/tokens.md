# Tokens

How an account holds and moves KCC-20 tokens.

> **What this rests on.** The token in every test is the KCC-20 reference
> implementation's public-mint program, from the submodule
> `upstream/kcc20-reference` at commit `27f8403`. It is its authors' reference
> implementation of a draft standard. Nobody reviewed it for this
> project, and nothing here is a claim about any deployed token.
> Everything below was checked by running Rusty Kaspa's script engine
> locally with covenant rules on, the token's own script included. No
> transaction was submitted to a node.

## In one paragraph

An account holds tokens under its account ID. A KCC-20 token output
names its owner by one of the authority schemes of KCC-2, and one of
them is a covenant ID: the token moves when an output of that covenant
is among the inputs. The account ID is a covenant ID, so an account is
such an owner as it is, and the token needs to know nothing about
accounts. The framework's two scripts are unchanged and no script was
added: tokens are library code only ([`src/kcc20.rs`](../src/kcc20.rs)).
The token verifies no signature for an account. It asks for the account,
the account asks for its controller, and what the controller then
requires is its type's business.

A sender who has only the account's KAS address can name that as the
owner instead. The account holds and moves such tokens as well, with
one more input.

![One transaction of an account that moves KAS and KCC-20 tokens](images/tokens.svg)

## The two owner forms

| | By account ID (default) | At the address |
| --- | --- | --- |
| KCC-2 scheme | `covenant-id/v1`, number `0x04` | `p2sh/v1`, number `0x03` |
| The token's owner field | The account ID | The script hash in the account's receive address |
| What the token asks for | An input of that lineage: the account output | An input locked to that script: a coin at the account's address |
| What a sender needs | The account ID | The address |
| A KAS coin among the inputs | Not needed | Needed |
| Who requires whom | token → account → controller | token → coin → account → controller |
| In the crate | `TokenState::held_by` | `TokenState::held_at` |

**Why the account ID is the default.** It is what the account is.
KCC-2 has this scheme for an owner that is a covenant: "the program and
state within a lineage may evolve while its Covenant ID remains stable".
An account whose controller, keys or type change is that case. The
token asks for the account and nothing stands between them.

KAS is held the same way. A KAS output has no owner field, so the
framework's address script states the same rule, that the account is
among the inputs, and the receive address is the hash of that script.
The address is the account ID in the form a KAS output can carry. A
token output can carry the ID itself.

**Why the address form is there.** A sender may have nothing but the
address. A token wallet that is given an address writes the script hash
in it as the owner, and nothing can stop that deposit. Nothing needs
to: `Kit::address_commitment` gives the 32 bytes such an output
names, and the account moves it.

The price is that a transaction which moves such tokens needs one of the
account's coins at the address among its inputs, for the token to point at. Any
coin will do, of any size, whoever paid it in. An account that holds
tokens at its address and not one KAS coin cannot move them until
somebody pays the address. Anybody can.

Both forms can be held and moved together. Anybody who has the account
ID derives the address from it (`Kit::receive_address`). The address is a
hash, so the ID cannot be read back from it.

KCC-2 also says what this framework asks of every type: "participation
is only the minimum approval condition", and a covenant that lets
itself be spent beside anything approves nothing. The account is spent
only beside its controller, and the controller's type has to
authenticate what the transaction does. See
[what it leaves to the type](#what-the-framework-guarantees-and-what-it-leaves-to-the-type).

## Receiving

A deposit is an ordinary KCC-20 transfer, or a mint, with the account in
the owner field. Neither the account, nor its controller, nor any of its
coins is in the transaction
(`tokens_reach_an_account_without_the_account_taking_part`).

KCC-20 also has *borrowed receive*: an output can be left open so that a
sender may spend it and return it with more tokens in it. The two
constructors above close it. An account can hold open outputs, and a
sender can top one up without the account
(`a_sender_tops_up_the_accounts_tokens_without_the_account`). But a
top-up replaces the output: a transaction of the account that was built
to spend the old one can no longer confirm. A type whose keys sign only
once must not sign for such an input.
`Transfer::check_closed_to_borrowing` is the check for that, and a type
calls it or does not.

This crate does not find tokens. A caller supplies each token output with
the state it holds (`TokenCoin`), learned from the transaction that
created it: an output's script is a hash, and the state is not readable
from the output alone.

## Moving

Tokens move inside a transaction of the account. The helpers put the
token inputs in one run, transfer by transfer, and the token outputs
wherever the caller appends them. Most tests here and the first type use
this layout, with the account at input 0. The account may stand further
back, its controller right after it, and the tokens move with it in the
same way (`tokens_move_with_the_account_away_from_input_0`):

| Place | What stands there |
| --- | --- |
| Input 0, input 1 | The account and its controller |
| Next inputs | The coins at the account's address |
| Next inputs | Token inputs, transfer by transfer |
| Output 0 | The account's successor |
| Output 1 | The controller's successor |
| Next outputs | Whatever else the transaction pays |
| Last outputs | Token outputs, transfer by transfer |

No script asks for these output places. Every successor is the one
output bound to its input, wherever it stands, and the outputs may come
in any order (`Spend::output_order` of the spend builder). The token
asks one thing of them: its leader admits every output under the
token's ID, at most three, and checks the k-th of them, in the order of
the outputs, against the k-th new state of its transfer. So the token
outputs may stand anywhere among the others, in the order of their
transfer. The spend builder refuses an order of the outputs that
changes that order, before anything is signed, and the token's leader
refuses such a transaction signed by hand
(`token_outputs_stand_anywhere_in_the_order_of_their_transfer` in
kaa-sigscheme-schnorr-masked).

A `Transfer` is the token outputs of one token that go in and the ones
that replace them. The inputs have two roles, which a token's
configuration file names as its `transfer` and `delegator` entrypoints:

- The **first input leads**. It runs the token's `transfer` entry, where
  the token's rules are checked once: amounts are conserved, every new
  state is well formed, the owner agrees. Its witness holds the new
  states and a path byte. It admits every token output to the token's
  lineage.
- The **other inputs delegate**. Each runs `transfer_delegator`, which
  checks only that its own owner agrees.

"The owner agrees" is nothing at all in the witness of a token held by
account ID: the token's script looks for the account itself. For a token
held at the address it is one byte: the index of an input locked to the
address. `Layout` tells the helpers where the first token input sits and
which coin to point at.

**No token witness holds a secret.** The program, the new states, a path
byte and an index: anybody can write all of it. What keeps a token where
it is, is what the pointed-at input asks for.

A transaction holds at most one transfer per token, because a token's
rules run once per transaction. Several tokens can move in one
transaction, each with a transfer of its own.

| Step | Use |
| --- | --- |
| A kit that knows the token program | `Framework::kit_holding` |
| Tell a signer early what the scripts would refuse | `Transfer::check_all` |
| Refuse inputs and kept outputs that are open to borrowing | `Transfer::check_closed_to_borrowing` |
| Add the token inputs and outputs to a transaction | `Transfer::append_inputs`, `Transfer::append_outputs` |
| The token outputs as output descriptions, for a type that signs outputs | `Transfer::created` |
| The spent token outputs, for a type that signs inputs | `Transfer::coins` |

## What the framework guarantees, and what it leaves to the type

Shown with a controller that checks nothing, so that each property is
the token's, the coin's or the account's:

| The framework and the token give | Test |
| --- | --- |
| Tokens arrive without the account taking part, in both forms. | `tokens_reach_an_account_without_the_account_taking_part` |
| Tokens at the address move beside any coin of the account, and beside nothing else. | `tokens_at_the_address_move_beside_a_coin_there` |
| Tokens held by covenant ID move beside the account output. | `tokens_held_by_covenant_id_move_beside_the_account` |
| Every attempt to move them without the account beside the controller it names is refused: alone, beside another account, beside a coin somebody paid in, beside the account with another controller or with none. | `a_token_does_not_move_without_its_account` |
| That rests on one rule of the address and one of the account. Without either, the tokens leave. | `a_tokens_safety_rests_on_one_rule_of_the_address_and_one_of_the_account` |
| The token's own rules hold inside a transaction of the account. | `the_token_keeps_its_own_rules` |

**The type decides everything else**, and here that is most of what
matters:

- **Who may move the tokens.** With an open controller anybody does:
  `under_the_open_type_anybody_moves_the_tokens` sends an account's
  tokens to a stranger with no signature in the transaction.
- **Where they go.** A token's rules say that amounts are conserved. They
  do not say to whom. The new owners are in the token outputs' scripts,
  so a type fixes them by authenticating every output: value, covenant ID
  and script.
- **That nothing rides along.** A token of the account is released by the
  account's presence, like a coin. If a type lets inputs join that it
  did not authenticate, one of them can be a token of the account.
- **Whether open outputs are acceptable**, as above.

[types.md](types.md#when-the-account-holds-tokens) puts this as rules for
a type.

## The token program is somebody else's

A covenant ID does not say which program runs under it. A wallet takes
the program for a token from a source it trusts, and `Transfer::check_all`
compares each token input's script with the one that program gives for
the stated state.

| | What it does |
| --- | --- |
| `Token::load` | Reads the artifact a token publishes, as it is. Nothing is compiled. |
| `Token::rebuild` | Compiles the token's source and uses the result only if every script in it is the published one byte for byte. |

The pinned Argent runtime refuses the reference token's published
artifact with a fingerprint mismatch on the token's interface, although
the scripts in it are exactly what the pinned compiler produces. The
receipts never reach the chain and the scripts do, so `rebuild` compares
the scripts. A source that compiles to anything else is refused
(`the_token_is_the_published_reference_program`).

What a token program can do to an account, by reasoning and not by test:
its script runs in the token's own inputs. It cannot release a coin,
the account or another token, because none of those asks the token for
anything. It can make its own tokens unmovable.

## What it costs

Measured with the reference program by
`a_token_transfer_costs_what_the_token_program_costs` in
[tests/costs.rs](../tests/costs.rs), which pins these numbers. Another
token costs what its own program costs.

| | Witness bytes | Script units |
| --- | ---: | ---: |
| The token program's script | 4,031 | |
| Leading token input, held at the address, one new state | 4,154 | 26,324 |
| Leading token input, held by covenant ID, one new state | 4,153 | 26,192 |
| Each further token input, held at the address | 4,040 | 36,983 |
| Each further token input, held by covenant ID | 4,040 | 36,855 |

| | Transaction bytes |
| --- | ---: |
| One token input and one token output, added to a transaction of the account | 4,295 |
| Each further token output | 193 |
| Each further token input | 4,094 |

Every token input carries the whole program in its witness. A
transaction of the account with one coin is 811 bytes without tokens and
5,106 with one token output moved (compute mass 1,921 and 6,786,
transient mass 20,424 with the token). With the fixture's amounts, 2 KAS
in the account and in the controller and 1 KAS in each token output,
storage mass is 48,353 and sets the default relay fee floor at 4,835,300
sompi. Storage mass depends on how much each output holds, so that last
number says little about other amounts. The controller in these
measurements is of the open type and costs next to nothing.

## Limits

- **One token program, not reviewed here.** Everything was run against
  the KCC-20 reference implementation only. KCC-20 is a draft standard.
- **Local execution only.** No node, no mempool, no reorganizations.
- **A coin is needed for tokens at the address.** See above. Tokens
  that name the account ID do not need one.
- **A wrong pairing burns tokens.** A sender who writes the account ID
  under `p2sh/v1`, or the address's script hash under `covenant-id/v1`,
  creates tokens nobody can move. That is true of every KCC-2 scheme, and
  nothing here can catch it for the sender. Both values are 32 bytes, so
  whatever shows an account's identifiers must say which is which.
- **The token's own limits apply.** The reference program moves at most
  three token inputs to at most three outputs in one transfer. An account
  that received many small outputs merges them three at a time, and each
  merge is a transaction of the account.
- **A token output's KAS is not the token's to guard.** On an ordinary
  transfer the reference program does not look at the sompi its outputs
  carry. The KAS in a token output goes wherever the transaction puts it.
  Under a type that authenticates every output's value, that is the
  owner's decision. `Transfer::check_all` refuses a token output with no sompi,
  which is the library's rule and not the script's.
- **Anybody can create token outputs that name an account.** Deposits
  need no consent. Which token programs a wallet knows, and which
  outputs it shows, is the wallet's decision.
- **Open outputs can be replaced under a signer's feet.** See Receiving.
- **Four inputs are not refused by the script here.** A transfer with a
  fourth token input is refused by `Transfer::check_all` and by the Argent
  runtime, which will not lay it out. The bound inside the token's script
  was not exercised.
