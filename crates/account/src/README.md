# The crate

`kaa-account` as a Rust library. It knows the two scripts and no type.
Nothing here talks to a node: callers supply outpoints and UTXO entries
they have verified on their intended network.

| Module | What it holds |
| --- | --- |
| [`framework.rs`](framework.rs) | `Framework` compiles the two contracts. `Kit` is a transaction builder over them and any further apps, with the derivations a wallet needs: receive script and address, the address witness, the opening transaction. `Account`, `AccountState`, `Coin` and `Output` describe what a transaction is built from. `Account` has the account script, its witness, its opening and the check of an opening (`Account::genesis`, `Account::verify_genesis`), and starts a spend (`Account::spend`). `Policy` is a controller of some type on the way from the account to the controller that signs, as the crate of that type hands it to the crate of the signer: its output, the script that spends it, the script of its successor, and what its crate knows of it. `Policy::changed` says whether it comes back under another script than it has. `Policy::holds_input_before` says whether its script asks the input right before it to come back as it was, and `Policy::check_laid_in` refuses a layout that breaks that. `Policy::asks_for` is the controller its script asks for among the inputs and `Policy::names` the covenant IDs its successor names, where its crate says so. `Account::check_paired` checks a finished transaction before it is signed: each account is followed by the controller it names, its successor is the one output bound to its input, wherever it stands, and no two accounts name one controller. `Account::enter` and `Account::check_input` refuse an index the transaction does not stand at. `Coin::check_live` and `Coin::continued` are what the code of a controller asks of its own output; `Coin::continued_at` finds a successor by its binding. |
| [`controller.rs`](controller.rs) | `Controller`, the trait each controller type implements for its live output. A type gives its state, actor and artifact, and what its library refuses in a state (`Controller::check_state`). It then has its script, its opening, the check of an opening, the check of a live output, whether an account names it, and its successor, under the same names in every package. |
| [`spend.rs`](spend.rs) | `Spend`, the spend builder the three signing libraries share, generic over the sigscheme that signs. It holds the account, the path of policies, the repair switch, further accounts it signs for (`Beside`), the sigscheme and what it holds next, coins, outputs, token transfers, lock time and the order of the outputs (`Spend::output_order`). It lays them out, checks them, and finishes into an unsigned transaction, the engine's signing hash, the sigscheme's message, an assembled or a proven transaction, and the successors. `SigScheme` is what a signing type adds: its message from the signing hash, its witness arguments and its own checks. `Signer` adds signing for a type whose key the caller holds. A `SigningHash` is made only inside the builder, after every check. `signing_hash` and `fee` are the two free functions: each is a fact about a transaction, which is not a type of this crate. |
| [`kcc20.rs`](kcc20.rs) | KCC-20 tokens held by an account. `Token` reads or rebuilds a token program that somebody else published. `TokenState`, `TokenCoin` and `Transfer` describe a transfer. `Transfer::check_all`, `Transfer::check_closed_to_borrowing` and the other functions of `Transfer` check transfers and lay them out inside a transaction of the account. No script of the framework knows about tokens. See [docs/tokens.md](../docs/tokens.md). |
| [`genesis.rs`](genesis.rs) | `verify_singleton_genesis`: the check that a covenant ID belongs to exactly one output of the expected script. `Account::verify_genesis` and every `Controller::verify_genesis` use it. |
| [`vm.rs`](vm.rs) | Runs a transaction's inputs in Rusty Kaspa's script engine with covenant rules on, commits storage mass, and measures size, mass and the relay fee floor. |

## Why the builder has this shape

The three signing libraries built the same transaction around different
signatures. What differs is how a key's signature is made from the
engine's signing hash and how the witness carries it. So the builder is
one generic struct, and a sigscheme supplies those few things through a
trait with associated types for its message and its signature. A trait
keeps the sigscheme's code beside its type and lets the builder name its
state and its successor, which a closure could not. The one `Kit` of
this crate serves every package, so a trait method can take it without
a type of each package's own.

## What the library refuses

The scripts carry no rule against a developer's mistake except zero at
an input they pick. The library refuses every mistake it can detect from
what it is handed, before anything is signed. Each refusal and its test
is in [docs/security.md](../docs/security.md#properties-established).
In short:

- `Account::next` refuses zero and the account's own ID
  (`an_account_that_names_itself_is_frozen`).
- `Kit::address_script`, and the receive address, the address commitment
  and the coin checks that go through it, refuse account ID zero
  (`the_receive_address_depends_on_the_account_id_alone`).
- `Account::check_paired`, `Account::enter`, `Account::check_input` and
  `Policy::check_laid_in` refuse a layout the scripts would refuse
  (`the_library_refuses_an_account_not_followed_by_the_controller_it_names`,
  `the_library_refuses_two_accounts_that_name_one_controller`,
  `the_library_refuses_to_enter_an_account_where_the_transaction_does_not_stand`,
  `a_policy_that_holds_the_input_before_it_is_refused_behind_an_input_that_changes`).
- `Spend` refuses, besides: a changed policy without the repair switch, an
  account among the inputs the caller did not name, a further account
  that does not fit the path, a policy that asks for a controller the
  spend does not hold or stands on no account's way to the signer, a
  name of an account of the spend, an output that continues a
  lineage or that nobody can spend, an order of the outputs that is no
  order of them or changes the order of a token transfer's outputs, and
  covenant bindings the engine refuses. Its tests are in the signing
  packages, listed in the security document.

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
