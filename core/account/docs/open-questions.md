# Open questions

What is undecided in the framework. Questions about one controller
belong to its crate.

## 1. No way out past the controller

Any rule in the account that overrides the controller would be a second
controller, with keys of its own, in the one script meant to have none.
Whether a generic way out exists that does not become that is open.

## 2. Several signers in one transaction

Several accounts act in one transaction, each beside a controller of its
own. A `Spend` covers one account and one sigscheme, and signs beside no
input of another covenant. A transaction of several accounts is built by
hand: the library checks such a layout
(`Live<Account>::check_continued`) but does not make one. Who lays out
such a transaction, who pays its fee, and in which order the controllers
sign are not settled.

## 3. One sigscheme behind several accounts

One sigscheme named by two policies moves both accounts under one
signature, in a transaction built by hand. Each policy still holds its
own account. Whether one sigscheme for many addresses is a feature or a
hazard is not settled. A wallet should at least know about it: anyone
can open a genuine account that names somebody else's controller.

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

If consensus gains static addresses, which stay fixed while the script
behind them changes, whether the address script should give way to one
is open.

## 7. The reserve

Storage mass penalizes small outputs, so the value an account holds, its
reserve, is a cost of entry. No rule of the account fixes it. The
one-time-signature sigscheme's benchmark shows the relay fee floor of a
payment flat from a reserve of 20 KAS up, in the account and in its
sigscheme, and rising below. How small a reserve should be is open.

## 8. Finding an account from its ID

The library is handed the live outputs. How a wallet that holds only an
account ID, for example after a restore, finds the live account and its
controller, and the state each holds, is not addressed.
