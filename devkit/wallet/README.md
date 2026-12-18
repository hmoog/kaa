# kaa-devkit-wallet

What a wallet holds of a KAA account and checks before it signs, without
the Argent runtime. The account itself, its script and its address, is
[kaa-core-account](../../core/account/README.md). This crate holds the
account and the address a wallet uses, with the guards around them, an
opened account and the checks of a transaction that spends it, coins,
the check of an opening, a policy as its crate hands it out, and the run
of a finished transaction in Rusty Kaspa's script engine.
[kaa-devkit-argent](../argent/README.md) builds the transactions, on the
Argent runtime, and takes everything here as it is.

Nothing here needs Argent, so a wallet whose controllers are written
another way uses it as it is.

## Using it

Nothing here talks to a node. A wallet hands in outpoints and UTXO
entries it has verified on its network, and the crate refuses what it
can see is wrong in them, against each other and against the account's
scripts, before anything is signed.

| Item | What it is |
| --- | --- |
| `P2sh` | The scripts of kaa-core-account, which runs without `std`, in Kaspa's own types: `script_public_key()` of an account or an address, and `p2sh_address(prefix)`, the address that pays to the script's hash: for an `Address` the one a wallet hands out, and for an `Account` the address of the account's own script, which receives nothing. Every `RedeemScript` of kaa-core-account has it. |
| `Live` | One live output of a covenant: its covenant ID, its coin and what it holds (`state`). A `Live<Account>` is an account's live output, holding the `Account` of kaa-core-account: `check` checks it and refuses an account that names zero, `next_account(operation)` is what it holds after an `AccountOperation` of kaa-core-account, or nothing if that closes it, and also refuses the account's own ID as the controller it names, `check_continued` and `check_closed` check a transaction that spends or closes it, `successor_output` is the output of its successor, and `successor` finds it again in that transaction. A controller's live output is a `Live` of what that controller holds. |
| `AccountExt` | What a wallet asks of an `Account`: `try_new(controller)`, the account that names a controller, refused for zero, `check_names_a_controller`, the guard every account the devkits open or name next passes, as an account that names zero is frozen, and `verify_genesis`, which checks the opening of an account that holds it and gives the account, a `Live<Account>` with its account ID. |
| `AddressExt` | What a wallet asks of an `Address`: `try_new(account_id)`, the address of an account, refused for zero, and `check_coins`, which confirms that coins are unbound outputs at the address. |
| `Coin` | An outpoint with its UTXO entry. `Coin::successor` finds a coin's successor in a transaction by its binding, and `successor_output` is the output that continues a coin's lineage under a script. |
| `Policy` | A policy as its crate hands it to a sigscheme's: its output, the signature script that spends it without the caller reference it starts with, the script public key of its successor, whether it is changed and answers a change, and what it asks for and names. A policy checks no signature, so its signature script is complete before anything is signed, but for the reference to its caller, which `signature_script` puts first. `check_laid_in` checks where a transaction lays it in. |
| `TransactionExt` | What a wallet asks of a Kaspa `Transaction`: `verify_singleton_genesis`, that it opens a lineage as one output of the expected script, which every check of an opening rests on; `input_index`, the input that spends an outpoint; its `signing_hash` and `fee`; `commit_storage_mass`; `execute`, every input in Rusty Kaspa's script engine under its committed budget; and `check_relay`, the fee against the default relay floor. |
| `Error`, `Result` | Why the crate refuses, one variant for each reason, with the outpoint, the index or the covenant ID it is about, and the result of its fallible functions. An `Error` compares, so a caller matches the reason and not its wording. What the script engine refuses is `Error::Engine`, with the engine's own error. |
| `Word` | 32 bytes as a script holds them. |

## Limits

- **It trusts what it is handed.** The amounts, coins and entries are
  the wallet's. The crate checks them against each other and against the
  account's scripts, not against a node.
- **Local execution.** `TransactionExt::execute` runs Rusty Kaspa's script engine with
  covenant rules on. That is not acceptance by a node: mempool policy and
  relay are not exercised.
- **Few tests of its own.** Its tests show the checks of an opening and
  of an address. Every other crate's tests use the rest, through
  kaa-devkit-argent or directly: the account's, each sigscheme's and the
  recovery policy's.

## Tests

Every controller in these tests is an open controller of
[kaa-testing](../../testing/README.md), which checks nothing.

| Property | Test |
| --- | --- |
| An account opens as exactly one output of the account script, naming the expected controller, under the covenant ID consensus derives for it. | `genesis_creates_one_verified_account` |
| `AccountExt::verify_genesis` refuses every other opening: another controller than the one expected, a second output under the ID, another value than the ID commits to, and the opening of a controller. Ordinary change beside the account is fine. | `genesis_verification_rejects_wrong_state_and_ambiguous_lineages` |
| kaa-core-account writes a script for any covenant ID. `AccountExt::try_new` refuses a controller of zero, and `AddressExt::try_new` account ID zero. | `the_scripts_take_zero_and_the_wallet_layer_refuses_it` |
| `P2sh::p2sh_address` spells the address of an account for a network, as the P2SH address of the address script. It depends on the account ID alone: two accounts that name one controller have two addresses, and an account keeps its address when it comes to name another controller. | `the_receive_address_depends_on_the_account_id_alone` |
| `AddressExt::check_coins` counts only unbound outputs at the account's own address: not a coin of another account, an ordinary coin or the account itself, and not an output with the right script that carries a covenant ID. | `the_library_counts_only_unbound_coins_at_the_accounts_own_script_as_its_own` |

## Layout

| Path | What it holds |
| --- | --- |
| [`src/p2sh.rs`](src/p2sh.rs) | `P2sh`. |
| [`src/account_ext.rs`](src/account_ext.rs) | `AccountExt`. |
| [`src/address_ext.rs`](src/address_ext.rs) | `AddressExt`. |
| [`src/live.rs`](src/live.rs) | `Live`, and the checks of an account's live output. |
| [`src/coin.rs`](src/coin.rs) | `Coin`. |
| [`src/policy.rs`](src/policy.rs) | `Policy`. |
| [`src/transaction_ext.rs`](src/transaction_ext.rs) | `TransactionExt`. |
| [`src/error.rs`](src/error.rs), [`src/result.rs`](src/result.rs) | `Error` and `Result`. |
| [`src/word.rs`](src/word.rs) | `Word`. |
| [`tests/opening.rs`](tests/opening.rs) | The opening of an account, and what the wallet layer refuses to write. |
| [`tests/address.rs`](tests/address.rs) | The address as a wallet holds it, and which coins count as the account's. |
