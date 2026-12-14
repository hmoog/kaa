#!/usr/bin/env bash
#
# Runs cargo clippy on the workspace, treating warnings as errors (matches CI policy), then checks
# the docs: rustdoc, also treating warnings as errors, and the Markdown files. The projects under
# upstream/ are git submodules and no members of the workspace, so they are not checked.
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

# --- Workspace ---
echo ":: checking workspace"
cargo clippy --workspace --all-targets -- -D warnings

# --- Without std ---
# kaa-core-txscript and kaa-core-account run without `std`, for a zkVM too. A target without a standard library
# proves it: a dependency that needs `std` would fail to build there. Needs the target installed:
# `rustup target add riscv32imac-unknown-none-elf`.
echo ":: checking the crates without std"
cargo clippy -p kaa-core-txscript -p kaa-core-account --target riscv32imac-unknown-none-elf -- -D warnings

# --- Feature-gated code ---
# The tests of the sigschemes and the policy turn on their crate's `test-hooks` feature, so the
# pass above compiles those libraries with it on. Check them as everyone else builds them, without
# it, lest code that only the hooks use go unnoticed.
echo ":: checking libraries without test-hooks"
cargo clippy --workspace -- -D warnings

# --- Docs ---
# Public items, which catches a public doc linking to a private item, then private items too,
# which catches a broken link in a private item's doc.
echo ":: checking rustdoc"
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items

# Every relative link resolves, and every test the Markdown names exists.
echo ":: checking Markdown"
python3 docs/tools/check_docs.py "$ROOT"

echo ":: done"
