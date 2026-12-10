# Contracts

The one script of this package, written in
[Argent](https://github.com/argent-lang/argent): one app with one
actor.

| File | Actor | Entries | Compiled | What it is |
| --- | --- | --- | ---: | --- |
| [`policy.ag`](policy.ag) | `Policy` | `spend()`, `recover(next_spend, next_recovery)` | 237 bytes | The recovery policy. It holds the covenant IDs of its spend controller and of its recovery controller and is spent only beside one of them. |

The file imports nothing and verifies no signature. The recovery policy
holds no key and asks for one of the two outputs it names among the
inputs. The closed policy, a policy that names nothing and refuses
everything, is the script of
[kaa-policy-closed](../../policy-closed/contracts/README.md). A
sigscheme, which checks a signature, is a script of another package as
well. Neither is compiled with this one.
For two given names the recovery policy's script is the same
bytes whatever else a kit holds
(`the_two_libraries_meet_over_the_same_scripts` in
[`tests/signed_paths.rs`](../tests/signed_paths.rs)).

Handing the controller out as a policy for the library of whatever signs
is a matter of [`src/`](../src/README.md) alone. No rule of a script is
involved.

`each_app_holds_one_actor_with_the_expected_entries` and
`the_script_sizes_are_the_recorded_ones` in
[`tests/generated.rs`](../tests/generated.rs) hold the table above
against the compiled script.

What the tests put into the slots is not in this directory. The fixture
is [`tests/contracts/open.ag`](../tests/contracts/open.ag), and the
library does not compile it. The closed policy is the contract of
[`kaa-policy-closed`](../../policy-closed/README.md), and the
one-time-signature sigscheme of the tests that sign is the contract of
[`kaa-sigscheme-ots`](../../sigscheme-ots/README.md). Both are
dev-dependencies.

[docs/controller.md](../docs/controller.md) explains each rule and names
the test that shows it.

## `generated/`

| File | From |
| --- | --- |
| [`generated/policy/Policy.sil`](generated/policy/Policy.sil) | `policy.ag` |

This is the Silverscript the pinned Argent compiler produces from the
file. It is checked in so that what is compiled into a script can
be read and compared without a build. It also shows the rules the
compiler writes for `emits next`, which stand in no source file.

`checked_in_silverscript_is_current` in
[`tests/generated.rs`](../tests/generated.rs) compiles the contract and
compares the result with the file byte for byte. It fails if the file
is missing or stale, and if the directory holds any other file.

```sh
cargo test --test generated                          # compare
KAA_UPDATE_GENERATED=1 cargo test --test generated   # rewrite
```

[`tests/necessity.rs`](../tests/necessity.rs) uses the generated
Silverscript a second way. A copy of `policy.ag` with one rule
removed must compile to the shipped Silverscript without the one line
that rule compiles to.

## Compiling by hand

With `argentc` built in the Argent submodule:

```sh
../../upstream/argent/target/debug/argentc build contracts/policy.ag --out build/policy
```

The Silverscript is then in `build/policy/sil/`. The crate compiles the
contract itself through `Scripts::compile`.
