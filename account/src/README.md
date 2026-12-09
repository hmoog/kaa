# The crate

`kaa-account` as a Rust library. It knows the two scripts and no type.
Nothing here talks to a node: callers supply outpoints and UTXO entries
they have verified on their intended network.

| Module | What it holds |
| --- | --- |
| [`framework.rs`](framework.rs) | `Framework` compiles the two contracts. `Kit` is a transaction builder over them and any further apps, with the derivations a wallet needs: account script, receive script and address, witnesses, the opening transaction. `Account`, `AccountState`, `Coin` and `Output` describe what a transaction is built from. `Step` is a controller of some type on the way from the account to the controller that signs, as the crate of that type hands it to the crate of the signer: its output, the script that spends it and the script of its successor. `Step::changed` says whether it comes back under another script than it has, which is all a signer can read about what a step does. `Step::holds_input_before` says whether its script asks the input right before it to come back as it was, and `Step::check_laid_in` refuses a layout that breaks that. `check_paired` checks a finished transaction before it is signed: each account is followed by the controller it names, its successor stands at the output of its own index, and no two accounts name one controller. `Account::enter` refuses an index the transaction does not stand at. `check_live` and `continued` are what the code of a controller asks of its own output. |
| [`kcc20.rs`](kcc20.rs) | KCC-20 tokens held by an account. `Token` reads or rebuilds a token program that somebody else published. `TokenState`, `TokenCoin` and `Transfer` describe a transfer. The free functions check it and lay it out inside a transaction of the account. No script of the framework knows about tokens. See [docs/tokens.md](../docs/tokens.md). |
| [`genesis.rs`](genesis.rs) | `verify_singleton_genesis` and `verify_account_genesis`: the check that a covenant ID belongs to exactly one output of the expected script. |
| [`vm.rs`](vm.rs) | Runs a transaction's inputs in Rusty Kaspa's script engine with covenant rules on, commits storage mass, and measures size, mass and the relay fee floor. |

## For a type's own crate

A type compiles its own app and puts it into a kit:

```rust
let framework = Framework::compile(build_dir)?;
let kit = framework.kit(&[&my_type_artifact])?;
```

The parts it then builds from are listed in
[docs/types.md](../docs/types.md#building-a-type-with-this-crate).

A wallet that also moves tokens gives the kit their programs:

```rust
let token = Token::rebuild(&configuration, &source, build_dir)?;
let kit = framework.kit_holding(&[&my_type_artifact], &[&token])?;
```

`framework::entry_witness` builds a signature script directly, without
the Argent runtime's own checks. It exists so that a test can construct
a transaction the runtime would refuse to build.
