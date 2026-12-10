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
tokens are library code only ([`src/kcc20.rs`](../src/kcc20.rs)).

The token checks no signature for the account. It asks for the account,
the account asks for its controller, and the controller authenticates
every output, token outputs included
([controllers.md](controllers.md#1-it-authenticates-everything-the-transaction-does-with-what-the-account-holds)).
KCC-2 asks the same of an owner that is a covenant: "participation is
only the minimum approval condition".

![A transaction of an account that moves KAS and KCC-20 tokens, and which script checks what](images/tokens.svg)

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
nothing can stop that deposit. `Kit::address_commitment` gives the 32
bytes such an output names, and the account moves it. The price: a spend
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
the k-th new state. The spend builder refuses an order of the outputs
that changes that order.

| To | Use |
| --- | --- |
| Make a kit that knows the token program | `Framework::kit_holding` |
| Learn early what the scripts would refuse | `Transfer::check_all` |
| Refuse inputs and kept outputs open to borrowing | `Transfer::check_closed_to_borrowing` |
| Move tokens in a spend | `Spend::transfers` |
| Lay a transfer out by hand | `Transfer::append_inputs`, `Transfer::append_outputs` |
| Commit to the token outputs and inputs | `Transfer::created`, `Transfer::coins` |

## The token program is somebody else's

A covenant ID does not say which program runs under it. A wallet takes
the program for a token from a source it trusts, and
`Transfer::check_all` compares each token input's script with the one
that program gives for the stated state. `Token::load` reads the
artifact a token publishes, as it is, and compiles nothing.
`Token::rebuild` compiles the token's source and uses the result only if
every script in it is the published one, byte for byte.

The pinned Argent runtime refuses the reference token's published
artifact because a fingerprint of its interface does not match, although
its scripts are exactly what the pinned compiler produces. The scripts
are what reaches the chain, so `rebuild` compares the scripts.

A token's script runs only in the token's own inputs. Nothing the
account holds asks a token for anything. So, by reasoning
([security.md](security.md#not-verified)), a token program can make its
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

A spend with one coin is 811 bytes without tokens and 5,106 with one
token output moved. Its controller is an open controller, which adds
next to nothing.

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
