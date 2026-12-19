# Tokens

How an account holds and moves KCC-20 tokens. The token in every test is
the public-mint program of the KCC-20 reference implementation, the
submodule `upstream/kcc20-reference` at commit `27f8403`: its authors'
reference implementation of a draft standard. Nothing here is a claim
about a deployed token.

## How an account holds tokens

A KCC-20 token output names its owner by one of the authority schemes
of KCC-2, and one of them is a covenant ID: the token moves only in a
transaction with an input of that covenant. The account ID is a covenant
ID, so an account is such an owner as it is. The token knows nothing
about accounts, and the account's two scripts know nothing about tokens:
tokens are library code only, in kaa-devkit-argent
([`src/kcc20.rs`](../src/kcc20.rs)).

The token checks no signature for the account. It asks for the account,
the account asks for its controller, and the controller authenticates
every output, token outputs included
([controllers.md](../../../core/account/docs/controllers.md#1-it-authenticates-everything-the-transaction-does-with-what-the-account-holds)).
KCC-2 asks the same of an owner that is a covenant: "participation is
only the minimum approval condition".

![A transaction of an account that moves KAS and KCC-20 tokens, and which script checks what](../../../core/account/docs/images/tokens.svg)

## Two owner forms

| | By account ID | At the address |
| --- | --- | --- |
| KCC-2 scheme | `covenant-id/v1`, number `0x04` | `p2sh/v1`, number `0x03` |
| The token's owner | The account ID | The script hash in the account's address |
| What the token asks for | An input of that covenant: the account | An input locked to that script: a coin at the address |
| What a sender needs | The account ID | The address |
| Requires a coin in the spend | No | Yes |
| In the library | `TokenState::held_by` | `TokenState::held_at` |

**The account ID is the default.** It is what the account is, and KCC-2
has this scheme for exactly this case: "the program and state within a
lineage may evolve while its Covenant ID remains stable". The token asks
for the account, and nothing stands between them.

**The address form is for a sender who has only the address.** A token
wallet given an address writes the script hash in it as the owner, and
nothing can stop that deposit. `RedeemScript::script_hash` of the address
gives the 32 bytes such an output names, and the account moves it. The price: a spend
that moves such tokens needs one of the account's coins at the address
among its inputs, for the token to point at. Any coin does, of any size,
whoever paid it in.

Both forms are held and moved together. The ID and the script hash are
both 32 bytes, and each is right under one scheme only: tokens sent to
one under the other's scheme can be moved by nobody. Whatever shows an
account's identifiers to a sender says which is which.

## Receiving

A deposit is an ordinary KCC-20 transfer, or a mint, with the account
as the owner. Neither the account, nor its controller, nor a coin is in
the transaction.

KCC-20 also has borrowed receive: an output can be left open, so that a
sender may spend it and return it with more tokens. `held_by` and
`held_at` close it. A sender can still top up an open output the account
holds, without the account. The top-up spends the output and creates
another, so a spend signed over the old one cannot confirm. A sigscheme whose
keys sign once must not sign for such an input:
`Transfer::check_closed_to_borrowing` is the check, and its library calls
it.

The library does not find tokens. A wallet supplies each token output
with the state it holds (`TokenCoin`), learned from the transaction that
created it: an output's script is a hash, and the state cannot be read
from the output alone.

## Moving

A `Transfer` is the token outputs of one token that a spend takes, and
the token outputs that replace them. Its inputs have two roles, which a
token's configuration names as its `transfer` and `delegator` entries:

- The **first input leads.** The token's rules run there, once: amounts
  are conserved, every new state is well formed, the owner agrees. Its
  witness holds the new states and a path byte, and it admits every token
  output to the token's lineage.
- The **other inputs** run the `delegator` entry, which checks only that
  their own owner agrees.

"The owner agrees" is nothing in the witness of a token held by account
ID: the token's script looks for the account itself. For a token held at
the address it is one byte, the index of a coin at the address. No token
witness holds a secret. What keeps a token where it is, is what that
input asks for.

A transaction holds at most one transfer per token, because a token's
rules run once per transaction. Several tokens move in one transaction,
each with a transfer of its own. The token inputs follow the coins. The
token outputs stand anywhere among the outputs, in the order of their
transfer: the leader checks the k-th output under the token's ID against
the k-th new state. A spend signs no order of the outputs that changes
that order.

| To | Use |
| --- | --- |
| Say which token a transfer moves | `Transfer::token`, an `Arc<Token>`: every transfer of one token shares one program |
| Learn early what the scripts would refuse | `Transfer::check_all` |
| Refuse inputs and kept outputs open to borrowing | `Transfer::check_closed_to_borrowing` |
| Move tokens in a spend | `Spend::transfers` |
| Lay a transfer into a transaction by hand | `Transfer::append` |
| Commit to the token outputs | `Transfer::created` |

## The token program is somebody else's

A covenant ID does not say which program runs under it. A wallet takes
the program for a token from a source it trusts, and
`Transfer::check_all` compares each token input's script with the one
that program gives for the stated state. `Token::load` reads the
artifact a token publishes, as it is, and compiles nothing.
`Token::load_with` takes the token's program compiled from its source,
and uses it only if every script in it is the published one, byte for
byte. It reads and compares scripts, which reach the chain. The rest of
an artifact is in the format of the Argent that built it, and the
pinned Argent does not read the reference token's.

A token's script runs only in the token's own inputs. Nothing the
account holds asks a token for anything. So, by reasoning
([security.md](../../../core/account/docs/security.md#not-verified)), a token program can make its
own tokens unmovable, and nothing else.

## What it costs

Measured with the reference program and pinned by `tests/costs.rs`.
Another token costs what its own program costs. Every token input
carries the whole program in its witness.

| | Witness bytes | Script units |
| --- | ---: | ---: |
| The token program's script | 4,031 | |
| Leading token input, held by account ID, one new state | 4,153 | 26,192 |
| Leading token input, held at the address, one new state | 4,154 | 26,324 |
| Each further token input, held by account ID | 4,040 | 36,855 |
| Each further token input, held at the address | 4,040 | 36,983 |

| | Transaction bytes |
| --- | ---: |
| One token input and one token output, added to a spend | 4,295 |
| Each further token output | 193 |
| Each further token input | 4,094 |

A spend with one coin is 740 bytes without tokens and 5,035 with one
token output moved. Its controller is an open controller, which adds
next to nothing.

## Evidence

The tests are in [`tests/kcc20.rs`](../tests/kcc20.rs) and
[`tests/costs.rs`](../tests/costs.rs). Every controller in them is an
open controller, which checks nothing.

| Property | Test |
| --- | --- |
| The token program in use is the one the reference publishes, script for script. | `the_token_is_the_published_reference_program` |
| Tokens reach an account in an ordinary transfer or mint, without the account, its controller or a coin. | `tokens_reach_an_account_without_the_account_taking_part` |
| Tokens held at the address move in a transaction of the account, pointed at any one of its coins, and not pointed at anything else. | `tokens_at_the_address_move_beside_a_coin_there` |
| Tokens held by account ID move beside the account, with no coin. | `tokens_held_by_covenant_id_move_beside_the_account` |
| Tokens move with the account away from input 0. | `tokens_move_with_the_account_away_from_input_0` |
| Several token outputs, in both forms, merge in one transfer, and two tokens move in one transaction. | `several_token_outputs_merge_in_one_transaction`, `two_tokens_move_in_one_transaction` |
| A token does not move without its account beside the controller it names. | `a_token_does_not_move_without_its_account` |
| The token's own rules hold inside a transaction of the account, and `Transfer::check_all` gives the reason first. | `the_token_keeps_its_own_rules` |
| A sender tops up an output open to borrowed receive without the account, and `Transfer::check_closed_to_borrowing` refuses such inputs. | `a_sender_tops_up_the_accounts_tokens_without_the_account` |
| Under an open controller, anybody moves the account's tokens anywhere. | `under_an_open_controller_anybody_moves_the_tokens` |
| To a token held by account ID, any input of the account's lineage is the owner. Only the account can be such an input, because the lineage stays one output. | `what_a_token_takes_for_its_account_is_any_input_of_that_lineage`, `the_account_comes_back_as_one_output` |
| A token transfer costs what the token program costs, as [What it costs](#what-it-costs) says. | `a_token_transfer_costs_what_the_token_program_costs` |

## Limits

- **One transfer moves at most three token inputs to at most three
  outputs**, with the reference program. An account that received many
  small outputs merges them three at a time, and each merge is a spend.
- **Tokens at the address need a coin to move.** An account that holds
  such tokens and no coin waits until somebody pays the address. Anybody
  can.
- **A token output's KAS is not the token's to guard.** The reference
  program does not look at the sompi its outputs carry on an ordinary
  transfer. Under a controller that authenticates every output, where it
  goes is the owner's decision. `Transfer::check_all` refuses a token
  output with no sompi, a rule of the library and not of the script.
- **Anybody can create token outputs that name an account.** Deposits
  need no consent. Which token programs a wallet knows, and which outputs
  it shows, is the wallet's decision.
