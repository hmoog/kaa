# Open questions

What is undecided in the framework. Questions about one controller
belong to its crate.

## 1. No way out past the controller

Any rule in the account that overrides the controller would be a second
controller, with keys of its own, in the one script meant to have none.
Whether a generic way out exists that does not become that is open.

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
vaults do, has no counterpart here.

## 3. Key chains shared by several accounts

One key chain named by two policies moves both accounts under one
signature, when the caller names both. Each policy
still holds its own account. Whether one key chain for many addresses is
a feature or a hazard is not settled. A wallet should at least know
about it: anyone can open a genuine account that names somebody else's
controller.

## 4. Tokens

- **Harmless inputs.** No rule is known that tells a controller which
  unsigned inputs are harmless without naming a script form, as "locked
  by a plain key" does.
- **A text form for the account ID** that cannot be mistaken for an
  address, and that a wallet turns into the address. KCC-2 defines none.
- **Where a wallet gets a token's program**, and how it learns which
  outputs name the account.
- **Many small token outputs**, merged three at a time, under a
  sigscheme whose keys sign once: each merge costs a key, and anybody can
  send them.

## 5. The opening is verified off chain

A light client handed an address has no cheap proof that it belongs to a
well-formed account. Whether a commitment in the address could carry one
is open.

## 6. Static addresses

Consensus support for static addresses, which stay fixed while the
script behind them changes, would make the address script unnecessary.
The framework reaches a fixed address with today's covenant rules.
Nothing here assumes static addresses.

## 7. The reserve

The account keeps the value it was opened with, and storage mass
penalizes small outputs, so the reserve is a cost of entry. The
one-time-signature sigscheme's benchmark shows the relay fee floor of a
payment flat from a reserve of 5 KAS up, in the account and in its
sigscheme, and rising below. How small a reserve should be is open.

## 8. Finding an account from its ID

The library is handed the live outputs. How a wallet that holds only an
account ID, for example after a restore, finds the live account and its
controller, and the state each holds, is not addressed.
