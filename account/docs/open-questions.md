# Open questions

What is undecided or unsolved in the framework. Questions about a
particular type belong to that type's package.

## 1. There is no way out past the controller

An account follows its controller and nothing else. If a controller's
keys are lost, its state is lost, or its type turns out to be flawed, the
framework offers nothing. Recovery is a rule of the type, or there is
none.

This is deliberate: any rule in the account that overrides the
controller is a second controller, with its own keys and its own type
questions, in the one script that is supposed to have none. The open
question is whether a minimal, generic escape exists that does not
become that. None is known.

## 2. Several accounts in one transaction

Closed in part. The account no longer stands at input 0. It stands at
any input, the controller it names stands at the input right after it,
and its successor at the output with the index of its own input
(`the_account_stands_at_any_input_with_its_controller_right_after_it`).
The one-time-signature controller reads the index of its account from
its witness and signs the account ID it finds there, so a witness that
points at another input fails the signature
(`the_witness_says_where_the_account_stands_and_the_signature_holds_it_there`
in kaa-controller-ots). The recoverable controller on its spend path
holds the input right before it, where the account that names it
stands. Two accounts with controllers of their own pay in one
transaction, and each signature is needed
(`two_accounts_with_controllers_of_their_own_pay_in_one_transaction`
in kaa-controller-ots).

Why the account and its controller stand together, and not just in the
same transaction: a first design let the account ask for its controller
anywhere among the inputs and left the recoverable controller's spend
path holding input 0. Then the key chain named for spending put a coin
or the recoverable controller itself at input 0, where it comes back as
it was, put the account behind it, and moved the account to a
controller of its own choosing in one transaction. Every input passed,
and the recovery controller had no say over the account afterwards
(`in_the_rejected_design_the_key_chain_that_spends_moves_an_account_away_from_its_recovery_controller`
in kaa-controller-recoverable). An index of the account in the witness
of the spend path does not close it, because the key chain writes that
witness (`an_index_of_the_account_in_the_witness_of_the_spend_path_does_not_close_it`).
A controller that holds no key names no account. It knows which input
is the account it serves only by where it stands: right after the
account that names it. The shipped scripts refuse each of these moves
(`the_shipped_scripts_refuse_each_of_these_moves`), and the shipped
account beside the old spend path does not
(`with_the_shipped_account_the_rule_about_input_0_does_not_hold_an_account_behind_a_coin`).

Still open:

- **No library builds a transaction in which several controllers
  sign.** The spend builder lays out several accounts only when one
  signature covers them all: further accounts the caller names, each
  right before the step it names (`Spend::beside`,
  `one_key_chain_named_by_two_controllers_spends_from_both_accounts_in_one_transaction`
  in kaa-controller-recoverable). Accounts with controllers of their
  own, each signing, the tests build by hand. The library checks such
  a layout (`Account::check_paired`, which refuses two accounts that
  name one controller, and `Account::check_input`), but does not make
  one. Who lays out such a transaction, who pays its fee, and in which
  order the controllers sign are not settled.
- **A credit that both accounts verify.** One account pays another by a
  payment to its address. kaspa-ots-chain's vaults can verify a credit
  in the same transaction, because each vault holds its own balance and
  computes its own debit. Nothing here does.

## 3. Controllers shared by several accounts

Nothing stops two accounts from naming the same controller. It works if
the type's signed message names the account. Then one key state serves
both, a spend of one advances the state for both, and whoever can move
one can move the other. A wallet should at least know about it: anyone
can open a genuine account that names somebody else's controller.

A controller that the accounts name directly acts for one of them per
transaction. Each account asks for it right after itself, and a
controller is one output, at one input. In every order of the inputs of
a transaction with both accounts, one of them refuses
(`two_accounts_that_name_one_controller_never_act_in_one_transaction`
in kaa-controller-ots). The rejected design of question 2 let one
signature move both
(`in_the_rejected_design_one_signature_moves_two_accounts_that_name_the_same_controller`
in kaa-controller-recoverable).

Sharing further down is not limited that way. Two accounts behind
recoverable controllers of their own, both of which name one key chain
for spending, pay in one transaction under one signature of that chain
(`one_key_chain_named_by_two_controllers_spends_from_both_accounts_in_one_transaction`
in kaa-controller-recoverable). Each controller still holds its own
account in place. A key chain that one controller names for spending
and another names for recovery moves the second account in a payment of
the first, under the same signature
(`a_key_chain_named_for_recovery_by_a_second_controller_moves_the_second_account_in_a_payment_of_the_first`).
In both cases the signature covers the whole transaction, so the key
holder signed what both accounts do. The scripts still accept both
transactions. The signing libraries no longer build either unless the
caller names both accounts: the spend builder signs only a transaction
in which every account among the inputs is one the caller named, the
spend's own account or a further one (`Spend::beside`). Without the
second account it refuses the second controller as a step on no
account's way to the signer, and the second account handed over as a
step as an account the spend does not name. Named, both layouts are
built, every input passes, and one signature covers both accounts (the
same two tests, and
`a_further_account_is_signed_for_only_as_the_spend_names_it` in
kaa-controller-recoverable). Whether one key chain for many addresses
is a feature or a hazard is not settled.

## 4. Tokens

Built: an account holds KCC-20 tokens by its account ID, or at its
receive address, and moves them inside its own transactions
([tokens.md](tokens.md)). No script was added for it. It was run against
the KCC-20 reference implementation only.

Open:

- **A type cannot recognize every token script.** So a type must sign
  every input and output, or prove unsigned inputs harmless. A rule like
  "the unsigned inputs are no assets" is not enough, and no rule is known
  that names what is harmless without naming a script form, as "locked by
  a plain key" does.
- **Two identifiers of the same length.** Tokens name the account ID.
  A sender of KAS whose wallet does not know the framework needs the
  address, which is derived from the ID. Both are 32 bytes, and tokens
  sent to the one under the other's scheme are lost. A way to write an
  account ID that cannot be mistaken for an address, and that a wallet
  can turn into the address, is not defined here. KCC-2 defines the
  schemes and their byte encodings, and no text form.
- **Tokens at the address need a KAS asset to move.** A sender who has
  only the address names it as the owner. The asset is then what the
  token points at. Any asset will do and anybody can pay one in, but an
  account that holds only such tokens has to be paid first. Tokens that
  name the account ID do not need it.
- **Which token programs to trust.** A covenant ID does not say which
  program runs under it. The crate compares scripts with a program the
  wallet was given. Where a wallet gets that program from, and how it
  learns which outputs name the account, is not addressed here.
- **Other token standards and other KCC-20 programs.** Nothing but the
  reference program was run. A token whose script reads other inputs or
  outputs of the transaction could interact with a type's layout in ways
  that were not examined.
- **Many small token outputs.** The reference program merges three
  outputs at a time. Under a type whose keys sign once, each merge costs
  a key, and anybody can send an account small outputs.
- **Borrowed receive.** An output open to it can be replaced by anybody
  between signing and confirmation. The crate lets a type refuse such
  inputs. Whether an account can use the feature safely at all, under
  which types, has not been worked out.

## 5. The opening is verified off chain

Nothing on chain ties an account ID to a genuine account. Wallets must
verify the opening transaction and pin the ID. A light client that is
handed an address has no cheap proof that the address belongs to a
well-formed account. Whether a commitment in the address could carry
that is open.

## 6. Static addresses

A separate research track proposes consensus support for addresses that
stay fixed while the script behind them changes. This framework reaches
a fixed address with today's covenant rules by keeping the asset script
constant and moving the logic behind an ID. If static addresses arrive
in consensus, the asset script may become unnecessary. Nothing here
assumes they exist.

## 7. Races

A move to another controller and a spend under the old controller both
spend the same account output, so only one confirms. After a
reorganization the other may. A type whose signatures do not fix the
account's outpoint would allow a signed spend to be replayed across such
a race. The framework cannot prevent a type from making that mistake.

## 8. The reserve

The account and its controller each hold a small reserve that every
transaction returns. Storage mass penalizes small outputs, so the
reserve is a cost of entry. The tests here use 2 KAS each. What the
smallest practical reserve is, and whether a type can let the reserve be
topped up safely, has not been studied.
