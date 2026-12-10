# The crate

`kaa-policy-recovery` as a Rust library. It is one file,
[`lib.rs`](lib.rs). It knows the script of this package and no
other controller. It knows no sigscheme and no other policy, and it
depends on none. It authorizes nothing and signs nothing. Nothing in it
talks to a node: callers supply outpoints and UTXO entries they have
verified on their intended network.

| Item | What it holds |
| --- | --- |
| `Scripts` | The compiled script. `compile` builds `contracts/`. `kit` and `kit_holding` put it into a kaa-account kit together with the apps of whatever stands in the slots. `apps` hands the app to a kit that another library assembles. `script_bytes` gives the compiled size. `compile_edited` builds a copy of the sources after an edit: the tests use it to remove one rule, and a copy is another script. |
| `RecoverableState`, `Recoverable` | The two names, and the live output of one recovery policy. `RecoverableState::check` refuses names that cannot be two controllers of it: see below. `Recoverable` implements kaa-account's `Controller`: `Recoverable::script`, `Recoverable::genesis` and `Recoverable::verify_genesis` give its output script, its opening transaction and the check of an opening, `check` and `check_named_by` say whether an output is the controller it claims to be and whether an account names it, and `successor` reads the controller out of a transaction that spent it: the one output bound to the input it was spent at, wherever it stands. `Recoverable::unlock_spend` and `Recoverable::unlock_recovery` are its two witnesses. `spend_policy` and `recovery_policy` hand the controller out as a `Policy`: see below. |
| `RECOVERABLE`, `SOURCES`, `BESIDE_ACCOUNT` | The actor as a kit names it, the contract source, and the index of a controller beside its account. |

The closed policy, which a slot names to be closed, is not here. It is
the crate [kaa-policy-closed](../../policy-closed/src/README.md), with
its own `Closed`, `ClosedState` and `Closed::verify_genesis`.

There is no kit of this package's own. `Scripts::kit` gives kaa-account's
`Kit` with these scripts in it, and every function here takes that kit.
`Controller::verify_genesis` is the check of an opening: the funding
transaction binds exactly one output, that output holds the expected
script with the stated state, and its covenant ID is the one derived
for a lineage that starts with it alone.

`Coin::check_live` and `Coin::continued` are not defined here. They are
in kaa-account: whether a coin is a live output of a covenant under a
given script, and whether an output of a transaction continues a
covenant. `Recoverable::check` and `successor` rest on them, and so can
the code of any other controller.

## The controller as a policy

A recovery policy checks no signature. The script that spends it
is complete before anything is signed. So the library hands the
controller out as a `kaa_account::Policy`: its covenant ID, its output,
the complete signature script that spends it, and the script of its
successor. It also says what this crate knows of the policy: the
controller its path asks for among the inputs (`Policy::asks_for`) and
the two names its successor holds (`Policy::names`). The spend builder of
kaa-account, which every signing library shares, lays the policy between
the account and the controller that signs. It needs nothing else of
this crate, and this crate needs nothing of it.

| Constructor | The policy | What it refuses |
| --- | --- | --- |
| `Recoverable::spend_policy(kit)` | The controller on its spend path. It comes back as it is: the successor's script is the one its output holds. It holds the input before it (`Policy::holds_input_before`), and the library that lays it in checks that. It asks for the spend controller and names both controllers it holds. | A controller that is not the live output it claims to be: another covenant ID than its output carries, or other names than its script holds. |
| `Recoverable::recovery_policy(kit, next)` | The controller on its recovery path. It comes back naming `next`. It asks for the recovery controller and names the two names of `next`. | The same, and a `next` that `RecoverableState::check` refuses: a zero name, one output in both slots, or the controller's own ID. |

`a_policy_is_made_only_of_a_controller_that_is_what_it_says` in
[`tests/signed_paths.rs`](../tests/signed_paths.rs) shows the refusals
of a controller that is not what it says, for both constructors, and
the refusals of a repair that would install the controller's own ID,
zero, or one output in both slots.

The script takes each of those names. The controller's own ID opens
the path that names it to anybody
(`a_recovery_that_installs_the_controllers_own_id_opens_that_path_to_anybody`
in [`tests/paths.rs`](../tests/paths.rs)). Zero closes the path that
names it (`a_recovery_that_installs_zero_closes_that_path_like_any_dead_name`).
One output in both slots opens both paths with what was meant to open
one (`one_output_in_both_slots_opens_both_paths`). Those tests build the
transactions past the library, and assert the library's refusal first.

`recovery_policy` does not know which account the controller serves, so
it makes a policy that installs the covenant ID of that account. After
that repair anybody pays from the account
(`a_recovery_that_installs_the_accounts_id_opens_the_account_to_anybody`
in [`tests/paths.rs`](../tests/paths.rs)). The spend builder knows the
accounts of a spend, and refuses to sign a policy that comes back naming
one of them (`a_repair_that_names_an_account_of_the_spend_is_refused`
in [`tests/signed_paths.rs`](../tests/signed_paths.rs)). What a name
leads to outside the spend no library here can see: a name that no
output carries passes. See
[kaa-account's guide for type authors](../../account/docs/types.md#a-wrong-name-is-not-caught).

The spend builder reads off a policy what the policy says. It follows each
policy to the controller it asks for, and refuses a policy that asks for a
controller the spend does not hold
(`another_key_chain_does_not_open_the_spend_path`), a policy that no
account of the spend leads through to the controller that signs, and
two policies that ask for each other
(`a_way_that_goes_round_in_a_circle_is_refused`). A policy that says
nothing of what it asks for is taken as it is given. Its own script
refuses a transaction without the output it names, so a signer whose
key signs once runs the whole transaction before it binds a key
(`the_journal_runs_the_whole_path_before_it_binds_a_key`).

The builder also reads whether a policy comes back under another script
than it has (`Policy::changed` of kaa-account). A policy of `spend_policy`
comes back as it was. A policy of `recovery_policy` comes back changed
whenever `next` differs from the names the controller holds. The
builder signs for a policy that comes back changed only when the spend
says it is a repair, so a journal that is asked for a payment changes
no controller but its own. Said to be a repair, it still refuses the
repair of a controller that no account of the spend leads through, and
signs it once the caller names that controller's account as well
(`a_payment_repairs_nothing_on_the_side` in
[`tests/signed_paths.rs`](../tests/signed_paths.rs)). Whoever lets a
key sign a repair has to read which policies change and what each new
name is the ID of.
[docs/controller.md](../docs/controller.md#used-from-a-signing-library)
has the details.

## What the library checks, and what it leaves to the caller

- `RecoverableState::check` refuses names that cannot be two
  controllers of this one: a zero name, one output in both slots, and
  the controller's own ID. It runs wherever the library builds or
  verifies a state: `Recoverable::genesis`, `Recoverable::verify_genesis`
  and `recovery_policy`
  (`a_path_that_names_zero_opens_for_nothing`,
  `one_output_in_both_slots_opens_both_paths`,
  `a_recovery_that_installs_zero_closes_that_path_like_any_dead_name`
  and
  `a_recovery_that_installs_the_controllers_own_id_opens_that_path_to_anybody`
  in [`tests/paths.rs`](../tests/paths.rs), and
  `a_policy_is_made_only_of_a_controller_that_is_what_it_says`). The own
  ID at an opening is refused in code and not shown by a test: the
  covenant ID derives from the opening's outputs, which hold the state,
  so no test can write it into that state.
- `Recoverable::unlock_recovery` builds the witness of a repair for any
  two names, and the script refuses none. It is for code that builds a
  transaction by hand, as the tests do to show what the script does.
  [docs/security.md](../docs/security.md) lists what a repair can
  install.
- Neither policy constructor looks at what a name leads to. A name that
  no output carries passes both.
- The crate assembles no payment and no repair. It hands out scripts,
  witnesses and policies. The spend builder of kaa-account brings the
  assembly, with the library of the sigscheme that signs, because the
  sigscheme is what authenticates the transaction. The tests
  with the fixture build their transactions by hand
  ([`tests/common/mod.rs`](../tests/common/mod.rs)).
- A check of an opening says what a lineage started as. The caller must
  establish that the funding transaction was accepted on the intended
  network, and must check the opening of each output a controller names.

## Together with a sigscheme

No sigscheme's crate depends on this one, and this one depends on none.
Whoever composes the two takes both libraries. Each library builds a
kit of its own over the same apps. This is what
[`examples/chain.rs`](../examples/chain.rs) and
[`tests/keys/mod.rs`](../tests/keys/mod.rs) do with
`kaa-sigscheme-ots`, which is a dev-dependency of this crate:

```rust
let framework = Framework::compile(build_dir)?;               // kaa-account: the account and the address
let scripts = Scripts::compile(build_dir)?;                   // the recovery policy
let signing = kaa_sigscheme_ots::Scripts::compile(build_dir)?;   // a sigscheme that signs

let rec = scripts.kit(&framework, &signing.apps())?;          // this library's kit
let ots = signing.kit(&framework, &scripts.apps())?;          // the signing library's kit

let payment = vec![controller.spend_policy(&rec)?];           // a payment through the controller
let repair = vec![controller.recovery_policy(&rec, &next)?];  // a repair that installs `next`
```

The signing library takes such a list as the path between the account
and its own controller. A script is the same bytes through either kit
(`the_two_libraries_meet_over_the_same_scripts` in
[`tests/signed_paths.rs`](../tests/signed_paths.rs)).

A kit without a sigscheme that signs is built the same way.
[`tests/common/mod.rs`](../tests/common/mod.rs) does it with the
closed policy of kaa-policy-closed and the fixture as the other apps,
and [`tests/keys/mod.rs`](../tests/keys/mod.rs) and the example put the
closed policy into both kits as well.

Both kits are kaa-account's `Kit`, so everything
[kaa-account's guide for type authors](../../account/docs/types.md)
lists is available on them.
