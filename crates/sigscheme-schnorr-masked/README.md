# kaa-sigscheme-schnorr-masked

A Schnorr sigscheme for [kaa-account](../account) that holds a
commitment to its key instead of the key. Its state is BLAKE3 over a
one-byte tag of this package's own and a BIP-340 x-only public key. A spend
reveals the key, carries a BIP-340 signature by it over the engine's
signing hash of the controller's input, and installs the commitment to
another key. The script checks the signature with the engine's own
`OpCheckSig` and fixes the hash type to "all", so one signature covers
every input and every output of the transaction.

It is a sigscheme: it names no other controller and decides by itself,
by checking a signature. An account names it directly, and then its key
decides everything the account does. Or a policy stands in front of it,
such as a [recovery policy](../policy-recovery/README.md). This
package ships no policy, and its crate knows none.

> **Status: experimental research code.** It is not audited and it is
> not production-ready financial infrastructure. Do not use it with real
> funds and do not deploy it to mainnet. Everything here is shown by
> running Rusty Kaspa's script engine locally with covenant rules on.
> That is not acceptance by a node, and nothing has been submitted to a
> node or to any network. Nothing here has had an independent review,
> no claim is made that it is secure, and no claim of post-quantum
> security is made.

![One spend of a masked Schnorr sigscheme: the output holds the commitment to key 1, the spend's witness reveals key 1 and names key 2 by its commitment, and the successor holds the commitment to key 2. Key 1 is exposed from broadcast until the spend confirms. The five rules of the script in words.](docs/images/lifecycle.svg)

| Output | The rule of its script | Script |
| --- | --- | --- |
| Coin at the address, one per payment received | spent only beside its account | 59 bytes, kaa-account's |
| Account | spent only with the controller it names right after it | 147 bytes, kaa-account's |
| Masked Schnorr sigscheme | spent by the key its commitment was made of and a signature by that key over the whole transaction, and comes back holding another commitment | 163 bytes, this package's |

## What the masking protects, and what it does not

**While the controller sits unspent, the key is not on chain.** The
controller's output holds the hash of its script with the commitment in
it. The key is in no byte of the controller's opening, of the opening of
an account that names it, or of a deposit to the account
(`the_opening_holds_the_commitment_and_not_the_key` in
[`tests/spend.rs`](tests/spend.rs)).

**The spend that uses the key reveals it.** The key stands in the
spend's witness. The key it installs is named only by its commitment
(`the_installing_witness_carries_the_commitment_and_the_spending_witness_the_key`
in [`tests/spend.rs`](tests/spend.rs)). From the moment the spend is
broadcast until it confirms, the key is public and its commitment is
still the one in force. If the spend never confirms, that lasts. Whoever
derives the secret key from the revealed public key in that window can
sign a competing spend of the same outputs that pays itself and installs
a commitment of its own, and every input of it passes
(`whoever_derives_the_secret_of_a_revealed_key_before_the_spend_confirms_can_spend_in_its_place`
in [`tests/adversarial.rs`](tests/adversarial.rs)). Which of the two
confirms is decided by no script and was not run here.

**Once the spend confirms, the key it revealed opens nothing.** The
script requires the next commitment to differ from the current one, so
the revealed key never controls the successor
(`the_controller_is_spent_again_with_the_next_key_and_not_with_a_key_it_no_longer_holds`
and `the_same_commitment_again_is_refused` in
[`tests/spend.rs`](tests/spend.rs)). Without that rule the revealed key
keeps the controller
(`without_the_rotation_rule_a_revealed_key_keeps_the_controller` in
[`tests/necessity.rs`](tests/necessity.rs)).

**The script holds no history.** It refuses the commitment it holds now
and no other. A wallet can install the commitment of a key revealed two
spends ago, and that key then opens the controller again
(`the_script_holds_no_history_so_a_wallet_can_reinstall_a_key_revealed_earlier`
in [`tests/spend.rs`](tests/spend.rs)). Never installing a key that
has signed, and never using one key for two controllers, is the
wallet's job.

[docs/security.md](docs/security.md#what-the-masking-protects-and-what-it-does-not)
has the full account.

## One payment

A payment of an account that names the controller has the account at
input 0, the controller at input 1 and the coins from input 2. Outputs
0 and 1 are the account as it was and the controller holding the next
commitment
(`an_account_receives_at_its_address_and_pays_by_one_signature` in
[`tests/spend.rs`](tests/spend.rs)).

The controller's witness is the key, a 64-byte signature, the next
commitment, the dispatch tag and the script
(`the_witness_is_the_layout_the_protocol_document_gives` in
[`tests/spend.rs`](tests/spend.rs)). The script appends the hash type
byte itself, so a witness cannot choose a weaker one
(`a_witness_cannot_choose_a_weaker_hash_type` in
[`tests/adversarial.rs`](tests/adversarial.rs)). The signature is
checked against the engine's signing hash, which covers every input by
its outpoint and every output by its value, its script and its covenant
binding. So the script reads no account and still binds it: a signed
payment cannot be redirected, changed or appended to, and its signature
does not serve another transaction, another account or another
controller ([`tests/adversarial.rs`](tests/adversarial.rs),
[docs/security.md](docs/security.md#what-the-signing-hash-binds)).

The benchmark's reference payment, with reserves of 20 KAS, one coin
of 100 KAS, a payee and change, has 3 inputs and 4 outputs and is 1,088
bytes. The controller's witness is 301 of them, and its script runs
101,819 script units. Compute mass is 3,558, and 140 such payments fit
in an otherwise empty block by mass alone. The same payment with
kaa-sigscheme-ots's one-time-signature sigscheme is 9,544 bytes.
[docs/measurements.md](docs/measurements.md) has every number and the
command that prints it.

## How it composes

- **Named by the account.** The account is input 0, the controller
  input 1. Its key decides everything the account does, also which
  controller the account names next
  (`the_key_points_the_account_at_another_controller` in
  [`tests/spend.rs`](tests/spend.rs)). Such an account has no recovery
  path.
- **Behind a policy.** The account names a policy
  and names this one. In the library's layout the controller stands one
  input further back for each policy, and the signing hash covers each
  policy's input and output as it covers every other.
  [`tests/composition.rs`](tests/composition.rs) runs it behind one
  recovery policy of kaa-policy-recovery, as its spend
  controller
  (`as_the_spend_controller_of_a_recoverable_controller_a_payment_passes`)
  and as its recovery controller
  (`as_the_recovery_controller_of_a_recoverable_controller_a_repair_passes`).
  As the spend controller of a second level it repairs the first, with
  the second level in front of the account
  (`a_repair_through_a_lower_level_passes`).
- **With tokens.** One signature moves KCC-20 tokens of the account
  beside a payment in KAS (`one_signature_moves_kas_and_tokens` in
  [`tests/tokens.rs`](tests/tokens.rs)).

The script does not fix the input the controller stands at, nor the
output of its successor: that is the one output bound to its input,
wherever the key signed it, in every place
(`the_successor_stands_where_the_key_signed_it` in
[`tests/necessity.rs`](tests/necessity.rs)). Every order of the outputs
of a payment and of a repair passes
(`every_order_of_the_outputs_of_a_payment_and_of_a_repair_passes` in
[`tests/composition.rs`](tests/composition.rs)).

## How it works

The one entry of
[`contracts/sigscheme.ag`](contracts/sigscheme.ag)
takes the key, the signature and the next commitment, and requires, in
this order:

1. the key is the one the commitment was made of;
2. the signature is by that key over the engine's signing hash of this
   input under hash type "all";
3. the next commitment differs from the current one;
4. the successor keeps this controller's value.

The compiler adds that the controller comes back as exactly one output
holding this script with the next commitment, and checks the length of
each argument. [docs/protocol.md](docs/protocol.md) gives every byte.
Each rule is removed in a compiled copy in
[`tests/necessity.rs`](tests/necessity.rs): without rules 1, 2 or 3
somebody other than the owner gains. For rule 4 no such transaction
was found, and
[docs/security.md](docs/security.md#each-rule-and-what-it-stops) says
why they are kept.

## Try it

This package is one of the kaa workspace. The
[root README](../../README.md) says how to get the upstream submodules
and lists the pinned versions.
`kaa-policy-recovery` is a dev-dependency, for
[`tests/composition.rs`](tests/composition.rs) only.

From this folder:

```sh
cargo test                                  # 49 tests
cargo test --test measure -- --nocapture    # the numbers of docs/measurements.md
```

The first build takes several minutes: it compiles Rusty Kaspa's script
engine. The tests use public test keys and synthetic funding. Nothing
is submitted anywhere.

## What is and is not established

Shown by the tests, in Rusty Kaspa's script engine:

- The key is not in the openings or a deposit, it is in the witness of
  the spend that uses it, and the next key is named only by its
  commitment ([`tests/spend.rs`](tests/spend.rs)).
- A signed transaction cannot be changed or appended to, and a
  signature serves one input of one transaction
  ([`tests/adversarial.rs`](tests/adversarial.rs)).
- Once a spend is accepted, the key it revealed opens the successor no
  more, and the next key does ([`tests/spend.rs`](tests/spend.rs)).
- Rules 1, 2 and 3 of the script each stop a transaction that gets
  through without them ([`tests/necessity.rs`](tests/necessity.rs)).
- The controller works as the spend and as the recovery controller of
  a recovery policy, and as the spend controller of a second
  level that repairs the first
  ([`tests/composition.rs`](tests/composition.rs)).
- One signature moves KCC-20 tokens beside KAS
  ([`tests/tokens.rs`](tests/tokens.rs)).
- The library refuses the current commitment and zero as the next
  commitment, and a changed policy in a spend that does not say it is a
  repair, before anything is signed
  (`the_same_commitment_again_is_refused` and
  `the_library_checks_what_it_is_handed` in
  [`tests/spend.rs`](tests/spend.rs),
  `as_the_recovery_controller_of_a_recoverable_controller_a_repair_passes`
  in [`tests/composition.rs`](tests/composition.rs)).

Argued, not shown:

- That the masking hides the key: it rests on BLAKE3's preimage
  resistance.
- That nobody forges a signature: it rests on BIP-340 as the engine
  checks it.
- That rules 4 and 5 stop nothing that anybody but the key holder could
  do. They are kept for the reasons in
  [docs/security.md](docs/security.md#each-rule-and-what-it-stops).

Not established:

- Acceptance by a node, and which of two transactions that spend the
  same outputs confirms.
- How long a revealed key stays exposed, and how long deriving a secret
  key from it would take.
- That no other transaction gets through. Every test is one concrete
  transaction.
- The ways around the signature with tokens in a transaction, which are
  tried for the one-time-signature sigscheme only.
- Any independent review, and any claim of post-quantum security.

## Limits

- **A revealed key controls the controller until its spend confirms.**
  If the spend never confirms, the key stays revealed and in force.
- **The wallet keeps the history.** The script does not stop a wallet
  from installing a key that signed before.
- **The key owns an account that names the controller directly.** It
  can pay out everything and point the account at another controller.
- **The signature leaves out the amounts of the other inputs**
  (`the_signing_hash_leaves_out_the_amounts_of_the_other_inputs` in
  [`tests/adversarial.rs`](tests/adversarial.rs)). A wallet takes each
  amount from the transaction that created the outpoint.
- **The library signs a policy that comes back changed only in a spend
  that says it is a repair.** What a policy does not say of itself, the
  wallet checks
  ([src/README.md](src/README.md#what-the-library-checks-and-what-it-leaves-to-the-caller)).
- **Every opening has to be verified.** Nothing on chain checks what a
  named ID is the ID of.

## Layout

| Folder | What it holds |
| --- | --- |
| [`contracts/`](contracts/README.md) | The contract, the file with its one tagged hash as a function for other packages to import, and the generated Silverscript. |
| [`src/`](src/README.md) | The Rust crate. |
| [`tests/`](tests/README.md) | The seven test files. |
| [`docs/`](docs/README.md) | Protocol, security, measurements, and the figure. |
