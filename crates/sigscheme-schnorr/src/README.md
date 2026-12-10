# The crate

`kaa-sigscheme-schnorr` as a Rust library, in two files:
[`lib.rs`](lib.rs) and [`spend.rs`](spend.rs). It knows the Schnorr
sigscheme's script and no other controller. It holds no key: the
caller passes a `secp256k1::Keypair` to sign. Nothing in it talks to a
node or writes a file: callers supply outpoints and UTXO entries they
have verified on their intended network.

The account, the coin, the kit, the openings, the spend builder and the
execution of a transaction are kaa-account's. This crate builds on them:
it implements kaa-account's `Controller` for its live output and
`SigScheme` and `Signer` for the spend builder.

| Item | What it holds |
| --- | --- |
| `Scripts` | The compiled script. `compile` builds `contracts/`. `kit` puts it into a kaa-account `Kit` together with the apps of whatever else a transaction holds, such as a policy. `kit_holding` does the same for a wallet that also moves tokens of the given KCC-20 programs. `apps` hands the app to a kit that another library assembles. `script_bytes` gives the compiled size. `compile_edited` builds a copy of the source after an edit: the tests use it to remove one rule, and a copy is another script. |
| `SchnorrState` | The key. `of_key` gives the state that holds the x-only public key of a key pair. `check` refuses 32 bytes that are no x-only public key of secp256k1. |
| `Schnorr` | The live output of one controller, and kaa-account's `Controller` for it: `script` derives the output script, `genesis` the opening transaction, `verify_genesis` checks an opening (the funding transaction binds exactly one output, that output holds this script with the stated key, and its covenant ID is the one derived for a lineage that starts with it alone), `check` and `check_named_by` say whether an output is the controller it claims to be and whether an account names it, and `successor` reads the controller out of a transaction that spent it: the one output bound to the input it was spent at, wherever it stands. `unlock` builds the witness directly. |
| `Spend` | `kaa_account::Spend<Schnorr>`: kaa-account's spend builder with this controller as the sigscheme. See below. |
| `SCHNORR`, `SOURCES`, `SIGNATURE_BYTES` | The actor as a kit names it, the contract source, and the length of a signature in the witness. |

What is this controller's own, in [`spend.rs`](spend.rs): its key signs
the engine's signing hash of its input as it is, with BIP-340 and no
auxiliary randomness, so the same key over the same transaction gives
the same signature (`Signer::sign`); its witness carries the signature
and the next key (`SigScheme::arguments`); and it refuses a next key that
is no x-only public key (`SigScheme::check_spend`). The signing hash is
kaa-account's `spend::signing_hash`: `calc_schnorr_signature_hash` of
`kaspa-consensus-core` with `SIG_HASH_ALL`. `TransactionChanged` is
kaa-account's as well.

## A spend

A spend starts at the account, `account.spend(controller, next_state)`,
or as a `Spend { .. }` with every field. The builder methods `path`,
`repair`, `beside`, `next_controller`, `coins`, `outputs`, `transfers`
and `lock_time` set the rest. The methods below are kaa-account's, the
same in every signing library.

| Method | What it does |
| --- | --- |
| `check` | Every check before a key signs: kaa-account's own, listed in its [security document](../../account/docs/security.md#properties-established), and this controller's (`SigScheme::check_spend`). |
| `unsigned` | The transaction without witnesses, compute budgets and storage mass: version 1, the native subnetwork, the spend's lock time. |
| `signing_hash`, `message` | `check`, then the signing hash at `signer_index`. For this controller the message is the signing hash itself. |
| `sign` | `message`, then a BIP-340 signature by the caller's key pair. |
| `assemble` | Every witness, the committed compute budgets and the storage mass. It runs every input in the script engine and refuses with `TransactionChanged` if the signing hash changed. |
| `prove` | `assemble`, then the relay fee floor of kaa-account's `Measurement`. |
| `successors` | The account and the controller after the spend, read from the transaction: each the one output bound to its input, wherever it stands. |
| `account_index`, `policy_indexes`, `signer_index`, `first_free`, `entries` | Where the account, each policy and the controller stand, the first input and output after them in the builder's order, and the spent UTXO entries in input order. |
| `output_order`, `output_count`, `output_index` | The outputs in another order than the builder's own, how many there are, and where an output of the builder's order stands. The builder refuses an order that is no order of its outputs, and one that changes the order of a token transfer's outputs. |

The order of inputs and outputs is in
[docs/protocol.md](../docs/protocol.md#the-order-the-library-uses).

## What the library checks, and what it leaves to the caller

The script carries no rule against a mistake of the caller's. The
library refuses every mistake it can detect from what it is handed,
before anything is signed:

- A key that is no x-only public key of secp256k1. `Schnorr::genesis`
  opens no controller for one, `Schnorr::verify_genesis` takes
  no opening of one for a controller
  (`a_controller_is_opened_only_for_an_x_only_key` in
  [`tests/successor.rs`](../tests/successor.rs)), and a spend does not
  install one as the next key. The script installs such bytes, and after
  that nothing signs: the test builds that transaction past the library
  (`a_next_key_that_is_no_key_is_installed_and_then_nothing_signs`).
- A policy that comes back changed, in a spend whose `repair` is not set
  (`a_repair_passes_with_the_controller_as_the_recovery_controller` in
  [`tests/composition.rs`](../tests/composition.rs)). Whoever sets it
  has to read which policies change and what each new name is the ID of.
- A controller the account does not name, a coin that is not
  at the account's address, and a controller that is not the output it claims to
  be (`the_library_signs_and_assembles_only_what_it_can_see_is_right`
  in [`tests/spend.rs`](../tests/spend.rs)).
- What kaa-account's spend builder refuses for every signing library: an
  account among the inputs that the caller did not name, a policy that
  asks for a controller the spend does not hold or stands on no
  account's way to this controller, a name of an account of the spend,
  and an output that continues a lineage or that nobody can spend. Its
  [security document](../../account/docs/security.md#properties-established)
  lists each with its test.

What it leaves to the caller:

- What a policy does not say of itself. A policy comes from the library of
  its own type, and says what it asks for and names only as far as that
  library fills it in (kaa-account's `Policy::asks_for` and `Policy::names`,
  see [kaa-account's guide](../../account/docs/types.md#controllers-sigschemes-and-policies)).
- It checks no fee beyond the relay floor in `prove`, and it does not
  look up an amount. The signing hash leaves out the amounts of the
  other inputs, so the caller's entries have to be right
  (`the_signing_hash_leaves_out_the_amounts_of_the_other_inputs` in
  [`tests/spend.rs`](../tests/spend.rs)).
- It keeps no record of what a key signed. The key may sign two spends
  of the same outputs, and only one can confirm.
- A check of an opening says what a lineage started as. The caller must
  establish that the funding transaction was accepted on the intended
  network, and must check the opening of the account and of each policy.

## Together with a policy

No policy's crate depends on this one, and this one depends on none.
Whoever composes them takes both libraries and builds a kit of each over
the same apps, as
[`tests/composition.rs`](../tests/composition.rs) does with
kaa-policy-recovery:

```rust
let rec = recovery_scripts.kit(&framework, &schnorr_scripts.apps())?;
let schnorr = schnorr_scripts.kit(&framework, &recovery_scripts.apps())?;

let payment = account.spend(signer, next).path(vec![controller.spend_policy(&rec)?]);
let repair = account.spend(signer, next).path(vec![controller.recovery_policy(&rec, &names)?]).repair(true);
```

The builder lays the policies out as the one-time-signature library always
did: in a spend that changes a policy, every later policy that comes back
unchanged stands in front of the account. So a repair through a lower
level is built: its key, as the spend controller of a second
recovery policy, repairs the first
(`a_repair_through_a_lower_level_passes`).

## Tokens

A spend moves KCC-20 tokens of the account through `transfers`, with a
kit from `Scripts::kit_holding`. The builder puts the token inputs after
the coins and the token outputs after the other outputs, and the one
signature covers them like every other input and output. Tokens held at
the account's address and tokens held by its covenant ID move beside a
payment in KAS, and what the account kept moves again under the same key
(`one_signature_moves_kas_and_tokens` in
[`tests/tokens.rs`](../tests/tokens.rs)).
