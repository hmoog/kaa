# Tests

124 tests in eleven files. Every transaction in them runs in Rusty Kaspa's
script engine with covenant rules on. That is local execution, not
acceptance by a node. Every key, seed and coin is a public test value.

```sh
cargo test                       # everything
cargo test --test necessity      # one file
cargo test --test bounds -- --nocapture           # prints the sizes it measures
```

In every file but `path.rs` the account names the one-time-signature
sigscheme directly. In every file but `layouts.rs` the account is
input 0, the controller is input 1, and the coins follow from input 2.

| File | Tests | What it shows |
| --- | ---: | --- |
| [`spend.rs`](spend.rs) | 8 | The life of an account that names the controller directly: open, receive at the address, pay by one signature, pay again, start a fresh chain with the last key. The opening of the controller is one output of this script. The key points the account at another controller, and the old chain signs for it no more. The library points an account neither at itself nor at zero. It pays no output that nobody can spend (OP_RETURN, a script that does not parse, the receive script of account ID zero), though the scripts take each, and no output of the caller's that continues the lineage of the account or of the controller. The smallest spend is the account and its controller, 2 inputs and 2 outputs. The message bytes equal the ones [docs/protocol.md](../docs/protocol.md) gives, and its last word is the engine's signing hash, the same after the compute budgets and the storage mass are committed. A lock time is signed and carried. |
| [`adversarial.rs`](adversarial.rs) | 27 | A signed transaction with one thing changed is refused: payee, amounts, outputs, coins, the two successors, metadata, bindings, proof, positions, each also with a fresh helper signature. Nothing can be appended to it. The helper signature: a changed transaction is refused with the owner's witness, with a fresh helper signature beside the signed `m`, and with the new hash as `m`, and a helper signature by another key, of another length or under a weaker hash type is refused. The signing hash leaves out the amounts of the other inputs. Where the owner's key signs the changed layout itself, the test says what still refuses: the account when the controller is not right after it, the coins when their account is not in the transaction. |
| [`replay.rs`](replay.rs) | 11 | A signature serves one transaction: not a later guard, not another one-time-signature sigscheme, not another account that names the same one. Chain order and the last key's replacement head. And the script accepting two transactions under one key, which only the journal prevents. |
| [`tokens.rs`](tokens.rs) | 14 | KCC-20 tokens of the reference implementation: received by account ID or at the address without the account's keys, moved with KAS by one signature, signed for output by output, never carried along unsigned. Tokens follow the account wherever its key moves it. A spend with tokens has no bound. What the signer refuses and why. |
| [`bounds.rs`](bounds.rs) | 3 | There is no bound: a spend of 30 coins, 32 inputs, and one of 12 payees, 14 outputs, pass under committed budgets and the relay fee floor, and the controller runs about the same script units however large the spend. Each prints its size with `-- --nocapture`. |
| [`necessity.rs`](necessity.rs) | 19 | Each rule of the one-time-signature sigscheme's script (`sigscheme.ag`), removed in a compiled copy: the transaction the shipped script refuses and the copy accepts. The two checks of the helper signature and `m` in the message are among them, and the check of the one-time signature is cut as a whole once. Rules with no such transaction are recorded as such, with what covers for them. One case cuts nothing: two one-time-signature sigschemes sign one transaction, and every input passes the shipped script. |
| [`path.rs`](path.rs) | 7 | The controller behind controllers it does not know. A fixture stands between the account and the controller, once and twice. The controller signs one input further back for each, its signature covers every policy, and a token moves from behind a policy. The library refuses what it can see is wrong with a path, a policy that comes back changed among it unless the spend says it is a repair, a policy that holds the input before it behind an account that moves, and a policy that asks for a controller the spend does not hold. The journal runs the rest in the script engine before it binds a key. A copy of the journal that signs such a spend through `Wallet::sign` uses its key up, and the assembly refuses the transaction. |
| [`layouts.rs`](layouts.rs) | 4 | The account away from input 0. The witness says where the account stands, and a witness that points anywhere else, at the coin in front of it, at a coin, at the controller itself, past the last input or at minus one, is refused. The library refuses such an index before anything is signed. Two accounts with controllers of their own pay in one transaction, and each signature is needed. Two accounts that name one controller never act in one transaction, in any order of the inputs, and the library refuses them in every order. |
| [`generated.rs`](generated.rs) | 6 | The checked-in Silverscript is current, the app holds one actor with one entry, the script has no bound and holds the public helper key, the compiled script holds one check against the engine and one against the stack and checks the helper's length first, the script has the recorded size, and the verifier is a file of its own, `ots.ag`, which the script imports. |
| [`tags.rs`](tags.rs) | 2 | Every tag of the package is a private one-byte constant of `src/ots.rs`, no two alike, each spelled once, in the Rust function that makes its hash. The three hashes a script computes have the same byte, spelled once, in the function of `contracts/ots.ag` for that hash. The script writes each out as the body of that function with its own arguments and hashes nothing else. Run in fixtures, each of those three Argent functions, and the script's own expression of each, gives the bytes of its Rust function. |
| [`wallet_journal.rs`](wallet_journal.rs) | 23 | The signing journal: one message per key, crash points, damaged files, two processes, no secrets in output. `Wallet::sign` and `Wallet::authorize` both take a checked spend and refuse alike. A key of the chain can move the account, and nobody raises a signed fee. And what it cannot prevent or repair: a restored copy that signs twice, and a stuck chain, which is the end of an account that names the controller directly. |

`generated.rs` runs no transaction. It compares files, sizes and
sources.

Test names say "controller" for the one-time-signature sigscheme. One
name stands in two files:
`the_controllers_successor_stands_at_its_own_index` is a test of
`adversarial.rs` and a test of `necessity.rs`.

The tests of this controller together with a recovery policy
live in the other package,
[kaa-policy-recovery](../../policy-recovery/tests/README.md):
[`tests/signed_paths.rs`](../../policy-recovery/tests/signed_paths.rs)
for one recovery policy with key chains in its two slots, and
[`tests/signed_chain.rs`](../../policy-recovery/tests/signed_chain.rs)
for a chain of levels and its repairs. That package takes this crate
as a dev-dependency. This crate does not depend on it, and no test here
runs a recovery policy or a placeholder.

## Fixtures

[`common/mod.rs`](common/mod.rs) holds the fixtures: the compiled
scripts, key chains (`Chain`), funding, and the openings.
`open_ots` and `open_account_naming` open one output each.
`open_account` makes the two openings of an account that names a
controller directly. `spend` is a plan in that layout, with no path.
`Raw` is the same transaction described piece by piece, so that a test
can build it wrong on purpose. The token fixtures are there too: the
reference token rebuilt from the submodule `upstream/kcc20-reference`,
its public minter, and token witnesses written by hand.

[`contracts/pass.ag`](contracts/pass.ag) is the fixture of `path.rs`: a
controller that holds no key, names one output, asks for it among the
inputs and comes back as it is at the output with its own index. It has
no rule about the account. `path.rs` compiles it and hands it to the
library as a policy. It stands for any controller between an account and
this one. It is not a shipped type.

[`contracts/hashes.ag`](contracts/hashes.ag) is a fixture of
`tags.rs`. It imports `contracts/ots.ag` and has one entry per tagged
hash a script computes, which passes only if the function gives exactly
the bytes handed in. `tags.rs` writes a second fixture of the same kind
when it runs, from the expressions of `contracts/sigscheme.ag` as they
stand there, and does not keep it. Neither is a shipped type.

Every opened output holds 2 KAS (`RESERVE`), and payments pay the
common fee of 5,000,000 sompi (`FEE`). A payment returns two outputs of
2 KAS. Storage mass penalizes small outputs, and beside one large input
it sets the relay fee floor: the payment of `bounds.rs` that fans one
coin of 700 KAS out to twelve payees has a floor of 4,169,700 sompi.
The common fee covers that one too. Payments that move tokens pay three times the
common fee, because a token input carries the token program in its
witness and a token output is small.

## How a refusal is checked

A test that expects a refusal first checks that the untampered
transaction passes, then names the input whose script must fail. A
transaction that fails for an unrelated reason would otherwise prove
nothing.

`assert_rejected` also requires the transaction to be well bound: every
output bound to a covenant continues that of the input that admits it,
or starts one. The engine refuses any other transaction before a script
runs, and such a failure says nothing about a script. Where that is the
point of a case, the test says so with `assert_not_well_bound`
(`the_signature_covers_every_policy` in [`path.rs`](path.rs)).

Two scripts stand in front of every coin in a payment: the account's
and the one-time-signature sigscheme's. A change is often refused by
both. A test asserts on the input that enforces the rule it is about.
Where both refuse, it says so and asserts each. Where one input must be
the only one that refuses, it runs every other input and requires it to
pass.

`necessity.rs` goes one step further. Each case runs the same
transaction against the shipped script, which must refuse it, and
against a copy with one rule cut out, which must accept every input of
it. A copy is another script, so each case opens its own
one-time-signature sigscheme and account.

## One-time keys in tests

Most tests sign with a raw `SigningKey` and no journal, so that they can
sign things the journal would refuse. Only `wallet_journal.rs`, two
tests in `tokens.rs`, one in `path.rs` and the demo use `Wallet`.
Signing raw gives up the one-time guarantee. Do not copy that pattern
into a wallet.

## Build time

The first build compiles Rusty Kaspa's script engine and takes several
minutes. `necessity.rs` compiles a copy of the script for each rule it
removes and takes the longest to run.
