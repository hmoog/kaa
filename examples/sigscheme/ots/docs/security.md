# kaa-examples-sigscheme-ots: security

What the one-time-signature sigscheme guarantees, the tests that show
it, what it assumes, and what is not verified. That an asset moves only
in a transaction that spends its account, and the account only beside
the controller it names, which receives the reference to the account, is
the framework's guarantee
([kaa-core-account](../../../../core/account/README.md)). What a
recovery policy in front of the sigscheme adds is
[kaa-examples-policy-recovery](../../../policy/recovery/README.md)'s.

## What it guarantees

> The sigscheme accepts a spend only under one signature of the next key
> of its chain, over the engine's signing hash of its input, which covers
> every input by its outpoint and every output of the transaction. Its
> successor is the one output bound to its input, where the key signed
> it, holding the next guard. Each key opens it once.

Where an account names the sigscheme directly, an asset of the account
leaves only as that key signed, and the account comes back as the key
signed: as it was, or naming another controller. Behind policies, the
signature covers every policy like every other input and output, and
what the key chain may do to the account is what the policies allow.

It does not guarantee that a key signs only one message: nothing on
chain can, and the [signing journal](wallet.md) does it off chain. It
gives no recovery path and sets no limit on what the key chain does.

No claim of post-quantum security is made. The helper checks are
elliptic-curve signatures under a key whose secret is public, and
approve nothing: the argument that `m` is the transaction rests on a
hash, not on a secret or on the discrete logarithm.

## Evidence

Every transaction in these tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on. That is not acceptance by a node. A
test that expects a refusal names the input that must refuse; where a
row says so, every other input passes as well. The account names the
sigscheme directly, at input 0 with the sigscheme at input 1, except
where a test says otherwise. `tests/path.rs` puts a fixture policy in
between, which names one output and has no rule about the account.

### A signed transaction cannot be changed

| Property | Test |
| --- | --- |
| The payee, the change and every output amount are fixed, the values of both successors included. | `the_payee_cannot_be_changed`, `the_change_cannot_be_sent_elsewhere`, `amounts_cannot_be_changed` |
| No output is added, removed or reordered, and no coin is swapped, added or removed. | `outputs_cannot_be_added_removed_or_reordered`, `coins_cannot_be_swapped_added_or_removed` |
| The sigscheme's successor, its next guard and the output it stands at are fixed. | `the_controllers_successor_cannot_be_changed`, `the_controllers_successor_stands_where_the_key_signed_it` |
| Only the key changes the account's successor, and with it the controller the account names. | `only_the_key_changes_the_accounts_successor` |
| The lock time, the sequences, the payload, the gas, the subnetwork and the version are fixed. | `transaction_metadata_cannot_be_changed`, `a_lock_time_is_signed_and_carried` |
| No covenant binding is added to a signed output or taken from one. | `covenant_bindings_cannot_be_added_or_removed` |
| Nothing is appended: no coin, no output, no token. | `nothing_can_be_appended_to_the_signed_transaction`, `no_token_rides_along_unsigned` |
| Nobody raises the fee of a signed transaction, the owner included: with a coin added, the sigscheme refuses and every other input passes. | `a_spend_pays_its_own_fee_and_nobody_raises_it_afterwards` |
| The transaction these tests change is the one the library assembles. | `the_transaction_the_owner_signed_passes` |

### `m` is the transaction

| Property | Test |
| --- | --- |
| A transaction changed after signing is refused by the sigscheme, and every other input passes: with the owner's witness, with a fresh helper signature beside the signed `m`, and with the new hash as `m` and a helper signature over it. Which check refuses each is shown under [each rule is necessary](#each-rule-is-necessary). | `a_redirected_payee_with_the_original_witness_is_refused_by_the_check_against_the_engine`, `a_fresh_helper_signature_with_the_signed_m_is_refused`, `a_fresh_helper_signature_with_the_new_hash_as_m_is_refused_by_the_one_time_signature` |
| A helper signature by another key, of another length, or under a hash type that leaves the outputs out is refused by the sigscheme, and every other input passes. | `a_helper_signature_by_another_key_is_refused`, `a_helper_signature_of_another_length_is_refused`, `a_witness_cannot_choose_a_weaker_hash_type` |
| The signing hash leaves out the amounts of the other inputs, the compute budgets and the storage mass commitment: with any of them changed, `m` is the same and the owner's witness still passes. | `the_hash_leaves_out_the_amounts_of_the_other_inputs`, `fields_outside_the_message_are_documented_not_protected` |
| The library's message is the bytes of [the protocol](protocol.md#the-message), and its `m` stays the same when witnesses, budgets and storage mass are added. | `the_message_is_the_bytes_the_protocol_document_gives`, `the_signing_hash_is_the_same_after_budgets_and_storage_mass_are_committed` |
| The compiled script checks the helper's length first, then once against the engine and once against `m`, and holds the helper key once. | `the_compiler_emits_one_check_against_the_engine_and_one_against_the_stack`, `the_script_has_no_bound_and_holds_the_public_helper_key` |

### Keys

| Property | Test |
| --- | --- |
| Only the chain's next key signs. An altered proof or salt is refused, and revealed chain values do not serve another salt. | `a_signature_needs_the_chains_next_key`, `an_altered_proof_or_salt_is_refused`, `a_reground_salt_cannot_reuse_the_revealed_chain_values` |
| A signature is useless once the guard has moved, and keys sign in chain order. | `a_signature_is_useless_after_the_guard_moves`, `keys_sign_in_chain_order` |
| The last key, which may install any guard, can neither leave its guard in place nor install zero, and the library refuses both before a key is used. | `the_guard_must_move` |
| The last key installs the head it signs and no other. Any other key installs only its chain's next guard. | `the_last_key_installs_the_head_it_signs_and_no_other`, `a_key_before_the_last_installs_only_its_chains_next_guard` |
| A signature names the outputs it spends, not only the guard. | `a_signature_names_the_outputs_it_spends_and_not_only_the_guard` |
| The script accepts two transactions under one key, and their proofs reveal different chain values. The journal refuses the second message. | `the_script_accepts_two_transactions_under_one_key`, `a_bound_key_refuses_every_other_message` |

### One signature, one account

| Property | Test |
| --- | --- |
| A signature does not serve another sigscheme that holds the same guard, or another account that names the same sigscheme. | `a_signature_cannot_be_used_on_another_controller_with_the_same_guard`, `the_controller_id_alone_separates_otherwise_identical_transactions`, `a_signature_cannot_be_used_for_another_account_that_names_the_same_controller`, `the_account_id_alone_separates_otherwise_identical_transactions` |
| The witness says where the account stands, and the signature holds it there. A caller reference that names another input than the account's is refused by the account. The library refuses an index that does not point at the account. | `the_witness_says_where_the_account_stands_and_the_signature_holds_it_there`, `the_library_refuses_a_witness_index_that_does_not_point_at_the_account` |
| The account and the sigscheme stand where the key signed them. Moved under the owner's witness, the sigscheme refuses, and the account as well where the caller reference no longer names its input. The account finds the sigscheme behind a coin by its covenant ID, and under a signature over that order every input passes. | `the_account_and_its_controller_stand_where_the_key_signed_them` |
| Nothing of an account leaves without the account: with it left out, or an ordinary coin in its place, the coins refuse. | `the_account_cannot_be_left_out`, `an_ordinary_coin_cannot_stand_in_for_the_account` |
| A coin follows only its own account, even where the owner's key signs. | `a_coin_at_an_address_follows_only_its_own_account_even_when_the_owner_signs` |
| Two accounts with sigschemes of their own pay in one transaction, and each signature is needed. Two accounts that name one sigscheme never act in one transaction: in every order of the inputs, signed for either account, the other account refuses. | `two_accounts_with_controllers_of_their_own_pay_in_one_transaction`, `two_accounts_that_name_one_controller_never_act_in_one_transaction` |

### The key chain decides the account

| Property | Test |
| --- | --- |
| An account opens, receives at its address, pays twice, and its last key installs the head of a fresh chain. | `an_account_receives_at_its_address_and_pays_by_one_signature` |
| The key points the account at another controller, and the account ID stays. The old chain then signs for it no more. The library refuses zero and the account's own ID. | `the_key_points_the_account_at_another_controller`, `a_key_of_the_chain_can_move_the_account` |
| A stopped chain freezes an account that names the sigscheme directly. The key after the stopped one is refused by the sigscheme, and a fresh sigscheme by the account; every other input passes. | `a_stopped_chain_stays_stopped` |
| The opening of a sigscheme is one output of this script, holding a nonzero guard. | `the_controller_genesis_is_one_output_of_this_script` |
| The library pays no output that nobody can spend, and makes every successor itself. Its smallest spend is the account and the sigscheme. | `the_library_pays_no_output_that_nobody_can_spend_and_makes_every_successor_itself`, `the_smallest_spend_is_the_account_and_its_controller` |

### Behind policies

| Property | Test |
| --- | --- |
| The sigscheme signs from behind one policy and from behind two, and its signature covers every policy. | `the_controller_signs_from_behind_a_policy_it_does_not_know`, `the_controller_signs_from_behind_two_policies`, `the_signature_covers_every_policy` |
| A token moves from behind a policy. | `a_token_moves_from_behind_a_policy` |
| The library refuses what it can see is wrong with a path: a first policy the account does not name, a controller twice, a policy without its covenant ID, and a policy that is asked about a change and whose witness answers none. | `the_library_refuses_what_it_can_see_is_wrong_with_a_path`, `the_library_refuses_a_policy_that_is_asked_about_a_change_and_answers_none` |
| `Wallet::authorize` runs a path before it binds a key. `Wallet::sign` does not, and a key it binds to a transaction a policy refuses is used up. | `the_journal_runs_a_path_before_it_binds_a_key` |

### Tokens

| Property | Test |
| --- | --- |
| Tokens reach an account by account ID or at its address, without its keys. | `tokens_reach_an_account_without_its_keys` |
| One signature moves KAS and tokens together. | `tokens_held_by_covenant_id_move_beside_the_account`, `one_signature_moves_kas_and_tokens`, `several_token_outputs_merge_under_one_signature`, `two_tokens_move_in_one_spend` |
| Where the tokens go is signed, and so is the token input that admits each output. | `where_the_tokens_go_is_signed`, `which_token_input_admits_the_outputs_is_signed_and_the_tokens_rule` |
| Tokens follow the account wherever its key moves it. | `tokens_follow_the_account_wherever_the_key_moves_it` |
| The token keeps its own rules, and the journal binds no key to a transfer the token refuses. | `the_token_keeps_its_own_rules` |
| Tokens at the address move only beside a coin there, and any payment to the address will do. | `tokens_at_the_address_need_a_coin_there_and_any_deposit_will_do` |
| A top-up voids a signature over a token output open to borrowed receive, so the library signs for none. | `a_top_up_voids_a_signature_over_an_open_token_output` |
| The journal binds one key to one spend with its transfers. | `the_journal_signs_a_spend_with_tokens_once` |

### Large transactions pass

| Property | Test |
| --- | --- |
| A spend of 32 inputs and one of 14 outputs pass under committed budgets and the relay fee floor, and one of 17 inputs and 9 outputs with tokens passes under committed budgets. | `a_spend_of_thirty_two_inputs_passes`, `a_spend_of_fourteen_outputs_passes`, `a_spend_with_tokens_has_no_bound` |
| The sigscheme runs about the same script units however large the spend. | `the_controller_runs_about_the_same_units_however_large_the_spend` |

### The script is what the documents say

| Property | Test |
| --- | --- |
| The checked-in Silverscript is what the pinned compiler produces. The app holds one actor with one entry, the script has its recorded size, and the verifier is `ots.ag`, which the script imports. | `checked_in_silverscript_is_current`, `the_app_holds_one_actor_with_one_entry`, `the_script_size_is_the_recorded_one`, `the_verifier_is_imported_from_its_own_file` |
| Every tag is a private one-byte constant of `src/one_time_signature.rs`, no two alike, spelled once in Rust, and no other file under `src/` declares a byte constant. The three a script computes (the digest, the guard, the public key) are also spelled once in `ots.ag`, and `sigscheme.ag` writes those three out. For each of the three, the Rust function, the Argent function and the script's own expression give the same bytes. | `every_tag_is_one_private_byte_spelled_in_its_two_functions_and_in_the_crates_script`, `each_tagged_hash_gives_the_same_bytes_in_rust_in_its_argent_function_and_in_the_script` |

### Each rule is necessary

Each of these tests compiles a copy of the script with the rule named
cut, and runs one attack under the shipped script and under the copy.
The shipped script refuses it, and the copy accepts every input of it.
A row that shows something else says so.

| Property | Test |
| --- | --- |
| Without "the next guard is nonzero", the last key installs a guard no key opens. | `a_zero_guard_cannot_be_installed` |
| Without "the next guard differs from the guard", the last key leaves its guard in place and signs twice on chain. | `a_guard_left_in_place_lets_its_key_sign_twice` |
| Without "the account's input carries a covenant ID", a key signs with an ordinary coin as the account. | `a_controller_acts_for_an_account_in_front_of_it` |
| Without the second comparison of the link rule, a stranger's key signs. A copy with either comparison alone takes its own kind of key and refuses the other: the chain's next key, or the last key installing a fresh head. | `the_one_time_key_must_open_the_guard`, `each_branch_of_the_link_rule_admits_one_kind_of_key` |
| Without "the successor keeps the value", the fee comes out of the sigscheme's value. | `the_controller_keeps_its_reserve` |
| Without the check against the engine's signing hash, a payee is redirected under the owner's witness. | `without_the_check_against_the_engine_a_redirected_payee_passes` |
| Without the check against `m`, the same passes with a fresh helper signature. | `without_the_check_against_m_a_fresh_helper_signature_with_the_signed_m_passes` |
| Without `m` in the message, a signature serves any transaction. | `the_signing_hash_in_the_message_ties_the_signature_to_the_transaction` |
| Without the whole check of the one-time signature, a fresh helper signature with the new hash as `m` passes both helper checks. | `a_fresh_helper_signature_with_the_new_hash_passes_both_helper_checks` |
| The sigscheme ID, the account ID, the guard and the next guard in the message are each also covered by `m`, and the sigscheme ID by the account's rule as well. A copy without one of them alone still refuses the attack tried. A copy without the field and everything that covers it accepts it. | `a_signature_is_for_one_controller_by_more_than_the_field`, `a_signature_is_for_one_account_twice_over`, `the_guard_in_the_message_is_covered_by_the_signing_hash`, `the_successor_guard_is_covered_by_the_signed_output` |
| A copy without "the sigscheme's own input carries a covenant ID" still cannot spend a copy of its output outside every covenant: the engine counts no successor for it. | `a_copy_outside_every_covenant_cannot_be_spent_anyway` |
| A copy without the spend tag still refuses a signature of the other format and a redirected payee. | `the_tag_separates_domains_and_nothing_else` |
| No rule fixes the sigscheme's input. With nothing cut, a second sigscheme signs along, decides nothing for the account and uses up a key of its own. | `a_second_controller_may_sign_along` |
| The message these tests sign is the library's. Nothing is compiled. | `the_test_message_is_the_shipped_message` |

### The journal

| Property | Test |
| --- | --- |
| A journal is created once, with mode 0600 on Unix, and reopens as it was. One signer holds it at a time. | `a_journal_is_created_once_and_reopens_as_it_was`, `one_signer_holds_the_file_at_a_time` |
| Each key comes from the master by its number, under a domain with the crate's full name. Two journals have different masters and different heads. | `each_key_comes_from_the_master_by_slot_under_the_crates_full_name`, `journals_derive_independent_keys` |
| One message per key: a retry returns the same signature, and other messages are refused, after a restart and by two processes at once. | `authorize_signs_a_spend_the_scripts_accept_and_a_retry_returns_the_same_signature`, `a_bound_key_refuses_every_other_message`, `two_processes_racing_for_one_key_release_one_message` |
| A spend that cannot be valid, or that the script refuses, leaves the key free. | `a_spend_that_cannot_be_valid_leaves_the_key_free`, `a_spend_the_script_would_refuse_is_never_released` |
| The journal's signing function signs with a free key only while `Wallet::authorize` builds the transaction, and for one message. A transaction built anywhere else gets a signature only once its key is bound to its message, and a transaction in which nothing signs through the journal binds no key. | `a_free_key_signs_only_while_the_journal_runs_the_transaction` |
| Keys sign in chain order, following the sigscheme's guard. | `keys_sign_in_chain_order_and_the_journal_follows_the_controllers_guard` |
| The last key installs the head of a fresh chain, and no other key can: the journal refuses, and without it the sigscheme refuses while every other input passes. | `the_last_key_installs_the_head_of_a_fresh_chain_and_no_other_key_can` |
| An interrupted payment is sent again from the stored transaction. A crash after the reservation resumes with the same spend only, and a crash before it leaves the key free. | `an_interrupted_payment_is_sent_again_from_the_stored_transaction`, `a_crash_after_the_reservation_resumes_with_the_same_spend_and_no_other`, `a_crash_between_the_stored_transaction_and_the_reservation_leaves_the_key_free` |
| Damaged headers, tables, records and stored transactions fail closed. A record of another journal or another key does not verify. | `a_damaged_reservation_never_releases_a_signature`, `a_record_from_another_journal_or_another_slot_does_not_verify`, `a_damaged_header_or_guard_table_refuses_to_open`, `a_damaged_stored_transaction_blocks_nothing_but_its_own_retrieval` |
| No secret appears in errors, `Debug` output or stored transactions. | `no_secret_appears_in_errors_debug_output_or_stored_transactions` |
| A restored older copy signs a second message with a used key, and cannot know it. | `a_restored_snapshot_can_sign_twice_and_the_journal_cannot_know` |

## Assumptions

- **The framework holds** as kaa-core-account documents it, and every policy
  on a path holds as its own crate documents it.
- **Every opening is verified**, with `AccountExt::verify_genesis`,
  `Ots::verify_genesis` and the check of every policy's crate, on a
  transaction accepted on the intended network. Nothing on chain checks
  what a named ID is the ID of.
- **The one-time signature is unforgeable for a key used once.**
  kaspa-ots-chain's `docs/cryptography.md` reduces a forgery to a
  distinguisher for keyed BLAKE3, a BLAKE3 collision or a preimage of a
  chain step, for that project's string tags. The argument has not been
  redone for the one-byte tags here. Its steps use only what the tags
  keep: distinct encodings for the keyed derivations (`START || i`,
  `NONCE || message`), a fixed framing of the guard (65 bytes) and of the
  public key (2,049 bytes), and a fixed tag and a 32-byte salt in the
  digest.
- **BLAKE3** is collision and preimage resistant.
- **The BIP-340 challenge hash, taken modulo the group order, and the
  engine's signing hash are collision resistant**, the pinned engine
  computes the signing hash as `kaspa-consensus-core` 2.1.0 does, and
  both `OpCheckSig` and `OpCheckSigFromStack` verify BIP-340 over the 32
  bytes they are given, as `kaspa-txscript` 2.2.0 does.
  [The argument](protocol.md#the-argument) that `m` is the transaction
  rests on these.
- **One journal file, never restored and never copied,** on a filesystem
  that honors locks and durable writes.
- **The wallet shows the owner what is signed** and knows the amount of
  every input. A signature that names another controller gives the
  account away.
- **A token program is what its publisher says.** The one tested is the
  KCC-20 reference implementation's public-mint program, and KCC-20 is a
  draft.

## Not verified

- **The argument that `m` is the transaction**
  ([protocol](protocol.md#the-argument)) has not been independently
  reviewed.
- **Any independent review** of the script, the journal or the copied
  signature construction.
- **Acceptance by a node.** No node, mempool, relay policy or
  reorganization is exercised. The relay fee floor is computed locally.
- **That one of two transactions that spend the same outputs confirms**,
  such as two payments under one key. Each passes the script engine. That
  an output is spent once is the rule of the UTXO set.
- **The composition of the scripts.** It is tested with concrete
  transactions, not proven: that no other transaction gets through is not
  shown.
- **A real policy in this crate.** Paths are exercised here with a
  fixture. With the recovery policy they are exercised in
  kaa-examples-policy-recovery.
- **What a repair changes.** A spend is signed for every changed policy
  on the account's way to the sigscheme. Nothing checks what their new
  names lead to.
- **Tokens** of any program but the reference one, behind a recovery
  policy, or in a repair.
