# The crate

`kaa-controller-recoverable` as a Rust library. It is one file,
[`lib.rs`](lib.rs). It knows the two scripts of this package and no
other controller. It knows no endpoint that checks a signature, and it
depends on none. It authorizes nothing and signs nothing. Nothing in it
talks to a node: callers supply outpoints and UTXO entries they have
verified on their intended network.

| Item | What it holds |
| --- | --- |
| `Scripts` | The two compiled scripts. `compile` builds `contracts/`. `kit` and `kit_holding` put them into a kaa-account kit together with the apps of whatever stands in the slots. `apps` hands the two apps to a kit that another library assembles. `script_bytes` gives the two compiled sizes. `compile_edited` builds a copy of the sources after an edit: the tests use it to remove one rule, and a copy is another script. |
| `RecoverableKit` | kaa-account's `Kit` with these scripts in it. It derives the output scripts (`recoverable_script`, `closed_script`), the witnesses (`recoverable_unlock_spend`, `recoverable_unlock_recovery`, `closed_unlock`) and the opening transactions (`recoverable_genesis`, `closed_genesis`). |
| `RecoverableState`, `Recoverable` | The two names, and the live output of one recoverable controller. `Recoverable::check` and `check_named_by` say whether an output is the controller it claims to be and whether an account names it. `successor` reads the controller out of a transaction that spent it, at the output with the index it was spent at. `spend_step` and `recovery_step` hand the controller out as a step: see below. |
| `ClosedState`, `Closed` | The tag, and the live output of one placeholder. |
| `verify_recoverable_genesis`, `verify_closed_genesis` | The check of an opening: the funding transaction binds exactly one output, that output holds the expected script with the stated state, and its covenant ID is the one derived for a lineage that starts with it alone. |
| `RECOVERABLE`, `CLOSED`, `SOURCES`, `BESIDE_ACCOUNT` | The two actors as a kit names them, the contract sources, and the index of a controller beside its account. |

`check_live` and `continued` are not defined here. They are in
kaa-account, as `kaa_account::check_live` and `kaa_account::continued`:
whether a coin is a live output of a covenant under a given script, and
whether an output of a transaction continues a covenant.
`Recoverable::check` and `successor` rest on them, and so can the code
of any other controller.

## The controller as a step

A recoverable controller checks no signature. The script that spends it
is complete before anything is signed. So the library hands the
controller out as a `kaa_account::Step`: its covenant ID, its output,
the complete signature script that spends it, and the script of its
successor. The library of whatever signs lays the step between the
account and its own controller. It needs nothing else of this crate,
and this crate needs nothing of it.

| Constructor | The step | What it refuses |
| --- | --- | --- |
| `Recoverable::spend_step(kit)` | The controller on its spend path. It comes back as it is: the successor's script is the one its output holds. | A controller that is not the live output it claims to be: another covenant ID than its output carries, or other names than its script holds. |
| `Recoverable::recovery_step(kit, next)` | The controller on its recovery path. It comes back naming `next`. | The same. A `next` that `RecoverableState::check` refuses: a zero name, or one name twice. A `next` that names the controller's own ID in either slot. |

`a_step_is_made_only_of_a_controller_that_is_what_it_says` in
[`tests/signed_paths.rs`](../tests/signed_paths.rs) shows the refusals
of a controller that is not what it says, for both constructors, and
the refusal of the controller's own ID, of a zero name and of one name
twice.

The script would accept the controller's own ID as a name, and the path
that names it would then be open to anybody. That refusal is in
`recovery_step` only. It is not in the script and not in
`recoverable_unlock_recovery`.

`recovery_step` does not look at what a new name leads to. It makes a
step that installs the covenant ID of the account the controller
serves, and after that repair anybody pays from the account. It cannot
refuse that name, because it does not know which account that is
(`a_recovery_that_installs_the_accounts_id_opens_the_account_to_anybody`
in [`tests/paths.rs`](../tests/paths.rs)).

The signing library cannot read what a step names, because it does not
know a step's type. It takes a step as it is given. The step's own
script refuses a transaction without the output it names, so a signer
whose key signs once runs the whole transaction before it binds a key.

One thing the signing library can read off a step: whether it comes
back under another script than it has (`Step::changed` of kaa-account).
A step of `spend_step` comes back as it was. A step of `recovery_step`
comes back changed whenever `next` differs from the names the
controller holds. kaa-controller-ots signs for a step that comes back
changed only when its plan is marked as a repair, so a journal that is
asked for a payment changes no controller but its own
(`a_payment_repairs_nothing_on_the_side` in
[`tests/signed_paths.rs`](../tests/signed_paths.rs)). Marked as a
repair, it signs for any step that changes, whichever controller that
is. Whoever lets a key sign a repair has to read which steps change and
what each new name is the ID of.
[docs/controller.md](../docs/controller.md#used-from-a-signing-library)
has the details.

## What the library checks, and what it leaves to the caller

- `RecoverableState::check` refuses a zero name and two equal names.
  `recoverable_genesis`, `verify_recoverable_genesis` and
  `recovery_step` call it, so the library opens and accepts no such
  controller and makes no step that installs such names.
- `recoverable_unlock_recovery` builds the witness of a repair for any
  two names and does not check them. The script refuses a zero name and
  no other. [docs/security.md](../docs/security.md) lists what a repair
  can install.
- Neither step constructor looks at what a name leads to. A name that
  no output carries passes both.
- The crate assembles no payment and no repair. It hands out scripts,
  witnesses and steps. The library of an endpoint brings the assembly,
  because the endpoint is what authenticates the transaction. The tests
  with the fixture build their transactions by hand
  ([`tests/common/mod.rs`](../tests/common/mod.rs)).
- A check of an opening says what a lineage started as. The caller must
  establish that the funding transaction was accepted on the intended
  network, and must check the opening of each output a controller names.

## Together with an endpoint

No endpoint's crate depends on this one, and this one depends on none.
Whoever composes the two takes both libraries. Each library builds a
kit of its own over the same apps. This is what
[`examples/chain.rs`](../examples/chain.rs) and
[`tests/keys/mod.rs`](../tests/keys/mod.rs) do with
`kaa-controller-ots`, which is a dev-dependency of this crate:

```rust
let framework = Framework::compile(build_dir)?;               // kaa-account: the account and the asset
let scripts = Scripts::compile(build_dir)?;                   // the recoverable controller and the placeholder
let signing = kaa_controller_ots::Scripts::compile(build_dir)?;   // an endpoint that signs

let rec = scripts.kit(&framework, &[signing.app()])?;         // this library's kit
let ots = signing.kit(&framework, &scripts.apps())?;          // the signing library's kit

let payment = vec![controller.spend_step(&rec)?];             // a payment through the controller
let repair = vec![controller.recovery_step(&rec, &next)?];    // a repair that installs `next`
```

The signing library takes such a list as the path between the account
and its own controller. A script is the same bytes through either kit
(`the_two_libraries_meet_over_the_same_scripts` in
[`tests/signed_paths.rs`](../tests/signed_paths.rs)).

A kit without an endpoint that signs is built the same way.
[`tests/common/mod.rs`](../tests/common/mod.rs) does it with the
fixture as the only other app.

`RecoverableKit` dereferences to kaa-account's `Kit`, so everything
[kaa-account's guide for type authors](../../../account/docs/types.md)
lists is available on it.
