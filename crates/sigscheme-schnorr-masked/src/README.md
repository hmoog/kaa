# The crate

`kaa-sigscheme-schnorr-masked` as a Rust library. It knows the one
script of this package and no other controller. Nothing in it talks to
a node, and nothing in it stores a file: callers supply outpoints and
UTXO entries they have verified on their intended network, and every
key, secret or public, comes from the caller.

| File | What it holds |
| --- | --- |
| [`lib.rs`](lib.rs) | The crate's documentation and what it exports. It re-exports `Account`, `AccountState`, `Beside`, `Coin`, `Controller`, `Kit`, `Output`, `Policy`, `SigScheme`, `Signer`, `Word` and `Result` of kaa-account. |
| [`scripts.rs`](scripts.rs) | The compiled script, the state and the controller, with kaa-account's `Controller` for it: the output script, the witness, the opening and its verification. |
| [`signing.rs`](signing.rs) | The commitment of a key, a public key from a secret key, and a deterministic BIP-340 signature with the key it reveals. |
| [`spend.rs`](spend.rs) | `Spend`: kaa-account's spend builder with this controller as the sigscheme, and what is this controller's own in it. |

## `scripts.rs`

| Item | What it is |
| --- | --- |
| `Scripts` | The compiled script. `compile` builds `contracts/`. `compile_from` builds sources laid out as `contracts/` is. `compile_edited` builds a copy of the sources after an edit: the tests use it to remove one rule, and a copy is another script. `apps` hands the app to a kit that another library assembles. `kit` puts the script into a kaa-account `Kit` together with the apps of whatever stands between the account and this controller. `kit_holding` does the same for a wallet that also moves tokens of the given KCC-20 programs. `script_bytes` gives the compiled size, 163 bytes. |
| `SchnorrMaskedState` | The commitment, 32 bytes. `of_key(key)` is the state that commits to an x-only public key. `artifact` is the state as the Argent runtime takes it. `check` refuses the zero commitment. |
| `SchnorrMasked` | The live output of one controller: its covenant ID, its output and its state, and kaa-account's `Controller` for it. `script(kit, state)` is the P2SH output script of a controller holding `state`. `genesis(kit, funding, unlock, state, reserve, change)` is the transaction that opens one, and `verify_genesis(tx, kit, state)` the check of an opening: the funding transaction binds exactly one output, that output holds this script with `state`, and its covenant ID is the one derived for a lineage that starts with it alone. Both refuse the zero commitment. `check` says whether the output is the controller it claims to be. `check_named_by` adds whether an account names it. `successor(next, tx, index)` reads the controller out of a transaction that spent it at input `index`: the one output bound to that input, wherever it stands. `unlock(kit, state, signature, next)` is the witness that spends it with a `MaskedSignature` and leaves it holding `next`. |
| `SCHNORR_MASKED`, `SOURCES` | The actor as a kit names it, and the contract source. |

## `signing.rs`

| Item | What it is |
| --- | --- |
| `commitment(key)` | BLAKE3 over the package's one tag, the private byte `KEY` (0x01), and the 32-byte x-only key, all 32 bytes of it. It is the one Rust function that spells the tag. `key_commitment` of `contracts/commitment.ag` computes the same in Argent, for other packages, and the script writes that function's body out. A free function: it is a hash of 32 bytes. |
| `public_key(secret)` | The x-only public key of a 32-byte secret key. A free function, as `commitment` is. |
| `MaskedSignature` | What a spend's witness carries of a signature: the x-only key it reveals and a BIP-340 signature by it. `MaskedSignature::sign(secret, m)` signs with no auxiliary randomness, so the same key and `m` always give the same 64 bytes. `m` is a kaa-account `SigningHash`, which only a spend's checks give. |
| `SigningError` | A secret key that is no key. |

The engine's signing hash is kaa-account's `spend::signing_hash`:
`calc_schnorr_signature_hash` of `kaspa-consensus-core` with
`SIG_HASH_ALL`, what `OpCheckSig` checks the signature against.

## `spend.rs`

`Spend` is `kaa_account::Spend<SchnorrMasked>`, the spend
builder every signing library of the workspace shares. It names the
account, the policies between the account and this controller (`path`,
empty when the account names it directly), the repair switch
(`repair`), further accounts the same signature covers (`beside`), the
controller (`signer`), the commitment its successor holds (`next`), the
account's coins at the address, the outputs after the successors, token
transfers, and the lock time. `next_controller`, when given, is the
controller the account names afterwards. `account.spend(controller,
next)` starts one, and builder methods of the same names set the rest.

What is this controller's own, in [`spend.rs`](spend.rs): the message
is the engine's signing hash of its input as it is; the key signs it
with `MaskedSignature::sign` (`Signer`); the witness carries the key,
the signature and the next commitment (`SigScheme::arguments`); and the
next commitment must be nonzero and not the one the controller holds
(`SigScheme::check_spend`).

| Method | What it does |
| --- | --- |
| `check(kit)` | Every check before a key signs: kaa-account's own, listed in its [security document](../../account/docs/security.md#properties-established), and this controller's. |
| `account_index`, `policy_indexes`, `signer_index`, `first_free` | Where the account, each policy and the controller stand, and the first input after them. |
| `output_order`, `output_count`, `output_index` | The outputs in another order than the builder's own, how many there are, and where an output of the builder's order stands. A successor is bound to its input wherever it stands. The builder refuses an order that is no order of its outputs, and one that changes the order of a token transfer's outputs. |
| `unsigned(kit)` | The transaction the spend makes, without witnesses, compute budgets or storage mass. |
| `signing_hash(kit)`, `message(kit)` | `check`, then the engine's signing hash of the controller's input over `unsigned`. This is what the key signs. |
| `sign(kit, secret)` | `message`, then `MaskedSignature::sign` with the caller's secret key. |
| `assemble(kit, signature)` | Builds the transaction through the Argent runtime with the key and the signature, runs every input in the script engine, commits the measured compute budgets and the storage mass, and checks that the signing hash of the result is the one signed. |
| `prove(kit, signature)` | `assemble`, then kaa-account's `Measurement::take` and the relay fee floor. |
| `successors(tx)` | The account and the controller after the transaction. |
| `entries` | The spent UTXO entries in input order. |

[docs/protocol.md](../docs/protocol.md#the-order-the-library-uses)
gives the order of the inputs and the outputs.

## What the library checks, and what it leaves to the caller

The library refuses every mistake it can detect from what it is
handed, before anything is signed:

- An account that does not name the controller, a controller that is
  not the live output it claims to be, a coin of another account, and
  a commitment of zero, to install or to open a controller with
  (`the_library_checks_what_it_is_handed` in
  [`tests/spend.rs`](../tests/spend.rs)).
- A next commitment equal to the current one, which the script refuses
  as well (`the_same_commitment_again_is_refused`).
- A policy that comes back changed, in a spend that does not say it is a
  repair, and a policy that asks for a controller the spend does not hold
  (`as_the_recovery_controller_of_a_recoverable_controller_a_repair_passes`
  in [`tests/composition.rs`](../tests/composition.rs)).
- What kaa-account's spend builder refuses for every signing library:
  an account among the inputs that the caller did not name, a policy on
  no account's way to this controller, a name of an account of the
  spend, and an output that continues a lineage or that nobody can
  spend. Its
  [security document](../../account/docs/security.md#properties-established)
  lists each with its test.

It runs what it assembles, so a transaction the scripts refuse is not
handed out: a key that does not match the commitment
(`a_key_that_does_not_match_the_commitment_is_refused` in
[`tests/spend.rs`](../tests/spend.rs)).

What it leaves to the caller:

- **An older commitment.** It assembles a spend that installs the
  commitment of a key that signed before
  (`the_script_holds_no_history_so_a_wallet_can_reinstall_a_key_revealed_earlier`
  in [`tests/spend.rs`](../tests/spend.rs)). The library holds no
  history. Never installing such a key is the wallet's job: see
  [docs/security.md](../docs/security.md#the-script-holds-no-history).
- **What a policy does not say of itself.** A policy says what it asks for
  and names only as far as its own library fills it in (kaa-account's
  `Policy::asks_for` and `Policy::names`, see its
  [guide](../../account/docs/types.md#controllers-sigschemes-and-policies)).
- **It takes the amounts of the inputs as given.** The signature does
  not cover the amounts of the other inputs
  (`the_signing_hash_leaves_out_the_amounts_of_the_other_inputs` in
  [`tests/adversarial.rs`](../tests/adversarial.rs)). A wallet takes
  each from the transaction that created the outpoint.
- **It makes no key.** `public_key` and `MaskedSignature::sign` take a
  secret key from the caller. The tests derive theirs from fixed bytes.

A check of an opening says what a lineage started as. The caller must
establish that the funding transaction was accepted on the intended
network.

## Together with a policy

The crate knows no policy. A policy, such as a
recovery policy of
[kaa-policy-recovery](../../policy-recovery/README.md), is handed to
`Spend` as a kaa-account `Policy` that its own crate makes. Each library
builds a kit of its own over the same apps, as
[`tests/composition.rs`](../tests/composition.rs) does:

```rust
let masked = scripts.kit(&framework, &recovery_scripts.apps())?;   // this library's kit
let rec = recovery_scripts.kit(&framework, &scripts.apps())?;      // the recovery policy's kit
let path = vec![controller.spend_policy(&rec)?];                      // a payment through it
```

The kit is kaa-account's `Kit`, so everything
[kaa-account's guide for type authors](../../account/docs/types.md)
lists is available on it.

The builder lays the policies out as the one-time-signature library always
did: in a spend that changes a policy, every later policy that comes back
unchanged stands in front of the account. So a repair through a lower
level is built: this controller's key, as the spend controller of a
second recovery policy, repairs the first
(`a_repair_through_a_lower_level_passes` in
[`tests/composition.rs`](../tests/composition.rs)).

## Tokens

A spend moves KCC-20 tokens of the account through `transfers`, with a
kit from `Scripts::kit_holding`. The builder puts the token inputs after
the coins and the token outputs after the other outputs, and the one
signature covers them like every other input and output
(`one_signature_moves_kas_and_tokens` in
[`tests/tokens.rs`](../tests/tokens.rs)).
