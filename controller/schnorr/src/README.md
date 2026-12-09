# The crate

`kaa-controller-schnorr` as a Rust library, in two files:
[`lib.rs`](lib.rs) and [`spend.rs`](spend.rs). It knows the Schnorr
controller's script and no other controller. It holds no key: the
caller passes a `secp256k1::Keypair` to sign. Nothing in it talks to a
node or writes a file: callers supply outpoints and UTXO entries they
have verified on their intended network.

The account, the asset, the kit, the openings and the execution of a
transaction are kaa-account's. This crate builds on them.

| Item | What it holds |
| --- | --- |
| `Scripts` | The compiled script. `compile` builds `contracts/`. `kit` puts it into a kaa-account kit together with the apps of whatever else a transaction holds, such as a step. `app` hands the app to a kit that another library assembles. `script_bytes` gives the compiled size. `compile_edited` builds a copy of the source after an edit: the tests use it to remove one rule, and a copy is another script. |
| `SchnorrKit` | kaa-account's `Kit` with this script in it, and dereferences to it. It derives the output script (`schnorr_controller_script`), the witness (`schnorr_controller_unlock`) and the opening transaction (`schnorr_controller_genesis`). |
| `SchnorrState`, `SchnorrController` | The key, and the live output of one controller. `check` and `check_named_by` say whether an output is the controller it claims to be and whether an account names it. `successor` reads the controller out of a transaction that spent it, at the output with the index it was spent at. |
| `verify_schnorr_controller_genesis` | The check of an opening: the funding transaction binds exactly one output, that output holds this script with the stated key, and its covenant ID is the one derived for a lineage that starts with it alone. |
| `x_only`, `sign` | The x-only public key of a key pair, and a BIP-340 signature over 32 bytes with no auxiliary randomness: the same key and bytes give the same signature. |
| `signing_hash` | The engine's Schnorr signing hash of one input with hash type "all": `calc_schnorr_signature_hash` of `kaspa-consensus-core` with `SIG_HASH_ALL`. |
| `Spend` | One spend of an account: the account, a path of steps, the controller that signs, the next controller of the account if it changes, the next key, the assets and the outputs. See below. |
| `TransactionChanged` | The error of `Spend::assemble` when the transaction it built has another signing hash than the one signed. |
| `SCHNORR_CONTROLLER`, `SOURCES`, `SIGNATURE_BYTES` | The actor as a kit names it, the contract source, and the length of a signature in the witness. |

## A spend

| Method | What it does |
| --- | --- |
| `check` | What the library can read before a key signs: the account and the controller are the live outputs they claim to be, the account names the first step of the path or, with no path, this controller, every asset is the account's, and a step that comes back under another script is signed for only in a spend marked as a repair. |
| `unsigned` | The transaction without witnesses, compute budgets and storage mass: version 1, the native subnetwork, the spend's lock time. |
| `sighash` | `check`, then the signing hash at `signer_index`. |
| `sign` | `sighash`, then a BIP-340 signature by the caller's key pair. |
| `assemble` | Every witness, the committed compute budgets and the storage mass. It runs every input in the script engine and refuses with `TransactionChanged` if the signing hash changed. |
| `prove` | `assemble`, then the relay fee floor of kaa-account's `Measurement`. |
| `successors` | The account and the controller after the spend, read from the transaction. |
| `signer_index`, `first_free`, `entries` | Where the controller stands, the first input and output after it, and the spent UTXO entries in input order. |

The order of inputs and outputs is in
[docs/protocol.md](../docs/protocol.md#the-order-the-library-uses).

## What the library checks, and what it leaves to the caller

- It does not judge a key. `schnorr_controller_genesis`,
  `verify_schnorr_controller_genesis` and a spend's `next_key` take any
  32 bytes. Bytes that are no key on the curve are installed, and after
  that nothing signs
  (`a_next_key_that_is_no_key_is_installed_and_then_nothing_signs` in
  [`tests/successor.rs`](../tests/successor.rs)).
- It does not judge a step. A step comes from the library of its own
  type, and this one cannot read what it names. It reads only whether a
  step comes back changed (kaa-account's `Step::changed`) and signs for
  such a step only in a spend whose `repair` is set, as
  [kaa-account's guide](../../../account/docs/types.md#endpoints-and-steps)
  asks of a signing library. Whoever sets it has to read which steps
  change and what each new name is the ID of.
- It moves no KCC-20 token. A `Spend` has no transfers.
- It checks no fee beyond the relay floor in `prove`, and it does not
  look up an amount. The signing hash leaves out the amounts of the
  other inputs, so the caller's entries have to be right
  (`the_signing_hash_leaves_out_the_amounts_of_the_other_inputs` in
  [`tests/spend.rs`](../tests/spend.rs)).
- It keeps no record of what a key signed. The key may sign two spends
  of the same outputs, and only one can confirm.
- A check of an opening says what a lineage started as. The caller must
  establish that the funding transaction was accepted on the intended
  network, and must check the opening of the account and of each step.

## Together with a step

No step's crate depends on this one, and this one depends on none.
Whoever composes them takes both libraries and builds a kit of each over
the same apps, as
[`tests/composition.rs`](../tests/composition.rs) does with
kaa-controller-recoverable:

```rust
let rec = recoverable_scripts.kit(&framework, &[schnorr_scripts.app()])?;
let schnorr = schnorr_scripts.kit(&framework, &recoverable_scripts.apps())?;

let payment = Spend { path: vec![controller.spend_step(&rec)?], repair: false, .. };
let repair = Spend { path: vec![controller.recovery_step(&rec, &next)?], repair: true, .. };
```
