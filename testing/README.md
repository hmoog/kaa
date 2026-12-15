# kaa-testing

What the tests, walkthroughs and benchmarks of every crate share. No
library depends on it: each crate lists it under its dev-dependencies
only.

| Path | What it holds |
| --- | --- |
| [`src/transaction_test_ext.rs`](src/transaction_test_ext.rs) | `TransactionTestExt`: runs an input of a transaction in Rusty Kaspa's script engine with a budget or none (`run_with`, `run`), asserts that inputs pass (`assert_passes`, `assert_accepted`) or that exactly the given ones are refused by their own scripts (`assert_rejected`, `assert_refused_by`), checks that the covenant bindings are well formed (`well_bound`, `assert_well_bound`), and signs an ordinary input (`sign_ordinary`). |
| [`src/budget.rs`](src/budget.rs), [`src/measurement.rs`](src/measurement.rs) | `Budget`, and `Measurement`: a transaction's size, mass and relay fee floor. |
| [`src/amounts.rs`](src/amounts.rs) | `KAS`, and the `RESERVE` and `FEE` of the tests. |
| [`src/script_public_key_test_ext.rs`](src/script_public_key_test_ext.rs), [`src/coin_test_ext.rs`](src/coin_test_ext.rs), [`src/input_sig_script_test_ext.rs`](src/input_sig_script_test_ext.rs) | The public test keys and ordinary coins: `ScriptPublicKey::ordinary` and `other`, `Coin::funding` and `ordinary`, and `InputSigScript::ordinary`, their witness. `back` is what comes back for a coin in its lineage. |
| [`src/kit_test_ext.rs`](src/kit_test_ext.rs) | `KitTestExt`: deposits to an account's address (`deposit`, `deposit_tx`), and `change` back to it. |
| [`src/plan.rs`](src/plan.rs) | `Plan`: a transaction made of one `Spend` of kaa-devkit-argent, with the outputs after its successors, a lock time and an order of the outputs. It says where each part stands, builds the transaction through `Spend::append` and `Kit::assemble` or `Kit::prove`, and lays the same transaction out by hand, without a check, for a test that changes it into one the library would not build. |
| [`src/without_rule.rs`](src/without_rule.rs) | `WithoutRule`: `without_rule` on an `Account`, an `Address` or a `Kit` takes one rule out of the script, and `replacing` puts given code in its place, for a test that shows what the rule stops. |
| [`src/is_standard.rs`](src/is_standard.rs) | `IsStandard`: whether an `Account` or an `Address` is the standard one, its standard script with its own covenant ID in the slot. The framework makes no other. |
| [`src/token_test_ext.rs`](src/token_test_ext.rs) | `TokenTestExt`: the KCC-20 reference token, compiled from its source and accepted only if it is the program it publishes (`Token::reference`, `rebuild`, `compile`). Needs the submodule `upstream/kcc20-reference`. |
| [`src/token_state_test_ext.rs`](src/token_state_test_ext.rs), [`src/token_output_test_ext.rs`](src/token_output_test_ext.rs), [`src/token_coin_test_ext.rs`](src/token_coin_test_ext.rs), [`src/mutable_transaction_test_ext.rs`](src/mutable_transaction_test_ext.rs) | What a test does with the token: `TokenState::key_held`, `TokenOutput::of`, `TokenCoin::from_output`, and `signature_by`, the signature a key holder's witness carries. |
| [`src/minter.rs`](src/minter.rs) | `Minter`, which mints the reference token. |

Every key and coin here is a public test value. Never use one with real
funds.

**Taking a rule out.** The tests show what each rule of a script stops by
taking it out of a copy. For the account and the address, `without_rule`
puts code that does nothing of the rule in place of its block, padded
with `OpNop`, in the open bytes of kaa-core-account: the script keeps its
length, so the account's successors carry the same copy. A kit with the
rule taken out opens accounts with that copy, which have their own
account IDs. Any build can write those bytes, and `IsStandard` tells
such a script apart. The controllers are compiled from Argent,
and the functions that compile an edited copy exist only with the
feature `test-hooks` of the crate whose script it is, which only its own
tests turn on.
