# Tests

49 tests in seven files. Every transaction in them runs in Rusty Kaspa's
script engine with covenant rules on. That is local execution, not
acceptance by a node. Every key is a public test value derived from a
fixed byte, every signature is deterministic, and every coin is
synthetic. Nothing is submitted anywhere.

```sh
cargo test                                  # everything
cargo test --test adversarial               # one file
cargo test --test measure -- --nocapture    # prints the numbers of docs/measurements.md
cargo test --test composition -- --nocapture   # prints the sizes behind a recovery policy
KAA_UPDATE_GENERATED=1 cargo test --test generated   # rewrites contracts/generated/
```

Unless a test says otherwise, the account names the controller
directly: the account is input 0, the controller input 1 and the coin
input 2, and the outputs are the account's successor, the controller's
successor, the payee and the change.
[`common/mod.rs`](common/mod.rs) holds the scene, the keys, the
openings, a hand-built layout for the tests that bend a transaction,
and the assertions that say which inputs refuse.

| File | Tests | What it shows |
| --- | ---: | --- |
| [`spend.rs`](spend.rs) | 18 | Opening, paying, and what a spend reveals and installs. |
| [`adversarial.rs`](adversarial.rs) | 12 | A payment the owner's key signed, bent or with its signature used elsewhere. |
| [`necessity.rs`](necessity.rs) | 6 | Each `require` of the contract removed in a compiled copy. |
| [`generated.rs`](generated.rs) | 6 | The checked-in Silverscript, the size, the opcodes, the sources and the tag. Runs no transaction. |
| [`measure.rs`](measure.rs) | 1 | The benchmark's reference payment. |
| [`composition.rs`](composition.rs) | 4 | The controller behind a recovery policy of kaa-policy-recovery, a dev-dependency, and a repair through a lower level. A payment and a repair in every order of their outputs. |
| [`tokens.rs`](tokens.rs) | 2 | KCC-20 tokens of the account moved under one signature. Token outputs anywhere, in the order of their transfer. |

## `spend.rs`

| Test | Shows |
| --- | --- |
| `the_controller_genesis_is_one_output_of_this_script` | An opening is verified against the script with the state it claims, and only as one output of a lineage of its own. The state holds the library's commitment of the x-only key. |
| `the_script_and_key_commitment_make_the_commitment_the_library_makes` | Four controllers, each holding the library's commitment of another key, are each spent with that key: the script's own expression gives the library's bytes. A fixture, [`contracts/key_commitment.ag`](contracts/key_commitment.ag), runs `key_commitment` of `contracts/commitment.ag` on the same keys: it gives the same bytes and refuses others. |
| `an_account_that_names_the_controller_is_opened_and_verified` | The account is opened after its controller and names it. The library tells a controller the account names from one it does not. |
| `an_account_receives_at_its_address_and_pays_by_one_signature` | The library's layout, 3 inputs and 4 outputs. Every input passes under the budget the library commits, the fee reaches the relay floor, and both successors are what they should be. |
| `the_signing_hash_is_the_same_after_budgets_and_storage_mass_are_committed` | What the key signs is taken before the witnesses, the compute budgets and the storage mass are in the transaction, and none of them is in it. |
| `the_opening_holds_the_commitment_and_not_the_key` | The key is in no byte of the controller's opening, of the opening of the account that names it, or of a deposit to the account. |
| `the_installing_witness_carries_the_commitment_and_the_spending_witness_the_key` | A spend's witness holds the key it uses and only the commitment of the key it installs. The next spend reveals that key. |
| `the_witness_is_the_layout_the_protocol_document_gives` | The witness is five pushes: key, signature, next commitment, dispatch tag, script. The script hashes to the controller's output script and holds the commitment, not the key. |
| `the_controller_is_spent_again_with_the_next_key_and_not_with_a_key_it_no_longer_holds` | After a spend the key that spent the controller opens it no more, whatever it signs. The next key does. |
| `the_next_commitment_is_fixed_by_the_signature` | Whoever holds the signed transaction cannot change the commitment the controller holds next, with the witness alone or with the successor changed to match. |
| `a_key_that_does_not_match_the_commitment_is_refused` | Another key, with a good signature of its own over exactly this transaction, does not open the controller. The library does not assemble it. |
| `the_same_commitment_again_is_refused` | A spend that leaves the commitment in place is refused, also when the key signs exactly that. The library refuses to sign it and says why. |
| `the_script_holds_no_history_so_a_wallet_can_reinstall_a_key_revealed_earlier` | Key 1 installs key 2, key 2 installs key 1 again, and key 1, revealed in the first spend, opens the controller once more. Every input passes. |
| `the_controller_reads_no_account_and_signs_with_none_in_the_transaction` | The controller passes at input 0 with no account and an ordinary coin for the fee. A coin at the account's address beside it is refused by the coin. |
| `the_key_points_the_account_at_another_controller` | An account that names this controller comes back naming whatever the key signs, here another masked Schnorr sigscheme, which then pays. |
| `two_accounts_with_controllers_of_their_own_pass_in_every_order_of_their_outputs` | Two accounts, each right before a controller of its own, pay in one transaction, the two pairs in either order. In each of the 120 orders of the five outputs both keys sign, every input passes, and the library finds every successor where it stands. Two successors exchanged after signing are refused by both controllers. |
| `a_covenant_the_caller_starts_carries_the_id_for_the_place_it_stands` | An output of the caller's that starts a covenant carries an ID the engine derives from where it stands. Moved by the order of the outputs under the ID made for another place, the library refuses the spend before anything is signed. With the ID for its place, every input passes. |
| `the_library_checks_what_it_is_handed` | The library refuses an account that does not name the controller, a controller that is not the live output it claims, a coin of another account, and a commitment of zero, as the next commitment and in an opening. An older commitment is no error to it. It refuses an order of the outputs that is no order of the spend's outputs: too short, too long, one output twice, an index past the last. |

## `adversarial.rs`

Each test starts from a payment the owner's key signed, assembled by
the library, and changes one thing. The key is revealed in that
payment's witness, so the tests may put it in any witness. What they
cannot make is a signature.

| Test | Shows |
| --- | --- |
| `an_output_redirected_after_signing_is_refused` | The payee and the change are fixed. Only the controller refuses. The owner's key signs the redirected layout and it passes. |
| `a_changed_amount_or_fee_is_refused` | Less to the payee and more fee, more to the payee out of the change, less change: each refused by the controller alone. |
| `the_successors_cannot_be_changed` | The account's successor naming another controller, and the controller's successor with less value, are refused. |
| `nothing_can_be_appended_to_the_signed_transaction` | An ordinary coin appended with an output that takes it back, and an output paid out of the fee, are refused by the controller. |
| `a_signature_by_another_key_is_refused` | The owner's key with another key's signature over exactly this transaction is refused by the signature check. |
| `a_signature_made_for_another_transaction_is_refused` | The owner's signature of another payment, and one over the signing hash of another input of this transaction, are refused. |
| `the_same_signature_beside_another_account_that_names_the_same_controller_is_refused` | The script reads no account, and still a signature for one account does not spend another that names the same controller. |
| `a_second_controller_with_the_same_key_does_not_take_the_signature` | Two controllers can hold the commitment to one key. A signature for one does not spend the other. |
| `a_witness_cannot_choose_a_weaker_hash_type` | Signatures over the hash under "none", "single" and every "anyone can pay" type are refused. A type byte of the witness's own makes 65 bytes, refused on entry. Under "none" a redirected payment has the same hash. |
| `signatures_of_the_wrong_length_are_refused` | 0, 63, 65 and 128 bytes are each refused by the controller alone. |
| `the_signing_hash_leaves_out_the_amounts_of_the_other_inputs` | Not a refusal. A signer told another amount for the account or the coin computes the same hash. Told another amount for the controller, it computes another. |
| `whoever_derives_the_secret_of_a_revealed_key_before_the_spend_confirms_can_spend_in_its_place` | Not a refusal. With the secret of the key the owner's payment revealed, a competing spend of the same outputs pays itself, installs a commitment of its own, and passes. The test holds the owner's secret key in place of a derived one. |

## `necessity.rs`

Each case compiles a copy of the contract with one `require` taken out
and lays out one transaction twice: the shipped script must refuse it
at the controller's input and nowhere else, the copy must accept every
input of it. The copy's Silverscript must be the shipped one without
the one line the rule compiles to. The table at the top of the file
lists rule, test and what gets through.

| Test | Shows |
| --- | --- |
| `every_require_of_the_source_is_in_the_table` | The cases are all the `require`s of the source. |
| `without_the_commitment_check_a_strangers_key_pays_itself` | A stranger's key with its own signature pays the coin to the stranger. |
| `without_the_signature_check_whoever_sees_the_key_pays_itself` | Whoever reads the key in a witness pays the coin elsewhere with 64 zero bytes for a signature. |
| `without_the_rotation_rule_a_revealed_key_keeps_the_controller` | A spend keeps its commitment, and the revealed key opens the controller again. |
| `the_successor_stands_where_the_key_signed_it` | Nothing is cut: the script has no rule about where its successor stands. A payment the key signs with the successor behind the payee passes, the library finds the successor there, and no attempt by anybody else gets through. A list of attempts, not a proof. |
| `without_the_value_rule_the_key_pays_out_the_controllers_value` | A payment the key signs pays part of the controller's value out. The compiler refuses the bare removal, so the copy says the value is unrestricted. |

## `generated.rs`

| Test | Shows |
| --- | --- |
| `checked_in_silverscript_is_current` | `contracts/generated/` holds exactly what the compiler writes for the contract. |
| `the_script_size_is_the_recorded_one` | The compiled script is 163 bytes. |
| `the_app_holds_one_actor_with_one_entry` | One actor, one entry taking the key, the signature and the next commitment, and every source compiled. `sigscheme.ag` imports nothing, and `commitment.ag` holds one function. |
| `the_script_reads_no_account_and_no_other_input` | No opcode in the script reads another input, a covenant ID or another output than its successor, and no source has a loop. |
| `the_compiler_checks_each_argument_and_hands_the_signature_check_the_type_byte_all` | The lengths 32, 64 and 32 are checked on entry. One `OpCheckSig`, handed the signature with 0x01 appended and the key, followed by `OpVerify`. One BLAKE3, over the one-byte tag and the key. |
| `the_tag_is_one_private_byte_spelled_in_its_two_functions_and_in_the_packages_script` | The tag is a private one-byte constant of `src/signing.rs`, spelled once, in `commitment`. In Argent the same byte is spelled once in `key_commitment` of `contracts/commitment.ag`. `sigscheme.ag` writes the body of that function out with the witness's key, and apart from it hashes nothing and spells the byte only as the hash type it appends to the signature. |

## `measure.rs`

| Test | Shows |
| --- | --- |
| `what_the_reference_payment_costs` | Prints and asserts the numbers of [docs/measurements.md](../docs/measurements.md#the-reference-payment) for the payment kaa-sigscheme-ots's benchmark measures. |

## `composition.rs`

The account at input 0, a recovery policy right after it at
input 1 on the path, this controller at input 2, the coin at
input 3, except in the repair through a lower level, which puts the
second level in front of the account. The recovery policy's
spend path holds the input right before it, where the account stands.
These tests depend on that script, which is why they sit in a file of
their own.

| Test | Shows |
| --- | --- |
| `as_the_spend_controller_of_a_recoverable_controller_a_payment_passes` | A payment passes, the account and the recovery policy come back as they were, and this controller holds the next commitment. A payment in which the account names another controller is refused by the library with a reason, and, signed by the key all the same, by the recovery policy alone. |
| `as_the_recovery_controller_of_a_recoverable_controller_a_repair_passes` | A repair passes that installs a fresh spend controller, another masked Schnorr sigscheme, which then pays. The library signs the repair only in a spend that says it is one. It refuses to sign the same payment for the spend controller that was replaced, because the policy asks for the fresh one, and built by hand the recovery policy alone refuses it. |
| `a_repair_through_a_lower_level_passes` | A second recovery policy, on its spend path in front of the account at input 0, repairs the first, which comes back naming a fresh spend controller. This controller's key signs at input 3, and every input passes. The fresh controller then pays. |
| `every_order_of_the_outputs_of_a_payment_and_of_a_repair_passes` | Three spends, each in every order of its outputs, signed by the key in that order: a payment of an account that names this controller directly (24 orders), a payment behind a recovery policy (120) and a repair through a lower level (120). Every input passes, and the library finds each successor where it stands. |

## `tokens.rs`

| Test | Shows |
| --- | --- |
| `one_signature_moves_kas_and_tokens` | Tokens of the KCC-20 reference program, at the account's address and held by its covenant ID, move beside a payment in KAS in one spend this controller signs. Every input passes, the token's own included. What the account kept moves again under the next key. |
| `token_outputs_stand_anywhere_in_the_order_of_their_transfer` | The token's leader checks the k-th output under the token's ID, in the order of the outputs, against the k-th next state of its transfer. Of the 120 orders of five outputs, the 60 that keep the two token outputs in the order of the transfer are signed and pass. The library refuses the other 60 before anything is signed, and signed by hand, the token's leader refuses each. |

## What the tests do not show

- Acceptance by a node, mempool policy, or which of two transactions
  that spend the same outputs confirms.
- The ways around the signature with tokens in a transaction: those are
  tried for the one-time-signature sigscheme only.
- That no other transaction gets through. Every test is one concrete
  transaction.
