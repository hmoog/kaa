# Building

```sh
git clone --recurse-submodules https://github.com/hmoog/kaa
cd kaa
cargo test --workspace
```

In a clone made without submodules, `git submodule update --init`
fetches them. Inside a crate's folder, `cargo test` runs that crate
alone.

Walkthroughs:

```sh
cargo run -p kaa-examples-sigscheme-ots --example demo        # open, receive, pay KAS and tokens, change controller
cargo run -p kaa-examples-sigscheme-ots --example bench       # transaction sizes and mass
cargo run -p kaa-examples-policy-recovery --example chain     # two levels of recovery: payments and repairs
```

Every key and coin in the tests and walkthroughs is a public test value.
Nothing is submitted to a network.

The scripts in [`.github/scripts/`](../.github/scripts) keep the code in
shape: [`fmt.sh`](../.github/scripts/fmt.sh) formats the workspace with
nightly rustfmt and its TOML files with taplo,
[`check.sh`](../.github/scripts/check.sh) runs clippy, the build without
`std` (target `riscv32imac-unknown-none-elf`), rustdoc and the document
check, and [`reflow.sh`](../.github/scripts/reflow.sh) rewraps comments
to their width. Do not run `cargo fmt --all`: that also rewrites the
path dependencies under `upstream/`. CI
([`.github/workflows/ci.yml`](../.github/workflows/ci.yml)) runs
`fmt.sh --check`, `check.sh` and `cargo test --workspace` on every pull
request and every push to `main`.

## Pinned versions

| Dependency | Version |
| --- | --- |
| Argent, compiler and runtime | submodule `upstream/argent`, commit `3920434` of `github.com/hmoog/argent`: commit `0c688a1` of `github.com/argent-lang/argent` with `TxBuilder::build_unsigned` added |
| KCC-20 reference token, tests and walkthroughs only | submodule `upstream/kcc20-reference`, commit `27f8403` of `github.com/argent-lang/kcc20-reference` |
| `kaspa-consensus-core`, `kaspa-addresses`, `kaspa-hashes`, `kaspa-txscript`, `kaspa-txscript-errors` | `=2.3.0` |
| Source of the Kaspa crates | commit `db20613` of the branch `pq` of `github.com/kaspanet/rusty-kaspa`, as a patch over the release |
| `silverscript-abi` | `=1.0.3` |
| `blake3` | `1.8.5` |
| `secp256k1` | `0.29` |
| Rust | 1.95.0 or later, edition 2024 |

Versions are set once in the [workspace manifest](../Cargo.toml), and
`Cargo.lock` is checked in. A test in each crate with an Argent script
fails if a checked-in generated script is not what the pinned compiler
produces. The account and the address are written by hand, and
`core/account/tests/scripts.rs` pins them opcode by opcode.

The Kaspa crates are built from Rusty Kaspa's branch `pq`, not from the
release: the release 2.3.0 with the opcodes `OpSphincs` and `OpSigHash`
added. The branch activates them on testnet 14 and on no other network.
The script engine runs here without them: nothing in this workspace
switches them on, and no script uses them.
