# Contracts

The two scripts of this package, written in
[Argent](https://github.com/argent-lang/argent). Each is an app of its
own with one actor.

| File | Actor | Entries | Compiled | What it is |
| --- | --- | --- | ---: | --- |
| [`policy.ag`](policy.ag) | `Policy` | `spend()`, `recover(next_spend, next_recovery)` | 247 bytes | The recoverable policy. It holds the covenant IDs of its spend controller and of its recovery controller and is spent only beside one of them. |
| [`closed.ag`](closed.ag) | `Policy` | `never()` | 109 bytes | The placeholder. It refuses every transaction, so a path that names an output of it is closed. |

Neither file imports anything, and neither verifies a signature. The
recoverable policy holds no key and asks for one of the two outputs it
names among the inputs. The placeholder is a policy that names nothing
and refuses everything. A sigscheme, which checks a signature, is a
script of another package. None is compiled with these two.
For two given names the recoverable policy's script is the same
bytes whatever else a kit holds
(`the_two_libraries_meet_over_the_same_scripts` in
[`tests/signed_paths.rs`](../tests/signed_paths.rs)).

Handing the controller out as a policy for the library of whatever signs
is a matter of [`src/`](../src/README.md) alone. No rule of a script is
involved.

`each_app_holds_one_actor_with_the_expected_entries` and
`the_script_sizes_are_the_recorded_ones` in
[`tests/generated.rs`](../tests/generated.rs) hold the table above
against the compiled scripts.

What the tests put into the slots is not in this directory. The fixture
is [`tests/contracts/open.ag`](../tests/contracts/open.ag), and the
library does not compile it. The one-time-signature sigscheme of the
tests that sign is the contract of
[`kaa-sigscheme-ots`](../../sigscheme-ots/README.md), a
dev-dependency.

[docs/controller.md](../docs/controller.md) explains each rule and names
the test that shows it.

## `generated/`

| File | From |
| --- | --- |
| [`generated/policy/Policy.sil`](generated/policy/Policy.sil) | `policy.ag` |
| [`generated/closed/Policy.sil`](generated/closed/Policy.sil) | `closed.ag` |

This is the Silverscript the pinned Argent compiler produces from the
two files. It is checked in so that what is compiled into a script can
be read and compared without a build. It also shows the rules the
compiler writes for `emits next`, which stand in no source file.

`checked_in_silverscript_is_current` in
[`tests/generated.rs`](../tests/generated.rs) compiles both contracts
and compares the result with the two files byte for byte. It fails if
one of them is missing or stale, and if the directory holds any other
file.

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
../../upstream/argent-lang/argent/target/debug/argentc build contracts/policy.ag --out build/policy
```

The Silverscript is then in `build/policy/sil/`. The crate compiles
both contracts itself through `Scripts::compile`.
