# Contracts

The two scripts of the framework, written in
[Argent](https://github.com/argent-lang/argent). Each is an app of its
own with one actor and one entry.

| File | Actor | Compiled | What it is |
| --- | --- | ---: | --- |
| [`account.ag`](account.ag) | `Account` | 155 bytes | The account: holds its controller's covenant ID and is spent only beside it. |
| [`asset.ag`](asset.ag) | `Asset` | 59 bytes | An asset: native KAS at the account's receive address, spent only beside the account. |

Neither file imports anything, and no account type is compiled with
them. Writing or replacing a type changes neither script, so it changes
no account's script hash and no receive address.

There is no script for tokens. A KCC-20 token held by an account names
the account ID as its owner, and the token's own script asks for the
account. A token can name the receive address instead, and then asks
for an asset. See
[docs/tokens.md](../docs/tokens.md).

## `generated/`

The Silverscript the pinned Argent compiler produces from the two files.
It is checked in so that what actually runs can be read and diffed. A
test fails if it is stale:

```sh
cargo test --test generated                          # compare
KAA_UPDATE_GENERATED=1 cargo test --test generated   # rewrite
```

## Compiling by hand

```sh
../upstream/argent-lang/argent/target/debug/argentc build contracts/account.ag --out build/account
```

The crate compiles both itself through `Framework::compile`.

[docs/account.md](../docs/account.md) explains each rule and what it is
for.
