# kaa-examples-sigscheme-schnorr: security

What the Schnorr sigscheme guarantees, the tests that show it, what it
assumes, and what is not verified. That an asset moves only in a
transaction that spends its account, and the account only beside the
controller it names, which receives the reference to the account, is the
framework's guarantee
([kaa-core-account](../../../../core/account/README.md)).

## What it guarantees

> The sigscheme accepts a spend only under a BIP-340 signature by the
> key it holds, over the engine's signing hash of its input with hash
> type "all", which covers every input by its outpoint and every
> output. Its successor is the one output bound to its input, with its
> value. Where the successor stands and which key it holds are what the
> key signed.

## Evidence

Every transaction in these tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on. That is not acceptance by a node. A
test that expects a refusal names the inputs that must refuse, and
every other input must pass. Unless a row says otherwise, the account
names the sigscheme directly: the account is input 0, the sigscheme
input 1 and a coin input 2.

| Property | Test |
| --- | --- |
| An account pays by one signature, and the account and the sigscheme come back with their values. Change at the address is spent again under the same key. | `an_account_pays_by_one_schnorr_signature`, `a_payment_may_keep_part_of_the_coin_at_the_address` |
| An opening is one output of this script holding the key, and an account is opened on it. Two accounts name one sigscheme. | `the_controller_is_opened_as_one_output_that_holds_its_key`, `an_account_is_opened_on_the_controller_and_verified` |
| The same key over the same spend gives the same signature, and the assembled transaction has the hash that was signed. | `signing_is_deterministic_and_the_hash_survives_assembly` |
| The witness is the caller reference, the signature, the next key, the dispatch tag and the script, 252 bytes, with no hash type byte. | `the_witness_holds_the_caller_reference_the_signature_the_next_key_and_the_script` |
| A signed payment cannot be changed: not an output, not an amount or the fee, not the lock time. Nothing can be added or left out. | `an_output_redirected_after_signing_is_refused`, `a_changed_amount_or_fee_is_refused`, `nothing_can_be_added_to_or_taken_from_the_signed_transaction`, `a_lock_time_is_signed_and_carried` |
| No other signature takes its place: not one by another key, not one made for another transaction, not one under a weaker hash type, not one of another length. | `a_signature_by_another_key_is_refused`, `a_signature_made_for_another_transaction_is_refused`, `a_witness_cannot_choose_a_weaker_hash_type`, `signatures_of_the_wrong_length_are_refused` |
| A signature does not serve another account that names the same sigscheme, nor another sigscheme that holds the same key. | `the_same_signature_beside_another_account_that_names_the_same_controller_is_refused`, `the_same_signature_does_not_serve_another_controller_with_the_same_key` |
| Only the key changes the controller the account names next. | `only_the_key_changes_the_accounts_successor` |
| The script reads no account and no other input. It passes where no account is, and nothing of an account moves there. | `the_script_reads_no_account`, `the_script_reads_no_account_and_no_other_input_or_output` |
| The next key is fixed by the signature. The key may stay or be replaced, and once it is replaced, the old key's signature over the next payment is refused. A signature does not serve the sigscheme's next state. | `the_next_key_is_fixed_by_the_signature_and_nobody_else_changes_it`, `the_key_may_stay_or_be_replaced`, `the_controller_is_spent_again_with_the_next_key_and_not_with_a_key_it_no_longer_holds`, `a_signature_does_not_serve_the_controllers_next_state` |
| The library refuses a key that is no x-only public key, as the next key and in an opening. Built past the library, such a key is installed, and then nothing signs. | `a_next_key_that_is_no_key_is_installed_and_then_nothing_signs`, `a_controller_is_opened_only_for_an_x_only_key` |
| The library signs and assembles only what it can see is right: the sigscheme the account names, coins at the account's address, a sigscheme that is the output it claims to be, and a signature by its key over its spend. | `the_library_signs_and_assembles_only_what_it_can_see_is_right` |
| The smallest spend is the account and the sigscheme with their successors. The scripts accept it, and the library refuses to prove it. | `the_smallest_spend_is_the_account_and_its_controller` |
| The signing hash leaves out the amounts of the other inputs: a signer told a wrong amount for a coin signs the same hash. | `the_signing_hash_leaves_out_the_amounts_of_the_other_inputs` |
| Without the signature check, anybody pays the account's coin to themselves and installs a key of their own. | `without_the_signature_check_anybody_pays_themselves_and_takes_the_controller` |
| With the hash type taken from the witness, one signature by the key under "none" lets anybody redirect the payment. | `without_the_fixed_hash_type_a_signature_that_leaves_out_the_outputs_lets_anybody_redirect_them` |
| Without the value rule, the key can take the sigscheme's own value. Nobody without the key gains: the rule keeps the reserve the sigscheme was opened with. | `without_the_value_rule_the_key_can_take_the_controllers_value` |
| The successor may stand at another output than its input's index, where the key signed it, and nobody else changes it. | `the_successor_stands_where_the_key_signed_it` |
| The cases above cover every `require` of the script. | `every_require_of_the_source_is_in_the_table` |
| Behind a recovery policy the sigscheme signs a payment as the spend controller and a repair as the recovery controller. As the spend controller of a second level it pays through the first level and cannot change it, and as the recovery controller of the second level it repairs the first. | `a_payment_passes_with_the_controller_as_the_spend_controller`, `a_repair_passes_with_the_controller_as_the_recovery_controller`, `a_lower_level_pays_through_its_spend_path_and_repairs_through_its_recovery_path` |
| One signature moves KCC-20 tokens of the account beside a payment in KAS. | `one_signature_moves_kas_and_tokens` |
| The checked-in Silverscript is current. The script has one actor with one entry, one `OpCheckSig` with the byte for "all" appended, and 144 bytes. | `checked_in_silverscript_is_current`, `the_app_holds_one_actor_with_one_entry`, `the_compiler_emits_one_signature_check_with_the_type_byte_appended`, `the_script_size_is_the_recorded_one` |
| The reference payment costs what the [README](../README.md#what-it-costs) says. | `what_the_reference_payment_costs` |

## Assumptions

- **BIP-340 signatures cannot be forged** without the secret key, and
  the pinned script engine checks them as BIP-340 says.
- **The engine's signing hash is collision resistant.**
- **Every opening is verified**: the sigscheme's
  (`Schnorr::verify_genesis`), the account's and every policy's, each
  in a transaction accepted on the intended network. Nothing on chain
  checks what a named covenant ID is the ID of.
- **The wallet** keeps the key secret, shows the owner what is signed,
  and takes the amount of every input from the transaction that created
  it.
- **The framework and every policy on the path hold** as their crates
  document.

## Not verified

- **Acceptance by a node.** Mempool policy, relay and reorganizations
  are not exercised, and the relay fee floor is computed locally.
- **Which of two spends of the same outputs confirms.** The key can
  sign both, and each passes the script engine.
- **That no other transaction gets through.** Each test is one concrete
  transaction. Nothing here is a proof.
- **Tokens under attack.** The ways around a signature with tokens in
  the transaction are tried for the one-time-signature sigscheme only.
- **Longer chains of recovery** than two levels, and a repair without
  the account.
- **Any independent review** of the script or the library.
