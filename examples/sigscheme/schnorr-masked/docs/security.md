# kaa-examples-sigscheme-schnorr-masked: security

What the masked Schnorr sigscheme guarantees, the tests that show it,
what it assumes, and what is not verified. That an asset moves only in a
transaction that spends its account, and the account only beside the
controller it names, which receives the reference to the account, is the
framework's guarantee
([kaa-core-account](../../../../core/account/README.md)).

## What it guarantees

> The sigscheme accepts a spend only with the key its commitment was
> made of and a BIP-340 signature by that key, over the engine's signing
> hash of its input with hash type "all", which covers every input by
> its outpoint and every output. Its successor is the one output bound
> to its input, with its value and another commitment. Where the
> successor stands and which commitment it holds are what the key
> signed. The key is on no output before the spend that uses it.

## Evidence

Every transaction in these tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on. That is not acceptance by a node. A
test that expects a refusal names the inputs that must refuse, and
every other input must pass. Unless a row says otherwise, the account
names the sigscheme directly: the account is input 0, the sigscheme
input 1 and a coin input 2. Rules 1 to 4 are those of the
[README](../README.md#how-it-works).

| Property | Test |
| --- | --- |
| The key is in no byte of the sigscheme's opening, of the opening of an account that names it, or of a payment to the account. | `the_opening_holds_the_commitment_and_not_the_key` |
| A spend's witness holds the key it uses and only the commitment to the key it installs. The next spend reveals that key. | `the_installing_witness_carries_the_commitment_and_the_spending_witness_the_key` |
| The witness is the caller reference, the key, the signature, the next commitment, the dispatch tag and the script, 311 bytes, and the script holds the commitment, not the key. | `the_witness_holds_the_caller_reference_the_key_the_signature_the_next_commitment_and_the_script` |
| Once a spend is accepted, the key it revealed does not open the successor it installed, and the next key does. | `the_controller_is_spent_again_with_the_next_key_and_not_with_a_key_it_no_longer_holds` |
| A spend that leaves the commitment in place is refused by the script, also when the key signs exactly that, and by the library. | `the_same_commitment_again_is_refused` |
| The script holds no history: key 1 installs key 2, key 2 installs key 1 again, and key 1, revealed in the first spend, opens the sigscheme once more. | `the_script_holds_no_history_so_a_wallet_can_reinstall_a_key_revealed_earlier` |
| With the secret of the key a payment revealed, a competing spend of the same outputs pays itself, installs a commitment of its own, and every input passes. The test holds the owner's secret key in place of a derived one. | `whoever_derives_the_secret_of_a_revealed_key_before_the_spend_confirms_can_spend_in_its_place` |
| The script, `key_commitment` and the library's `SchnorrMasked::commitment` give the same bytes, and the tag is spelled once in each. No file under `src/` but `src/schnorr_masked.rs` declares a byte constant. | `the_script_and_key_commitment_make_the_commitment_the_library_makes`, `the_tag_is_one_private_byte_spelled_in_its_two_functions_and_in_the_crates_script` |
| An opening is one output of this script with the commitment it claims, and an account is opened on it. | `the_controller_genesis_is_one_output_of_this_script`, `an_account_that_names_the_controller_is_opened_and_verified` |
| An account receives at its address and pays by one signature, and both successors are what they should be. | `an_account_receives_at_its_address_and_pays_by_one_signature` |
| The signing hash is taken before the witnesses, the compute budgets and the storage mass are in the transaction, and it is the same after. | `the_signing_hash_is_the_same_after_budgets_and_storage_mass_are_committed` |
| Another key, with a good signature of its own over exactly this transaction, does not open the sigscheme. | `a_key_that_does_not_match_the_commitment_is_refused` |
| A signed payment cannot be changed: not an output, not an amount or the fee, not a successor, not the next commitment. Nothing can be appended. | `an_output_redirected_after_signing_is_refused`, `a_changed_amount_or_fee_is_refused`, `the_successors_cannot_be_changed`, `the_next_commitment_is_fixed_by_the_signature`, `nothing_can_be_appended_to_the_signed_transaction` |
| No other signature takes its place beside the revealed key: not one by another key, not one made for another transaction or another input, not one under a weaker hash type, not one of another length. | `a_signature_by_another_key_is_refused`, `a_signature_made_for_another_transaction_is_refused`, `a_witness_cannot_choose_a_weaker_hash_type`, `signatures_of_the_wrong_length_are_refused` |
| A signature does not serve another account that names the same sigscheme, nor another sigscheme that holds the commitment to the same key. | `the_same_signature_beside_another_account_that_names_the_same_controller_is_refused`, `a_second_controller_with_the_same_key_does_not_take_the_signature` |
| The key decides which controller the account names next. | `the_key_points_the_account_at_another_controller` |
| The script reads no account and no other input. It passes at input 0 with no account, and a coin at the account's address beside it refuses. | `the_controller_reads_no_account_and_signs_with_none_in_the_transaction`, `the_script_reads_no_account_and_no_other_input` |
| The signing hash leaves out the amounts of the other inputs: a signer told another amount for the account or a coin signs the same hash. | `the_signing_hash_leaves_out_the_amounts_of_the_other_inputs` |
| The library refuses an account that does not name the sigscheme, a sigscheme that is not the output it claims to be, a coin of another account, and a zero commitment. The signature covers the order of the outputs. | `the_library_checks_what_it_is_handed` |
| Outputs stand in any order. Two accounts with sigschemes of their own pay in one transaction in every order of their outputs, and an output that starts a covenant carries the ID for the place it stands. | `two_accounts_with_controllers_of_their_own_pass_in_every_order_of_their_outputs`, `a_covenant_the_caller_starts_carries_the_id_for_the_place_it_stands` |
| Without rule 1, a stranger's key with its own signature pays the account's coin to the stranger. | `without_the_commitment_check_a_strangers_key_pays_itself` |
| Without rule 2, whoever reads the key in a witness pays the coin elsewhere with 64 zero bytes for a signature. | `without_the_signature_check_whoever_sees_the_key_pays_itself` |
| Without rule 3, a spend keeps its commitment, and the revealed key opens the sigscheme again. | `without_the_rotation_rule_a_revealed_key_keeps_the_controller` |
| Without the value part of rule 4, the key can take the sigscheme's own value. | `without_the_value_rule_the_key_pays_out_the_controllers_value` |
| The successor may stand at another output than its input's index, where the key signed it, and nobody else changes it. | `the_successor_stands_where_the_key_signed_it` |
| The cases above cover every `require` of the script. | `every_require_of_the_source_is_in_the_table` |
| Behind a recovery policy the sigscheme signs a payment as the spend controller and a repair as the recovery controller. As the spend controller of a second level it pays through the first level and cannot change it, and as the recovery controller of the second level it repairs the first. A payment, a payment behind a recovery policy and a repair through a lower level each pass in every order of their outputs. | `a_payment_passes_with_the_controller_as_the_spend_controller`, `a_repair_passes_with_the_controller_as_the_recovery_controller`, `a_lower_level_pays_through_its_spend_path_and_repairs_through_its_recovery_path`, `every_order_of_the_outputs_of_a_payment_and_of_a_repair_passes` |
| One signature moves KCC-20 tokens of the account beside a payment in KAS, and token outputs stand anywhere that keeps the order of their transfer. | `one_signature_moves_kas_and_tokens`, `token_outputs_stand_anywhere_in_the_order_of_their_transfer` |
| The checked-in Silverscript is current. The script has one actor with one entry, checks the length of each argument, holds one BLAKE3 and one `OpCheckSig` with the byte for "all" appended, and is 170 bytes. | `checked_in_silverscript_is_current`, `the_app_holds_one_actor_with_one_entry`, `the_compiler_checks_each_argument_and_hands_the_signature_check_the_type_byte_all`, `the_script_size_is_the_recorded_one` |
| The reference payment costs what the [README](../README.md#what-it-costs) says. | `what_the_reference_payment_costs` |

## Assumptions

- **No attacker derives a secret key from a revealed public key before
  the spend that revealed it confirms.** With the preimage resistance of
  BLAKE3 below, the masking rests on this alone.
- **BIP-340 signatures cannot be forged** without the secret key, and
  the pinned script engine checks them as BIP-340 says.
- **BLAKE3 is preimage and second-preimage resistant**: the commitment
  neither reveals the key nor matches another key.
- **The engine's signing hash is collision resistant.**
- **Every opening is verified**: the sigscheme's
  (`SchnorrMasked::verify_genesis`), the account's and every policy's,
  each in a transaction accepted on the intended network. Nothing on
  chain checks what a named covenant ID is the ID of.
- **The wallet** keeps every secret key secret, commits each key for
  one sigscheme only, never installs a key that has signed, shows the
  owner what is signed, and takes the amount of every input from the
  transaction that created it.
- **The framework and every policy on the path hold** as their crates
  document.

## Not verified

- **Acceptance by a node.** Mempool policy, relay and reorganizations
  are not exercised, and the relay fee floor is computed locally.
- **Which of two spends of the same outputs confirms**, in particular
  the owner's spend against a competing spend by whoever derived the
  revealed key.
- **How long the window lasts.** Neither the time a spend takes to
  confirm nor the time it takes to derive a secret key from a public
  key is measured or claimed here.
- **That no other transaction gets through.** Each test is one concrete
  transaction. Nothing here is a proof.
- **Tokens under attack.** The ways around a signature with tokens in
  the transaction are tried for the one-time-signature sigscheme only.
- **Longer chains of recovery** than two levels, and a repair without
  the account.
- **Any independent review** of the script or the library.
