# Open questions

What is undecided in the framework. Questions about one controller
belong to its crate.

## 1. No way out past the controller

An account follows its controller and nothing else. If the controller's
keys or state are lost, or it turns out to be flawed, the framework
offers nothing: recovery is a policy above the sigscheme, or there is
none.

Any rule in the account that overrides the controller would be a second
controller, with keys of its own, in the one script that is meant to
have none. Whether a minimal, generic way out exists that does not
become that is open. None is known.

## 2. Several signers in one transaction

Several accounts act in one transaction, each right before its own
controller. The spend builder lays out several accounts only when one
signature covers them all (`Spend::beside`). Accounts whose controllers
each sign are built by hand: the library checks such a layout
(`Account::check_paired`) but does not make one. Who lays out such a
transaction, who pays its fee, and in which order the controllers sign
are not settled.

One account pays another by a payment to its address. A credit that
both accounts verify in the same transaction, as kaspa-ots-chain's
vaults do at `1ceab42`, has no counterpart here.

## 3. Key chains shared by several accounts

Two accounts that name one controller never act in one transaction.
Further down, sharing works: one key chain named by two policies moves
both accounts under one signature, when the caller names both. Each
policy still holds its own account. Whether one key chain for many
addresses is a feature or a hazard is not settled. A wallet should at
least know about it: anyone can open a genuine account that names
somebody else's controller.

## 4. Tokens

- **A controller cannot recognize every token script.** So it signs
  every input and output, or proves the inputs it does not sign
  harmless. No rule is known that names what is harmless without naming
  a script form, as "locked by a plain key" does.
- **Two identifiers of the same length.** The account ID and the script
  hash in the address are both 32 bytes, and tokens sent to one under
  the other's scheme are lost. A text form of an account ID that cannot
  be mistaken for an address, and that a wallet turns into the address,
  is not defined. KCC-2 defines the schemes and their bytes, and no text
  form.
- **Which token programs to trust.** A covenant ID does not say which
  program runs under it. Where a wallet gets a token's program from, and
  how it learns which outputs name the account, is not addressed.
- **Many small token outputs.** The reference program merges three
  outputs at a time. Under a sigscheme whose keys sign once, each merge
  costs a key, and anybody can send an account small outputs.
- **Borrowed receive.** An output open to it can be replaced by anybody
  between signing and confirmation. The library lets a sigscheme refuse
  such inputs. Whether an account can use the feature safely at all is
  not worked out.

## 5. The opening is verified off chain

Nothing on chain ties an account ID to a genuine account. A wallet
verifies the opening and pins the ID. A light client handed an address
has no cheap proof that it belongs to a well-formed account. Whether a
commitment in the address could carry one is open.

## 6. Static addresses

A separate research track proposes consensus support for addresses that
stay fixed while the script behind them changes. The framework reaches a
fixed address with today's covenant rules, by keeping the address script
constant and moving the logic behind an ID. With static addresses in
consensus, the address script may become unnecessary. Nothing here
assumes they exist.

## 7. The reserve

The account keeps the value it was opened with, and storage mass
penalizes small outputs, so the reserve is a cost of entry. The smallest
practical reserve has not been studied.
