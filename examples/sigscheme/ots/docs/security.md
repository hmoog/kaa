# The one-time-signature sigscheme: security

What the one-time-signature sigscheme guarantees, the tests that show
it, what it assumes, and what is not verified. That an asset moves only
in a transaction that spends its account, and the account only beside
the controller it names, which receives the reference to the account, is
the framework's guarantee
([kaa-core-account](../../../../core/account/README.md)). What a
recovery policy in front of the sigscheme adds is
[kaa-examples-policy-recovery-contract](../../../policy/recovery/README.md)'s.

## What it guarantees

> The sigscheme accepts a spend only under one signature of the key it
> holds the public key of, over the engine's signing hash of its input,
> which covers every input by its outpoint and every output of the
> transaction. Its successor is the one output bound to its input, where
> the key signed it, holding the public key the key signed.

Which key signs next is what the signing key decides. The script has
no rule about the next public key: a wallet's keys sign in the order of its
key chain, once each, because the [signing journal](journal.md) signs for
no other public key. So a signature that somebody forges, which two
signatures under one key can make possible, may install a key of the
forger's.

Where an account names the sigscheme directly, an asset of the account
leaves only as that key signed, and the account comes back as the key
signed: as it was, or naming another controller. Behind policies, the
signature covers every policy like every other input and output, and
what the key chain may do to the account is what the policies allow.

It does not guarantee that a key signs only one message: nothing on
chain can, and the [signing journal](journal.md) does it off chain. It
gives no recovery path and sets no limit on what the key chain does.

No claim of post-quantum security is made. The script checks no
elliptic-curve signature: what it checks rests on BLAKE3 and on the
engine's signing hash, which it takes with `OpSigHash`, and the
signature is hash-based and verified by the engine, with `OpWotsC`. But
neither the opcodes nor this script and its signer have been reviewed.

It runs only where the two opcodes do. They are in Rusty Kaspa's branch
`pq` and in no release of Kaspa, and the branch activates them on
testnet 14 alone. On any other network the script fails at the first of
them, and a sigscheme opened there cannot be spent.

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
| The payee, the change and every output amount are fixed, the values of both successors included. Signed, what either successor holds moves like any amount: neither script has a rule on its own value. | `the_payee_cannot_be_changed`, `the_change_cannot_be_sent_elsewhere`, `amounts_cannot_be_changed` |
| No output is added, removed or reordered, and no coin is swapped, added or removed. | `outputs_cannot_be_added_removed_or_reordered`, `coins_cannot_be_swapped_added_or_removed` |
| The sigscheme's successor, its next public key and the output it stands at are fixed. | `the_controllers_successor_cannot_be_changed`, `the_controllers_successor_stands_where_the_key_signed_it` |
| Only the key changes the account's successor, and with it the controller the account names. | `only_the_key_changes_the_accounts_successor` |
| The lock time, the sequences, the payload, the gas, the subnetwork and the version are fixed. | `transaction_metadata_cannot_be_changed`, `a_lock_time_is_signed_and_carried` |
| No covenant binding is added to a signed output or taken from one. | `covenant_bindings_cannot_be_added_or_removed` |
| Nothing is appended: no coin, no output, no token. | `nothing_can_be_appended_to_the_signed_transaction`, `no_token_rides_along_unsigned` |
| Nobody raises the fee of a signed transaction, the owner included: with a coin added, the sigscheme refuses and every other input passes. | `a_spend_pays_its_own_fee_and_nobody_raises_it_afterwards` |
| The transaction these tests change is the one the library assembles. | `the_transaction_the_owner_signed_passes` |

### `m` is the transaction

| Property | Test |
| --- | --- |
| A transaction changed after signing has another signing hash and is refused by the sigscheme, and every other input passes. | `a_redirected_payee_with_the_original_witness_is_refused` |
| A signature by the owner's key over the engine's hash under a hash type that leaves the outputs out is refused by the sigscheme, and every other input passes. | `a_signature_over_the_hash_of_a_weaker_type_is_refused` |
| The signing hash leaves out the amounts of the other inputs, the compute budgets and the storage mass commitment: with any of them changed, `m` is the same and the owner's witness still passes. | `the_hash_leaves_out_the_amounts_of_the_other_inputs`, `fields_outside_the_signing_hash_are_documented_not_protected` |
| The library asks the key chain to sign the engine's signing hash of the sigscheme's input and nothing else, beside the public key the sigscheme holds and the next one ([the protocol](protocol.md#what-the-key-signs)). That hash stays the same when witnesses, budgets and storage mass are added. | `the_key_signs_the_signing_hash_of_the_controllers_input`, `the_signing_hash_is_the_same_after_budgets_and_storage_mass_are_committed` |
| The compiled script takes the signing hash once, for the hash type "all", has the engine verify one one-time signature after it, and checks no signature of a secp256k1 key. The source counts no input and no output, and spells no secp256k1 key and no hash. | `the_compiled_script_takes_one_signing_hash_and_verifies_one_signature`, `the_script_has_no_bound_and_spells_no_hash` |

### Keys

| Property | Test |
| --- | --- |
| Only the key whose public key the sigscheme holds signs: a signature by another key verifies under its own public key and is refused. A signature with an altered chain value, counter, public seed or length is refused, and revealed chain values do not serve another counter. | `a_signature_needs_the_chains_next_key`, `an_altered_signature_is_refused`, `a_reground_counter_cannot_reuse_the_revealed_chain_values` |
| A signature is useless once the sigscheme has moved to the next key, and a key signs only while the sigscheme holds its public key. | `a_signature_is_useless_after_the_public_key_moves`, `keys_sign_in_chain_order` |
| The library refuses a public key that stays in place before a key is used, and a zero public key as well. The script takes a public key that stays, when its key signs that. | `the_library_refuses_a_public_key_that_stays_and_the_script_does_not` |
| A key installs the public key it signs and no other: a witness that names another public key, or a successor that holds another, is refused. | `a_key_installs_the_public_key_it_signs_and_no_other` |
| The script fixes no order of keys: a key installs a public key of another chain, or one two keys on, when it signs that. The journal signs for neither. | `the_script_fixes_no_order_of_keys`, `the_journal_lets_only_the_last_key_install_the_head_of_a_fresh_chain` |
| A signature names the outputs it spends, not only the public key. | `a_signature_names_the_outputs_it_spends_and_not_only_the_public_key` |
| The script accepts two transactions under one key, and their signatures reveal different chain values. The journal refuses the second message. | `the_script_accepts_two_transactions_under_one_key`, `a_bound_key_refuses_every_other_message` |

### One signature, one transaction

| Property | Test |
| --- | --- |
| A signature does not serve another sigscheme that holds the same public key, or another account that names the same sigscheme: each has another signing hash. | `a_signature_cannot_be_used_on_another_controller_with_the_same_public_key`, `the_controller_id_alone_separates_otherwise_identical_transactions`, `a_signature_cannot_be_used_for_another_account_that_names_the_same_controller`, `the_account_id_alone_separates_otherwise_identical_transactions` |
| The account stands at any input. A caller reference that names another input than the account's is refused by the account, under the same signature: the sigscheme reads nothing of the reference, and its signature covers no witness. The library says at which input each account stands. | `the_account_stands_behind_other_inputs_and_checks_the_caller_reference_itself`, `the_library_finds_each_account_at_its_own_input` |
| The account and the sigscheme stand where the key signed them. Moved under the owner's witness, the sigscheme refuses, and the account as well where the caller reference no longer names its input. The account finds the sigscheme behind a coin by its covenant ID, and under a signature over that order every input passes. | `the_account_and_its_controller_stand_where_the_key_signed_them` |
| Nothing of an account leaves without the account: with it left out, or an ordinary coin in its place, the coins refuse. The sigscheme itself asks for no account: where the owner's key signs such a transaction, the sigscheme passes and the coins still refuse. | `the_account_cannot_be_left_out`, `an_ordinary_coin_cannot_stand_in_for_the_account` |
| A copy of the sigscheme's output outside every covenant is not spent, even when the owner's key signs for it: the script asks for the one output bound to its input, and the engine counts an output for an input only where the input carries the output's covenant ID already. | `a_copy_of_the_controller_outside_every_covenant_is_not_spent` |
| A coin follows only its own account, even where the owner's key signs. | `a_coin_at_an_address_follows_only_its_own_account_even_when_the_owner_signs` |
| Two accounts with sigschemes of their own pay in one transaction, and each signature is needed. Two accounts that name one sigscheme never act in one transaction: in every order of the inputs, with the reference to either account, the other account refuses. | `two_accounts_with_controllers_of_their_own_pay_in_one_transaction`, `two_accounts_that_name_one_controller_never_act_in_one_transaction` |
| No rule fixes the sigscheme's input. A second sigscheme signs along in the same transaction, in front of the one the account names or behind it, decides nothing for the account and uses up a key of its own. Without the one the account names, the account refuses. | `a_second_controller_may_sign_along` |

### The key chain decides the account

| Property | Test |
| --- | --- |
| An account opens, receives at its address, pays twice, and its last key installs the head of a fresh chain. | `an_account_receives_at_its_address_and_pays_by_one_signature` |
| The key points the account at another controller, and the account ID stays. The old chain then signs for it no more. The library refuses zero and the account's own ID. | `the_key_points_the_account_at_another_controller`, `a_key_of_the_chain_can_move_the_account` |
| A stopped chain freezes an account that names the sigscheme directly. The key after the stopped one is refused by the sigscheme, and a fresh sigscheme by the account; every other input passes. | `a_stopped_chain_stays_stopped` |
| The opening of a sigscheme is one output of this script, holding a nonzero public key. | `the_controller_genesis_is_one_output_of_this_script` |
| The library pays no output that nobody can spend, and makes every successor itself. Its smallest spend is the account and the sigscheme. | `the_library_pays_no_output_that_nobody_can_spend_and_makes_every_successor_itself`, `the_smallest_spend_is_the_account_and_its_controller` |

### Behind policies

| Property | Test |
| --- | --- |
| The sigscheme signs from behind one policy and from behind two, and its signature covers every policy. | `the_controller_signs_from_behind_a_policy_it_does_not_know`, `the_controller_signs_from_behind_two_policies`, `the_signature_covers_every_policy` |
| A token moves from behind a policy. | `a_token_moves_from_behind_a_policy` |
| The library refuses what it can see is wrong with a path: a first policy the account does not name, a controller twice, a policy without its covenant ID, and a policy that is asked about a change and whose witness answers none. | `the_library_refuses_what_it_can_see_is_wrong_with_a_path`, `the_library_refuses_a_policy_that_is_asked_about_a_change_and_answers_none` |
| `Journal::authorize` runs a path before it binds a key. `Journal::sign` does not, and a key it binds to a transaction a policy refuses is used up. | `the_journal_runs_a_path_before_it_binds_a_key` |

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
| The sigscheme runs the same script units however large the spend. | `the_controller_runs_the_same_units_however_large_the_spend` |

### The script is what the documents say

| Property | Test |
| --- | --- |
| The checked-in Silverscript and the shipped artifact are what the pinned compiler produces. The app holds one actor with one entry, the script has its recorded size, and it is one file that imports nothing. | `the_generated_files_are_current`, `the_app_holds_one_actor_with_one_entry`, `the_script_size_is_the_recorded_one`, `the_script_has_no_bound_and_spells_no_hash` |
| The library signs in the format the engine verifies: every signature in these tests is made by `SigningKey::sign` and checked by `OpWotsC`, and the library's own verifier takes it too. | `an_account_receives_at_its_address_and_pays_by_one_signature` |

### The journal

| Property | Test |
| --- | --- |
| A journal is created once, with mode 0600 on Unix, and reopens as it was. One signer holds it at a time. | `a_journal_is_created_once_and_reopens_as_it_was`, `one_signer_holds_the_file_at_a_time` |
| Each key comes from the master by its number, under a domain with the crate's full name. Two journals have different masters and different heads. | `each_key_comes_from_the_master_by_slot_under_the_crates_full_name`, `journals_derive_independent_keys` |
| One message per key: a retry returns the same signature, and other messages are refused, after a restart and by two processes at once. | `authorize_signs_a_spend_the_scripts_accept_and_a_retry_returns_the_same_signature`, `a_bound_key_refuses_every_other_message`, `two_processes_racing_for_one_key_release_one_message` |
| A spend that cannot be valid, or that the script refuses, leaves the key free. | `a_spend_that_cannot_be_valid_leaves_the_key_free`, `a_spend_the_script_would_refuse_is_never_released` |
| The journal's signing function signs with a free key only while `Journal::authorize` builds the transaction, and for one message. A transaction built anywhere else gets a signature only once its key is bound to its message, and a transaction in which nothing signs through the journal binds no key. | `a_free_key_signs_only_while_the_journal_runs_the_transaction` |
| Keys sign in chain order, following the sigscheme's public key. | `keys_sign_in_chain_order_and_the_journal_follows_the_controllers_public_key` |
| The last key installs the head of a fresh chain, and the journal lets no other key: it refuses, where the script alone would take it. | `the_journal_lets_only_the_last_key_install_the_head_of_a_fresh_chain` |
| An interrupted payment is sent again from the stored transaction. A crash after the reservation resumes with the same spend only, and a crash before it leaves the key free. | `an_interrupted_payment_is_sent_again_from_the_stored_transaction`, `a_crash_after_the_reservation_resumes_with_the_same_spend_and_no_other`, `a_crash_between_the_stored_transaction_and_the_reservation_leaves_the_key_free` |
| Damaged headers, tables, records and stored transactions fail closed. A record of another journal or another key does not verify. | `a_damaged_reservation_never_releases_a_signature`, `a_record_from_another_journal_or_another_slot_does_not_verify`, `a_damaged_header_or_key_table_refuses_to_open`, `a_damaged_stored_transaction_blocks_nothing_but_its_own_retrieval` |
| No secret appears in errors, `Debug` output or stored transactions. | `no_secret_appears_in_errors_debug_output_or_stored_transactions` |
| A restored older copy signs a second message with a used key, and cannot know it. | `a_restored_snapshot_can_sign_twice_and_the_journal_cannot_know` |

## Assumptions

- **The framework holds** as kaa-core-account documents it, and every policy
  on a path holds as its own crate documents it.
- **Every opening is verified**, with `AccountExt::verify_genesis`,
  `Ots::verify_genesis` and the check of every policy's crate, on a
  transaction accepted on the intended network. Nothing on chain checks
  what a named ID is the ID of.
- **The one-time signature is unforgeable for a key used once.** It is
  WOTS+C as the SPHINCS+C paper defines and analyses it
  (<https://eprint.iacr.org/2022/778>), instantiated with keyed BLAKE3
  as `OpWotsC` has it. Nothing here redoes that analysis for this
  instantiation, for the parameters (52 chains of 31 steps, a digit sum
  of 806) or for signed bytes without randomness of the signer's own:
  the key signs the engine's signing hash as it is, and only the counter
  varies.
- **`OpWotsC` verifies as the pinned source of `kaspa-txscript` does**,
  and reaches the network that way. It is in no release of Kaspa.
- **A key's seed is secret and uniformly random**, and keyed BLAKE3
  under it is a pseudorandom function: the chain starts and the public
  seed derive from it.
- **BLAKE3** is collision and preimage resistant.
- **The engine's signing hash is collision resistant**, the engine
  computes it as `kaspa-consensus-core` 2.3.0 does, and `OpSigHash`
  pushes it for the input it runs at and the hash type it is handed, as
  the [pinned source](../../../../docs/building.md#pinned-versions) of
  `kaspa-txscript` does. That
  [`m` is the transaction](protocol.md#m-is-the-transaction) rests on
  these.
- **`OpSigHash` reaches the network as the pinned source has it.** It is
  in no release of Kaspa.
- **One journal file, never restored and never copied,** on a filesystem
  that honors locks and durable writes.
- **The wallet shows the owner what is signed** and knows the amount of
  every input. A signature that names another controller gives the
  account away.
- **A token program is what its publisher says.** The one tested is the
  KCC-20 reference implementation's public-mint program, and KCC-20 is a
  draft.

## Not verified

- **Any independent review** of the script, the journal or the signer.
- **That the signing hash alone binds a signature** to its sigscheme,
  its public key, the next one and the accounts in its transaction
  ([what the key signs](protocol.md#what-the-key-signs)). The tests show
  it for the transactions they build. It is argued, not proven.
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
  kaa-examples-policy-recovery-contract.
- **What a repair changes.** A spend is signed for every changed policy
  on the account's way to the sigscheme. Nothing checks what their new
  names lead to.
- **Tokens** of any program but the reference one, behind a recovery
  policy, or in a repair.
