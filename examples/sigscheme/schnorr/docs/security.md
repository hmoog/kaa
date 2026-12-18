# The Schnorr sigscheme: security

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
> output. Its successor is the one output bound to its input. Where the
> successor stands, which key it holds and what value it holds are what
> the key signed.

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
| An opening is one output of this script holding the key. | `the_controller_is_opened_as_one_output_that_holds_its_key` |
| The witness is the caller reference, the signature, the next key, the dispatch tag and the script, 246 bytes, with no hash type byte. | `the_witness_holds_the_caller_reference_the_signature_the_next_key_and_the_script` |
| A signed payment cannot be changed: not an output, not an amount or the fee. Nothing can be added or left out. | `an_output_redirected_after_signing_is_refused`, `a_changed_amount_or_fee_is_refused`, `nothing_can_be_added_to_or_taken_from_the_signed_transaction` |
| No other signature takes its place: not one by another key, not one made for another transaction, not one under a weaker hash type, not one of another length. | `a_signature_by_another_key_is_refused`, `a_signature_made_for_another_transaction_is_refused`, `a_witness_cannot_choose_a_weaker_hash_type`, `signatures_of_the_wrong_length_are_refused` |
| The script reads no account and no other input or output. | `the_script_reads_no_account_and_no_other_input_or_output` |
| The next key is fixed by the signature. Once the key is replaced, the old key's signature over the next payment is refused. | `the_next_key_is_fixed_by_the_signature_and_nobody_else_changes_it`, `the_controller_is_spent_again_with_the_next_key_and_not_with_a_key_it_no_longer_holds` |
| The library refuses a key that is no x-only public key, as the next key and in an opening. Built past the library, such a key is installed, and then nothing signs. | `a_next_key_that_is_no_key_is_installed_and_then_nothing_signs`, `a_controller_is_opened_only_for_an_x_only_key` |
| The script has no rule on the sigscheme's own value: the key signs exactly a payment that takes 1 KAS of it, and every input passes. Without the key the same shift is refused, as any changed amount is. | `the_controllers_value_is_its_keys_to_decide`, `a_changed_amount_or_fee_is_refused` |
| Behind a recovery policy the sigscheme signs a payment as the spend controller and a repair as the recovery controller, and only what opens the recovery path closes the account. | `a_payment_passes_with_the_controller_as_the_spend_controller`, `a_repair_passes_with_the_controller_as_the_recovery_controller`, `only_what_opens_the_recovery_path_closes_an_account_behind_a_recovery_policy` |
| The checked-in Silverscript and the shipped artifact are current. The script has one actor with one entry, one `OpCheckSig` with the byte for "all" appended, and 138 bytes. | `the_generated_files_are_current`, `the_app_holds_one_actor_with_one_entry`, `the_compiler_emits_one_signature_check_with_the_type_byte_appended`, `the_script_size_is_the_recorded_one` |
| The reference payment costs what the [README](../README.md#what-it-costs) says. | `what_the_reference_payment_costs` |

The signing hash is the one the one-time-signature sigscheme signs,
and both sigschemes build their spends with the `Spend` of
kaa-devkit-argent. What that hash covers and leaves out, that a
signature serves no other account and no other sigscheme, where a
successor may stand, and what the spend refuses before a key signs
are shown once, in
[that sigscheme's security document](../../ots/docs/security.md#evidence).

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
