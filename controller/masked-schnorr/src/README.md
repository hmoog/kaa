# The crate

`kaa-controller-masked-schnorr` as a Rust library. It knows the one
script of this package and no other controller. Nothing in it talks to
a node, and nothing in it stores a file: callers supply outpoints and
UTXO entries they have verified on their intended network, and every
key, secret or public, comes from the caller.

| File | What it holds |
| --- | --- |
| [`lib.rs`](lib.rs) | The crate's documentation and what it exports. It re-exports `Account`, `AccountState`, `Coin`, `Output`, `Step`, `Word` and `Result` of kaa-account. |
| [`scripts.rs`](scripts.rs) | The compiled script, the kit, the state and the controller, the output script, the witness, the opening and its verification. |
| [`signing.rs`](signing.rs) | The commitment of a key, the engine's signing hash, a public key from a secret key, and a deterministic BIP-340 signature. |
| [`spend.rs`](spend.rs) | `Spend`: a plan of a transaction signed by this controller, and its assembly. |

## `scripts.rs`

| Item | What it is |
| --- | --- |
| `Scripts` | The compiled script. `compile` builds `contracts/`. `compile_from` builds sources laid out as `contracts/` is. `compile_edited` builds a copy of the sources after an edit: the tests use it to remove one rule, and a copy is another script. `app` hands the app to a kit that another library assembles. `kit` puts the script into a kaa-account kit together with the apps of whatever stands between the account and this controller. `script_bytes` gives the compiled size, 191 bytes. |
| `MaskedSchnorrKit` | kaa-account's `Kit` with this script in it, which it dereferences to. `controller_script(state)` is the P2SH output script of a controller holding `state`. `controller_unlock(state, key, signature, next)` is the witness that spends it with `key` and a 64-byte `signature` and leaves it holding `next`. `controller_genesis(funding, unlock, state, reserve, change)` is the transaction that opens one. |
| `MaskedSchnorrState` | The commitment, 32 bytes. `of_key(key)` is the state that commits to an x-only public key. `artifact` is the state as the Argent runtime takes it. |
| `MaskedSchnorrController` | The live output of one controller: its covenant ID, its output and its state. `check` says whether the output is the controller it claims to be. `check_named_by` adds whether an account names it. `successor(next, tx, index)` reads the controller out of a transaction that spent it at input `index`, at the output of the same index. |
| `verify_controller_genesis(tx, kit, state)` | The check of an opening: the funding transaction binds exactly one output, that output holds this script with `state`, and its covenant ID is the one derived for a lineage that starts with it alone. |
| `MASKED_SCHNORR_CONTROLLER`, `SOURCES` | The actor as a kit names it, and the contract source. |

## `signing.rs`

| Item | What it is |
| --- | --- |
| `KEY_TAG` | `KAA1/masked-schnorr/key`, the domain tag of the commitment. |
| `commitment(key)` | BLAKE3 over `KEY_TAG` and the 32-byte x-only key, all 32 bytes of it. The script computes the same. |
| `signing_hash(tx, entries, index)` | The engine's Schnorr signing hash of input `index`, hash type "all": `calc_schnorr_signature_hash` of `kaspa-consensus-core` with `SIG_HASH_ALL`. It is what `OpCheckSig` checks the signature against. |
| `public_key(secret)` | The x-only public key of a 32-byte secret key. |
| `sign(secret, m)` | A BIP-340 signature over `m` with no auxiliary randomness, so the same key and `m` always give the same 64 bytes. |
| `SigningError` | A secret key that is no key, entries that do not match the inputs, or a transaction whose signing hash is not the one signed. |

## `spend.rs`

A `Spend` names the account, the steps between the account and this
controller (`path`, empty when the account names it directly), the
controller (`signer`), the commitment its successor holds
(`next_commitment`), the account's KAS assets, the outputs after the
successors, and the lock time. `next_controller`, when given, is the
controller the account names afterwards.

| Method | What it does |
| --- | --- |
| `check(kit)` | The account and the controller are the live outputs they claim to be, the account names the first step of the path or, with no path, the controller, and every asset is an unbound KAS asset of the account. |
| `signer_index`, `first_free` | The controller's input, 1 plus the length of the path, and the first input after it. |
| `unsigned(kit)` | The transaction the spend makes, without witnesses, compute budgets or storage mass. |
| `signing_hash(kit)` | `check`, then the engine's signing hash of the controller's input over `unsigned`. This is what the key signs. |
| `assemble(kit, key, signature)` | Builds the transaction through the Argent runtime with the key and the signature, runs every input in the script engine, commits the measured compute budgets and the storage mass, and checks that the signing hash of the result is the one signed. |
| `prove(kit, key, signature)` | `assemble`, then kaa-account's `Measurement::take` and the relay fee floor. |
| `successors(tx)` | The account and the controller after the transaction. |
| `entries` | The spent UTXO entries in input order. |

[docs/protocol.md](../docs/protocol.md#the-order-the-library-uses)
gives the order of the inputs and the outputs.

## What the library checks, and what it leaves to the caller

The library refuses what it can see is not what the caller says: an
account that does not name the controller, a controller that is not the
live output it claims to be, an asset of another account
(`the_library_checks_what_it_is_handed` in
[`tests/spend.rs`](../tests/spend.rs)). It runs what it assembles, so
a transaction the scripts refuse is not handed out: a key that does
not match the commitment
(`a_key_that_does_not_match_the_commitment_is_refused`), and a next
commitment equal to the current one
(`the_same_commitment_again_is_refused`), both in
[`tests/spend.rs`](../tests/spend.rs).

It does not guess at what the caller means:

- **It does not judge the commitment it installs.** It assembles a
  spend that installs the commitment of a key that signed before
  (`the_script_holds_no_history_so_a_wallet_can_reinstall_a_key_revealed_earlier`
  in [`tests/spend.rs`](../tests/spend.rs)). Never installing such a key
  is the wallet's job: see
  [docs/security.md](../docs/security.md#the-script-holds-no-history).
- **It signs for whatever path it is handed.** A step that comes back
  changed, such as a recoverable controller on its recovery path, is
  signed for like one that comes back as it was
  (`as_the_recovery_controller_of_a_recoverable_controller_a_repair_passes`
  in [`tests/composition.rs`](../tests/composition.rs)). kaa-account's
  [guide](../../../account/docs/types.md#endpoints-and-steps) says a
  signing library should sign over a changed step only when its caller
  says this is meant. This library has no such switch. A wallet reads
  `Step::changed` of each step before it asks for a signature.
- **It takes the amounts of the inputs as given.** The signature does
  not cover the amounts of the other inputs
  (`the_signing_hash_leaves_out_the_amounts_of_the_other_inputs` in
  [`tests/adversarial.rs`](../tests/adversarial.rs)). A wallet takes
  each from the transaction that created the outpoint.
- **It makes no key.** `public_key` and `sign` take a secret key from
  the caller. The tests derive theirs from fixed bytes.
- **It assembles no KCC-20 token transfer.**

A check of an opening says what a lineage started as. The caller must
establish that the funding transaction was accepted on the intended
network.

## Together with a step

The crate knows no step. A controller that holds no key, such as a
recoverable controller of
[kaa-controller-recoverable](../../recoverable/README.md), is handed to
`Spend` as a kaa-account `Step` that its own crate makes. Each library
builds a kit of its own over the same apps, as
[`tests/composition.rs`](../tests/composition.rs) does:

```rust
let masked = scripts.kit(&framework, &recoverable_scripts.apps())?;   // this library's kit
let rec = recoverable_scripts.kit(&framework, &[scripts.app()])?;     // the recoverable library's kit
let path = vec![controller.spend_step(&rec)?];                        // a payment through it
```

`MaskedSchnorrKit` dereferences to kaa-account's `Kit`, so everything
[kaa-account's guide for type authors](../../../account/docs/types.md)
lists is available on it.
