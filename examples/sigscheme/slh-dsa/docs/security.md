# The SLH-DSA sigscheme: security

What the SLH-DSA sigscheme guarantees, the tests that show it, what it
assumes, and what is not verified. That an asset moves only in a
transaction that spends its account, and the account only beside the
controller it names, which receives the reference to the account, is the
framework's guarantee
([kaa-core-account](../../../../core/account/README.md)).

## What it guarantees

> The sigscheme accepts a spend only under a signature of
> SLH-DSA-SHA2-128s by the key it holds, over the engine's signing hash
> of its input with hash type "all", which covers every input by its
> outpoint and every output. Its successor is the one output bound to
> its input. Where the successor stands, which key it holds and what
> value it holds are what the key signed.

This is no claim that the sigscheme is post-quantum secure. That rests
on SLH-DSA itself, on the opcodes of an unreleased branch and on a
review that has not happened ([Not verified](#not-verified)).

## Evidence

Every transaction in these tests runs in Rusty Kaspa's script engine,
locally, with covenant rules on and the opcodes of the branch `pq` on.
That is not acceptance by a node. A test that expects a refusal names
the inputs that must refuse, and every other input must pass. Unless a
row says otherwise, the account names the sigscheme directly: the
account is input 0, the sigscheme input 1 and a coin input 2.

| Property | Test |
| --- | --- |
| An opening is one output of this script holding the key, and another key is another script. | `the_controller_is_opened_as_one_output_that_holds_its_key` |
| An account pays by one signature of 7,856 bytes, the payment meets the relay fee floor, and the account and the sigscheme come back with their values. | `an_account_pays_by_one_slh_dsa_signature` |
| A key signs one payment after another, with nothing recorded in between, and the same key over the same payment gives the same signature. | `the_same_key_signs_one_payment_after_another` |
| A spend may install another key. That key signs the next payment, and the key the sigscheme held before is refused. | `a_spend_installs_another_key_and_the_old_key_signs_no_more` |
| A signed payment cannot be changed: not an output, not an amount or the fee, not the sigscheme's own value. | `a_signed_payment_cannot_be_changed` |
| No other signature takes its place: not one by another key, not one made for another transaction. | `no_other_signature_takes_its_place` |
| A signature with one bit changed is refused, and so is one of another length. | `a_signature_that_is_changed_or_of_another_length_is_refused` |
| Behind a recovery policy the sigscheme signs a payment as the spend controller and a repair as the recovery controller, and comes back holding its key. | `a_payment_passes_with_the_controller_as_the_spend_controller`, `a_repair_passes_with_the_controller_as_the_recovery_controller` |
| The checked-in Silverscript and the shipped artifact are current. The script has one actor with one entry, reads no account and no other input or output, takes one signing hash for the hash type "all", has the engine verify one signature for the parameter set 0, and is 140 bytes. | `the_generated_files_are_current`, `the_app_holds_one_actor_with_one_entry`, `the_script_reads_no_account_and_no_other_input_or_output`, `the_compiled_script_takes_one_signing_hash_and_verifies_one_signature`, `the_script_size_is_the_recorded_one` |
| The reference payment costs what the [README](../README.md#what-it-costs) says. | `what_the_reference_payment_costs` |

The [Schnorr sigscheme's tests](../../schnorr/docs/security.md) go
further for a script of the same shape: a signature beside another
account, a successor at another output, tokens beside KAS, and more ways
around a signature. They are not repeated for this script
([Not verified](#not-verified)).

## Assumptions

- **SLH-DSA signatures cannot be forged** without the secret key, and
  the pinned script engine verifies them as FIPS 205 says, with the
  crate `slh-dsa` at the pinned version.
- **The engine's signing hash is collision resistant.**
- **Every opening is verified**: the sigscheme's
  (`SlhDsa::verify_genesis`), the account's and every policy's, each
  in a transaction accepted on the intended network. Nothing on chain
  checks what a named covenant ID is the ID of.
- **The wallet** keeps the key secret, shows the owner what is signed,
  and takes the amount of every input from the transaction that created
  it.
- **The framework and every policy on the path hold** as their crates
  document.

## Not verified

- **Acceptance by a node.** Mempool policy, relay and reorganizations
  are not exercised, and the relay fee floor is computed locally. The
  opcodes the script needs are active on testnet 14 only.
- **The signature scheme and its implementation.** Neither SLH-DSA nor
  the crate that signs and verifies it is reviewed here, and no
  known-answer test of FIPS 205 runs in this workspace.
- **Side channels of signing.** The key is the caller's, and how it is
  kept and used is not looked at.
- **Which of two spends of the same outputs confirms.** The key can
  sign both, and each passes the script engine.
- **That no other transaction gets through.** Each test is one concrete
  transaction. Nothing here is a proof.
- **What the Schnorr sigscheme's tests show and these do not repeat**:
  the ways around a signature that those tests try, such as a weaker
  hash type, an added input, another account beside the same sigscheme
  and tokens in the transaction, are not tried against this script.
