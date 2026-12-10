# Tests

6 tests in two files. Every transaction in them runs in Rusty Kaspa's
script engine with covenant rules on. That is local execution, not
acceptance by a node. Every key and coin is a public test value.

```sh
cargo test                                           # everything
cargo test --test refusals                           # one file
KAA_UPDATE_GENERATED=1 cargo test --test generated   # rewrites contracts/generated/
```

| File | Tests | What it shows |
| --- | ---: | --- |
| [`refusals.rs`](refusals.rs) | 3 | A closed policy is opened as one output, and the opening of another script is no opening of one. Two closed policies are one script under two covenant IDs. Its script refuses the only witness it has, with its successor in place and without. An account that names a closed policy is refused beside it, for a payment of its coin and for a move to another controller, and without it the account refuses. A closed policy is stored and read back as it was, and a stored state with a field is refused. |
| [`generated.rs`](generated.rs) | 3 | The checked-in Silverscript is current. The app holds one actor with one entry, which takes no argument and refuses with `require(false)`, the state holds no field, and the source names no other output. The script has the recorded size. |

`generated.rs` runs no transaction. It compares files, sizes and
sources.

A recovery policy that names a closed policy in a slot is tested in
[kaa-policy-recovery](../../policy-recovery/tests/README.md), which
takes this crate as a dev-dependency.

## Fixtures

[`common/mod.rs`](common/mod.rs) holds the compiled framework and
script, funding coins, the openings of a closed policy and of an account
that names a controller, deposits, and `raw` and `paired`, which build
transactions by hand with the witnesses the library hands out and
without the Argent runtime, so that a test can build what no wallet
would. A closed policy and the account each hold 2 KAS (`RESERVE`), and
a transaction leaves 5,000,000 sompi unspent (`FEE`). A transaction
built by hand commits no compute budget, and every input runs with no
limit on script units.

## How a refusal is checked

`assert_refused_by(tx, entries, refusing)` names the inputs that refuse
a transaction. Every one of them must fail its own script: a failed
`require`, or a read of an input or an output the transaction does not
have. Every other input must pass. Before that, the helper checks that
the covenant bindings of the transaction are well formed: a transaction
that fails there runs no script at all, and its failure would say
nothing about any script.

## What is not shown

- Acceptance by a node, relay and mempool policy.
- That no transaction spends a closed policy. The tests are concrete
  transactions, and the rest is an argument from the source.
- Tokens held by an account that names a closed policy.
