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
cargo run -p kaa-examples-sigscheme-ots-wallet --example demo        # open, receive, pay KAS and tokens, change controller
cargo run -p kaa-examples-sigscheme-ots-contract --example bench     # transaction sizes and mass
cargo run -p kaa-examples-policy-recovery-contract --example chain   # two levels of recovery: payments and repairs
```

Every key and coin in the tests and walkthroughs is a public test value.
Nothing is submitted to a network.

The scripts in [`.github/scripts/`](../.github/scripts) keep the code in
shape: [`fmt.sh`](../.github/scripts/fmt.sh) formats the workspace with
nightly rustfmt and its TOML files with taplo,
[`check.sh`](../.github/scripts/check.sh) runs clippy, the build without
`std` (target `riscv32imac-unknown-none-elf`), rustdoc and the document
check, and [`reflow.sh`](../.github/scripts/reflow.sh) rewraps the
comments of the Rust and the Argent files to their width. Do not run
`cargo fmt --all`: that also rewrites the path dependencies under
`upstream/`. CI
([`.github/workflows/ci.yml`](../.github/workflows/ci.yml)) runs
`fmt.sh --check`, `check.sh`, `cargo test --workspace` and the three
walkthroughs on every pull request and every push to `main`. The log of
a run holds what the walkthroughs print.

## Pinned versions

| Dependency | Version |
| --- | --- |
| Argent, compiler and runtime | submodule `upstream/argent`, commit `5f74aea` of `github.com/hmoog/argent`: commit `0c688a1` of `github.com/argent-lang/argent` with `TxBuilder::build_unsigned` and the builtins `OpSigHash`, `OpSphincs` and `OpWotsC` added |
| KCC-20 reference token, tests and walkthroughs only | submodule `upstream/kcc20-reference`, commit `27f8403` of `github.com/argent-lang/kcc20-reference` |
| `kaspa-consensus-core`, `kaspa-addresses`, `kaspa-hashes`, `kaspa-txscript`, `kaspa-txscript-errors` | `=2.3.0` |
| Source of the Kaspa crates | commit `9fed92b` of `github.com/kaspanet/rusty-kaspa`, the head of pull request 1201 into the branch `pq`, as a patch over the release |
| `silverscript-abi` | `=1.0.3` |
| Source of Silverscript | commit `53b28e7` of `github.com/hmoog/silverscript`: the release 1.0.3 with the builtins `OpSigHash`, `OpSphincs` and `OpWotsC` added, as a patch over the release |
| `blake3` | `1.8.5` |
| `secp256k1` | `0.29` |
| `slh-dsa` | `=0.2.0`, the version the script engine verifies with |
| Rust | 1.95.0 or later, edition 2024 |

Versions are set once in the [workspace manifest](../Cargo.toml), and
`Cargo.lock` is checked in. Each crate with an Argent script ships the
artifact the compiler wrote for it, checked in beside the Silverscript,
and a test in the crate fails if either is not what the pinned compiler
produces. The account and the address are written by hand, and
`core/account/tests/scripts.rs` pins them opcode by opcode.

The Kaspa crates are built from pull request 1201 into Rusty Kaspa's
branch `pq`, not from the release: the release 2.3.0 with the opcodes
`OpSphincs`, `OpSigHash` and `OpWotsC` added. The branch activates its
opcodes on testnet 14 and on no other network. Silverscript and Argent
are built from forks that compile the three opcodes as builtins of the
same names. The script engine runs here with the opcodes on, in the
wallet kit and in Argent's runtime. The one-time-signature sigscheme's
script uses `OpSigHash` and `OpWotsC`
([how](../examples/sigscheme/ots/docs/protocol.md)), and the SLH-DSA
sigscheme's uses `OpSigHash` and `OpSphincs`
([how](../examples/sigscheme/slh-dsa/README.md#how-it-works)).
