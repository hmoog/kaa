# kaa-testing

What the tests, walkthroughs and benchmarks of every crate share. No
library depends on it: each crate lists it under its dev-dependencies
only.

| Path | What it holds |
| --- | --- |
| [`src/transaction_test_ext.rs`](src/transaction_test_ext.rs) | `TransactionTestExt`: runs an input of a transaction in Rusty Kaspa's script engine with no budget limit (`run`), asserts that inputs pass (`assert_passes`, `assert_accepted`) or that exactly the given ones are refused by their own scripts (`assert_rejected`, `assert_refused_by`), checks that the covenant bindings are well formed (`well_bound`, `assert_well_bound`), and signs an ordinary input (`sign_ordinary`). |
| [`src/assert_refused.rs`](src/assert_refused.rs) | `assert_refused!`: a call was refused, and with the error a pattern says. |
| [`src/measurement.rs`](src/measurement.rs) | `Measurement`: a transaction's size, mass and relay fee floor. |
| [`src/amounts.rs`](src/amounts.rs) | `KAS`, and the `RESERVE`, `FEE` and `TOKEN_FEE` of the tests. |
| [`src/secrets.rs`](src/secrets.rs) | The secret keys of the tests: `GENERATOR_SECRET`, which the ordinary coins pay to, and `ALICE`, `BOB` and `THIEF`, the token holders and a key that holds no token. |
| [`src/script_public_key_test_ext.rs`](src/script_public_key_test_ext.rs), [`src/coin_test_ext.rs`](src/coin_test_ext.rs), [`src/input_sig_script_test_ext.rs`](src/input_sig_script_test_ext.rs) | The public test keys and ordinary coins: `ScriptPublicKey::ordinary` and `other`, `Coin::funding` and `ordinary`, and `InputSigScript::ordinary`, their witness. `back` is what comes back for a coin in its lineage. |
| [`src/pay.rs`](src/pay.rs) | `pay`: an ordinary payment. |
| [`src/funding.rs`](src/funding.rs) | Funds a controller (`fund`) or an account (`fund_account`) holding `RESERVE`, deposits to an account's address (`deposit`, `deposit_tx`), and gives change back to it (`change_at`). |
| [`src/build.rs`](src/build.rs) | A transaction laid out by hand as an Argent context, built by the runtime over the open controller's app and the apps given (`build`, `build_unsigned`). `genesis` funds one output under any script as the first of a lineage, and `script_of` gives the script of an actor of a given app. |
| [`src/live_test_ext.rs`](src/live_test_ext.rs) | `LiveTestExt`: `back`, what comes back for a controller in its lineage, and `check_named_by`, whether a controller is the live output it claims to be and an account names it. |
| [`src/controller_test_ext.rs`](src/controller_test_ext.rs) | `ControllerTestExt`: `script_len`, the length of a controller's script in a compiled app. |
| [`src/plan.rs`](src/plan.rs) | `Plan`: a transaction made of one `Spend` of kaa-devkit-argent, with the outputs after its successors, a lock time and an order of the outputs. It says where each part stands, signs with a key the test holds (`sign`), builds the transaction through `TxContextExt::spend`, `TxContextExt::signature` and `Spend::assemble` or `Spend::assemble_relayable`, and lays the same transaction out by hand, without a check, for a test that changes it into one the library would not build. |
| [`src/places.rs`](src/places.rs) | `AT_ACCOUNT`, `AT_CONTROLLER` and `FIRST_FREE`: where the parts of a spend stand when the account names its signing controller directly. |
| [`src/input.rs`](src/input.rs) | `Input`: an input and the signature script that spends it, for an account and what the spend does to it (`account`) or with any witness at all (`account_pushing`), a coin at an account's address (`address`) or a coin with no witness yet (`unsigned`, `ordinary`). `raw` and `raw_with` lay such inputs and given outputs out as a transaction, with nothing run, and sign the ordinary coins. |
| [`src/open.rs`](src/open.rs), [`src/open/`](src/open), [`contracts/open.ag`](contracts/open.ag), [`contracts/generated/`](contracts/generated/Open.sil) | `open`: the open controller, a controller whose script checks nothing. `OpenController` is what it holds, a `Controller` and a `SigScheme` of kaa-devkit-argent like any other, whose signature is nothing, so a `Spend` and a `Plan` are built with it. Its live output is a `Live<OpenController>`: `OpenController::open` funds one, `twin` a second one that only its covenant ID tells from the first, `witness` writes its signature script and `controller_after` reads it after a transaction. Then an account beside it (`open_account`), its transactions built through the runtime (`spend`, `token_spend`, `try_token_spend`) or laid out by hand (`honest`, `account_output`, `controller_output`). The crate ships the compiled app, checked in like a controller's (`the_generated_files_are_current`). Never name one in a real account. |
| [`src/layout.rs`](src/layout.rs) | `Layout`: the inputs and the outputs of a transaction that is not built yet. |
| [`src/push.rs`](src/push.rs) | `push`: the engine's canonical push of data. `replace_push` puts it where the push of a stand-in stands in a signature script, for a witness the library would not encode. |
| [`src/caller_refs.rs`](src/caller_refs.rs) | `caller_at`: the reference to the caller at an input, changed or only spent. `ONLY_SPENT` and `CHANGED` are those to an account at input 0. |
| [`src/orders.rs`](src/orders.rs) | `orders`: every order of a number of things. |
| [`src/token_test_ext.rs`](src/token_test_ext.rs) | `TokenTestExt`: the KCC-20 reference token, compiled from its source and accepted only if it is the program it publishes (`Token::reference`, `rebuild`, `compile`). Needs the submodule `upstream/kcc20-reference`. |
| [`src/token_state_test_ext.rs`](src/token_state_test_ext.rs), [`src/token_output_test_ext.rs`](src/token_output_test_ext.rs), [`src/token_coin_test_ext.rs`](src/token_coin_test_ext.rs), [`src/mutable_transaction_test_ext.rs`](src/mutable_transaction_test_ext.rs) | What a test does with the token: `TokenState::key_held`, `TokenOutput::of`, `TokenCoin::from_output`, and `signature_by`, the signature a key holder's witness carries. |
| [`src/minter.rs`](src/minter.rs) | `Minter`, which mints the reference token. |
| [`src/key_transfer.rs`](src/key_transfer.rs) | `key_transfer` and `key_transfer_with`: an ordinary transfer of the reference token by a key holder, paid by an ordinary coin. |
| [`src/transfers.rs`](src/transfers.rs) | The transfers of one transaction: the token outputs they create (`tokens_created`), the token coins they spend (`token_coins`), and `left_over`, what remains of a coin of 10 KAS that pays for one. |
| [`src/contracts.rs`](src/contracts.rs) | `Contracts`: the Argent sources of a controller's crate, compiled as they are (`compile`) or as an edited copy (`compile_edited`). |
| [`src/generated.rs`](src/generated.rs) | `assert_generated_current`: the folder `generated` beside a crate's sources holds what the compiler writes for them, and nothing else: the Silverscript of each, byte for byte, and the artifact the crate ships, the same in everything but the paths of the sources. Where a file is missing or differs, the failure prints what the compiler writes for it, so the file can be taken from the output of a run (`a_missing_or_stale_file_is_reported_with_what_the_compiler_writes`). |

Every key and coin here is a public test value. Never use one with real
funds.

**Another script.** A test that needs another script than a crate ships
compiles an edited copy of the crate's Argent sources with
`Contracts::compile_edited`. The account's and the address's
scripts are fixed bytes, and no copy of them is made.
