# Examples

One example, [`chain.rs`](chain.rs): a walkthrough of an account behind
a chain of recovery policies, with a real signature scheme at
every level.

The library of this package knows no sigscheme. The example takes
[`kaa-sigscheme-ots`](../../sigscheme-ots/README.md) as a
dev-dependency: the one-time-signature sigscheme, which signs
the whole transaction. Each recovery policy hands itself out as
a `Policy`, on its spend path or on its recovery path, and the signing
library lays the policies between the account and the controller that
signs. Every key chain has a signing journal of that library, and the
journal runs each transaction in the script engine before it binds a
key. It signs for a policy that comes back changed only when the spend
is marked as a repair, and the example marks its two repairs. The
closed policy that the last level names is the script of
[`kaa-policy-closed`](../../policy-closed/README.md), a dev-dependency
as well.

```sh
cargo run --example chain
```

It needs the upstream submodules the tests need: see
[Try it](../README.md#try-it).

## What it walks through

The step titles are the ones the example prints.

| Step | What it shows |
| ---: | --- |
| 1 | **Compile the framework, the recovery policy and a sigscheme that signs.** The five script sizes. None of the three libraries depends on another. |
| 2 | **An account that names a key chain directly.** It pays 10 KAS with three inputs: the account, the controller that signs, and the coin. Nothing stands between the account and its key chain. |
| 3 | **Open three levels of recovery.** Each level names a key chain to spend and the level below to recover. Level 3 names a closed policy that refuses everything. Level 1 names the key chain the account already has. |
| 4 | **Key chain 1 signs the account over to level 1.** The account's ID and its address stay. |
| 5 | **Pay through level 1.** The same payment with one more input and output. Key chain 1 cannot take the account back out: its journal runs that transaction and refuses, and no key is used. |
| 6 | **Key chain 1 is lost. Level 2 gives level 1 a fresh key chain.** The spend has to say that it is a repair: asked for it as a payment, the journal refuses. One signature of key chain 2 over five inputs. The fresh key chain then pays from the same account and the same address. |
| 7 | **Key chains 1 and 2 are both lost. Level 3 repairs both levels in one transaction.** One signature of key chain 3 over six inputs. |
| 8 | **Nothing repairs the last level.** Level 3 takes its recovery path beside the closed policy it names. Its own script passes, and the closed policy is refused by the script engine. |

For each transaction it signs, the example prints the inputs, the
outputs, the bytes, the fee, the relay fee floor and the script units
of each input. The [README](../README.md#the-walkthrough) has those
numbers. `what_a_repair_costs` in
[`tests/signed_chain.rs`](../tests/signed_chain.rs) asserts the byte
counts of the same four kinds of transaction. Nothing asserts the fee
floors or the script units.

## What it is not

Every key in the example is a public demo value. The journals are
created in a temporary directory from public demo masters, and the
ordinary coins are locked to a key whose secret is the number one.
These keys protect nothing.

Nothing is submitted anywhere. Everything runs offline in Rusty Kaspa's
script engine with covenant rules on. That is local execution, not
acceptance by a node. The example is experimental research code like
the rest of this package: it is not audited, it is not for real
funds or for mainnet, and no claim of post-quantum security is made.
See [docs/security.md](../docs/security.md) for what is and is not
established.
