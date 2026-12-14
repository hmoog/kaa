#!/usr/bin/env bash
#
# Formats the Rust and TOML files of the workspace: the packages under crates/ and examples/, and
# the TOML files git tracks. The projects under upstream/ are git submodules at pinned commits and
# no members of the workspace, so they are left alone.
#
# Usage:
#   ./cargo-fmt-all.sh           # apply formatting in place
#   ./cargo-fmt-all.sh --check   # exit non-zero if any file would change (for CI)
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT"

# Parse mode.
CARGO_FMT_ARGS=()
TAPLO_FMT_ARGS=()
case "${1:-}" in
  --check)
    CARGO_FMT_ARGS=(-- --check)
    TAPLO_FMT_ARGS=(--check)
    ;;
  "")
    ;;
  *)
    echo "unknown argument: $1" >&2
    echo "usage: $0 [--check]" >&2
    exit 2
    ;;
esac

# --- Workspace ---
# Without `--all`, which would also format the path dependencies under upstream/.
echo ":: formatting workspace (cargo +nightly fmt)"
cargo +nightly fmt "${CARGO_FMT_ARGS[@]}"

# --- TOML ---
# Only the files git tracks: git lists a submodule as one entry, not its files.
echo ":: formatting TOML files (taplo fmt)"
git ls-files -z '*.toml' | xargs -0 taplo fmt "${TAPLO_FMT_ARGS[@]}"

echo ":: done"
