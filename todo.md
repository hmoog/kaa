# Open topics

Order: the compose refactor is finished and is kaa PR #5, with its tests migrated, so the existing tests check it against today's scripts. The controller requests follow as their own change.

## Compose refactor (branch `compose`, commit `f5781da`, kaa PR #5)

The library, the tests, the walkthroughs and the docs are migrated. `cargo test --workspace` passes (387 tests), and the three walkthroughs run.

- [x] **Sign inside Argent's callback.** `append(context, kit, |m| sign(key, m))` signs while the transaction is built. `witness`, `Spend::sign`, the `Signer` trait and the placeholder swap are gone. `message` stays for signers outside the process (OTS journal, hardware wallet).
- [x] **Drop `Beside`.** A controller answers one caller per transaction, so a spend covers one account, its policies and one signer. Several accounts in one transaction are built by hand.
- [x] Migrate the tests. `kaa_testing::Plan` keeps the one-spend transaction layout the tests index into.
- [x] Migrate the walkthroughs: `ots/examples/bench.rs`, `ots/examples/demo.rs`, `policy/recovery/examples/chain.rs`. They use `Spend::append`, `Kit::prove` and `Wallet::authorize` directly.
- [x] Migrate the docs: READMEs, `docs/*.md`, test citations (`python3 docs/tools/check_docs.py .`).
- [x] Token program: `Token::load_with` reads only the scripts of a published artifact, because the pinned Argent does not read the reference token's artifact (the failed test of kaa PR #4).
- [x] Run the tests: `cargo test --workspace`, and the walkthroughs. The benchmark prints the figures of `examples/sigscheme/ots/docs/costs.md`.
- [ ] Optional: drop the checks that only give a reason (`check_paired`, `check_closed`, `check_laid_in`, input presence, `from_tx`). Scripts and the engine enforce them anyway; the cost is worse error messages.
- [x] Drop the `repair` flag: gone with the controller requests.

## Several signers per transaction

- [ ] Replace the rule that refuses every covenant input the spend doesn't hold with "no other input whose authority reaches my signer". With signing in the callback, Argent already runs several signers' callbacks on one unsigned transaction.

## Controller requests (branch `controller-requests`, on top of PR #5, uncommitted)

The model: every controller's witness starts with a two-byte request, the input index of its caller and whether that caller is changed. The caller is the account or policy that relies on the controller. The two bytes are one number, `2 * index + spent`: the last bit is 1 for a caller that is only spent and 0 for one that is changed, the rest addresses up to 16,383 inputs. A caller finds the controller it names by covenant ID (`OpCovInputIdx(child, 0)`) and compares the first three bytes of its signature script. Position rules, the pin, `repair`, `holds_input_before` and the front placement are gone.

- [x] Account script: 101 bytes (was 88), witness 136 (was 123). Fixture IDs and addresses changed.
- [x] The request argument in every controller: ots (6,540 bytes), schnorr (144), schnorr-masked (170), the recovery policy (286, was 237).
- [x] Recovery policy: `spend` answers a caller that is only spent, `recover` answers any caller and passes a change on.
- [x] Library: `Request` in kaa-core-account, `Policy::signature_script`, `Policy::changed` and `Policy::answers_change`; a spend writes each controller the request of the input before it.
- [x] The set bit says "only spent": a script tells "the same" in one opcode (`OpEqual`) and "another" in two, so the account saves `OpNot`. The compiled recovery policy pays two bytes for it (`+ 1` where it asks about a spend); by opcode count a hand-written one pays none.
- [x] The request is built with `Op2 OpTuck OpNum2Bin OpCat`: the 2 is the width and the opcode that pushes two bytes.
- [x] The account closes for the empty push alone (`OpDup OpIf`, and `OpEqual` of the next controller with the count of authorized outputs, no byte more than before). Zero in any other length is refused. So no witness that spends an account starts with a push of two bytes, and the ID of an account is a dead name wherever it stands. With the flipped bit and without this, two zero bytes would have been the request of a caller at input 0 that is changed, and an account that names its own ID would have closed for anybody (`an_account_closes_for_the_empty_push_alone`).
- [x] Tests, walkthroughs, benchmark figures, docs and figures migrated.

What the model means for a chain of recovery, as the engine shows it: each level adds one more controller that only spends, and the recovery controller of the last level is the one controller that changes a level, moves the account or closes it. A chain whose last level names `Recovery::Never` is never changed.

Open:

- [x] That chain meaning is the one wanted, decided: one controller changes things, and the spend controller of a lower level only pays. More than one recovery key is a combinator's job (AnyOf), not a chain's.
- [x] One flag, decided. An account says one of two things: it is only spent, which is an action on its behalf, or it is changed, which is an action on the account itself. Whatever else a policy has to tell the controllers it names is that policy's own encoding, in arguments of its own after the request, for controllers written for it. A sigscheme reads none of it: its signature covers the transaction. So the request stays `2 * index + spent` and callers stand at input 16,383 or before it.
- [x] What was weighed, by opcode count and not run: `16 * index + flags` gives four flag bits for the same four opcodes in the account and callers at input 2,047 or before it; a flag byte of its own (`03 flags lo hi`) is the same packing with a multiplier of 256, one byte more in the account script and one in the witness of every controller, and no cheaper to read; two pushes cost two bytes more in each. Consensus allows a transaction 1,000 inputs (`max_tx_inputs`), and the limit on the index binds only accounts and policies, which a tool puts first: coins and sigschemes have no index in a request.
- [ ] Two more bytes in the account script, by opcode count, not run: build the push of the next controller where its length is checked (`OpSize OpDup <32> OpNumEqualVerify OpSwap OpCat`), read the successor's script before the script is built, and push the P2SH prefix before the hash so that no `OpSwap` is needed.
- [ ] Hand-written controllers, not part of this change. In a compiled controller the request costs 7 bytes per entry: 6 are the compiler's size check of the argument, which the caller's comparison of `02 lo hi` already covers, and 1 drops it.
- [ ] To check: `recover` reads a request that is a negative odd number as `spent = -1` and then asks with `2 * index - 1`, the request of the input before it. Read off the compiled listing, not run. It needs the policy spent without its caller and coming back as it was.
- [ ] Write the model up as a design note, if the docs are not enough.
- [ ] Combinators: AnyOf, Threshold/AllOf, Delay with a cancel. Check whether Argent exposes `OpCheckSequenceVerify` before Delay. A threshold whose branches end in the same key meets "one caller per transaction".

## Accounts as controllers

Asked for as a later option: a multisig that requires n of m accounts.

- [ ] A policy that requires accounts to be present needs nothing new: it holds m account IDs and requires n of them among the inputs, the address script's rule n times. A member's presence means its controller accepted the transaction. Members are named by account ID, which survives key rotation, repairs and a change of controller.
- [ ] What that does not give: the member's controllers are asked about the member account only. A recovery policy above a member answers "only spent" and never learns that the multisig is changed, so a member's spend key counts as its full voice.
- [ ] An account that is asked like a controller would take its caller's request and pass the change on. That is three witness bytes and the code to read them in every payment of every account (roughly ten bytes, not measured), or a second account script chosen at opening. The account script is fixed for the life of an account, so this is decided before anything is deployed.

## Review

- [ ] kaa PR #4 (pins Argent to the fork, with the token loader fix `6197e8b`; its checks pass) and hmoog/argent#1 (`TxBuilder::build_unsigned`). Not merged.
- [ ] kaa PR #5 (the compose refactor). Its base is `argent-build-unsigned`, so it follows PR #4. Not merged. This file is not part of it.
- [ ] Whether to remove `pub use kaa_testing::*` from each crate's `tests/common`.
