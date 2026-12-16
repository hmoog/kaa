# kaa-devkit-wallet

What a wallet holds of a KAA account and checks before it signs, without
the Argent runtime. The account itself, its script and its address, is
[kaa-core-account](../../core/account/README.md), which builds and checks nothing.
This crate holds the account and the address a wallet uses, with the
guards around them, an opened account and the checks of a transaction
that spends it, coins, the check of an opening, a policy as its crate
hands it out, and the run of a finished transaction in Rusty Kaspa's
script engine. It builds no transaction:
[kaa-devkit-argent](../argent/README.md) does that, on the Argent
runtime, and takes everything here as it is.

Nothing here needs Argent, so a wallet whose controllers are written
another way uses it as it is.

## Using it

Nothing here talks to a node. A wallet hands in outpoints and UTXO
entries it has verified on its network, and the crate refuses what it
can see is wrong in them, against each other and against the account's
scripts, before anything is signed.

| Item | What it is |
| --- | --- |
| `Framework` | The account and the address a wallet opens, pays and spends, from `account_template` and `address_template`: the standard ones, unless a test puts other code in place of a rule. `account(controller)` and `address(account_id)` fill in the slot and refuse zero, `address_commitment` gives the script hash inside an address, as a token names it, and `check_coins` confirms that coins are unbound outputs at an account's address. |
| `P2sh` | The scripts of kaa-core-account, which runs without `std`, in Kaspa's own types: `script_public_key()` of an account or an address, and `p2sh(prefix)`, the address a wallet hands out. Every `RedeemScript` of kaa-core-account has it. |
| `AccountCoin` | An account's live output: its account ID, its coin, and the `Account` of kaa-core-account it holds. `verify_genesis` checks its opening and gives the account ID, `check` a live output, and both refuse an account that names zero. `next_account(controller)` is the account it holds next when it names that controller, and also refuses the account's own ID. `check_paired` and `check_closed` check a transaction that spends or closes it, and `successor` finds it again in that transaction. |
| `AccountExt` | What a wallet asks of an `Account`: `check_names_a_controller`, the guard every account the devkits open or name next passes, as an account that names zero is frozen. |
| `Coin` | An outpoint with its UTXO entry. `Coin::successor` finds a coin's successor in a transaction by its binding, and `successor_output` is the output that continues a coin's lineage under a script. |
| `Policy` | A policy as its crate hands it to a sigscheme's: its output, the witness that spends it, the script of its successor, whether it is changed and answers a change, and what it asks for and names. A policy checks no signature, so its witness is complete before anything is signed, but for the request of its caller, which `signature_script` writes where the witness starts. `check_laid_in` checks where a transaction lays it in. |
| `TransactionExt` | What a wallet asks of a Kaspa `Transaction`: `verify_singleton_genesis`, that it opens a lineage as one output of the expected script, which every check of an opening rests on; `input_index`, the input that spends an outpoint; its `signing_hash` and `fee`; `commit_storage_mass`; `execute`, every input in Rusty Kaspa's script engine under its committed budget; and `check_relay`, the fee against the default relay floor. |
| `Result`, `Word` | The result every fallible function of the devkits returns, whose error crosses threads, and 32 bytes as a script holds them. |

## Limits

- **It trusts what it is handed.** The amounts, coins and entries are
  the wallet's. The crate checks them against each other and against the
  account's scripts, not against a node.
- **Local execution.** `TransactionExt::execute` runs Rusty Kaspa's script engine with
  covenant rules on. That is not acceptance by a node: mempool policy and
  relay are not exercised.
- **No tests of its own.** Every crate's tests use it, through
  kaa-devkit-argent or directly: the account's, each sigscheme's and the
  recovery policy's.

## Layout

| Path | What it holds |
| --- | --- |
| [`src/framework.rs`](src/framework.rs) | `Framework`. |
| [`src/p2sh.rs`](src/p2sh.rs) | `P2sh`. |
| [`src/account_ext.rs`](src/account_ext.rs) | `AccountExt`. |
| [`src/account_coin.rs`](src/account_coin.rs) | `AccountCoin`. |
| [`src/coin.rs`](src/coin.rs) | `Coin`. |
| [`src/policy.rs`](src/policy.rs) | `Policy`. |
| [`src/transaction_ext.rs`](src/transaction_ext.rs) | `TransactionExt`. |
| [`src/result.rs`](src/result.rs), [`src/word.rs`](src/word.rs) | `Result` and `Word`. |
