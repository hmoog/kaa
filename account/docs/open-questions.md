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

## 2. One account per transaction

The account is input 0 and its controller input 1. Two accounts cannot
pay in one transaction, and one account cannot pay another by a credit
that both verify in the same transaction. kaspa-ots-chain's vaults can do
both, because each vault holds its own balance and computes its own
debit.

Paying another account is still simple here: it is a payment to that
account's address. What is lost is batching several payers. Relaxing the
fixed places would need another way for a type to know which input is the
account it acts for, and for the account to know which input is its
controller.

## 3. Controllers shared by several accounts

Nothing stops two accounts from naming the same controller. It works if
the type's signed message names the account. Then one key state serves
both, a spend of one advances the state for both, and whoever can move
one can move the other. Whether this is a feature (one key chain, many
addresses) or a hazard is not settled. A wallet should at least know
about it: anyone can open a genuine account that names somebody else's
controller.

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
