# The crate

`kaa-policy-closed` as a Rust library. It is one file,
[`lib.rs`](lib.rs). It knows the closed policy's script and no other
controller. It authorizes nothing and signs nothing. Nothing in it
talks to a node: callers supply outpoints and UTXO entries they have
verified on their intended network.

| Item | What it holds |
| --- | --- |
| `Scripts` | The compiled script. `compile` builds `contracts/`, and `compile_from` builds sources laid out as `contracts/` is. `kit` puts it into a kaa-account `Kit` together with the apps of whatever else a transaction holds, such as a policy that names a closed policy. `kit_holding` does the same for a wallet that also moves tokens of the given KCC-20 programs. `apps` hands the app to a kit that another library assembles. `script_bytes` gives the compiled size. |
| `ClosedState` | The tag, which nothing reads. |
| `Closed` | The live output of one closed policy, and kaa-account's `Controller` for it: `Closed::script` derives the output script, `Closed::genesis` the opening transaction, `Closed::verify_genesis` checks an opening (the funding transaction binds exactly one output, that output holds this script with the stated state, and its covenant ID is the one derived for a lineage that starts with it alone), and `check` and `check_named_by` say whether an output is the closed policy it claims to be and whether an account names it. `Closed::unlock` is the one witness its script has, which the script refuses: it exists so that a test can show that. |
| `CLOSED`, `SOURCES` | The actor as a kit names it, and the contract source. |

The crate hands out no `Policy` of kaa-account. A `Policy` is laid into
a transaction that a sigscheme signs, and the closed policy's script
refuses every transaction that spends it: an argument from the source,
see the [README](../README.md#the-script).

What the library leaves to the caller:

- A check of an opening says what a lineage started as. The caller must
  establish that the funding transaction was accepted on the intended
  network.
- Nothing here, and nothing in kaa-account, tells the covenant ID of a
  closed policy from any other. `AccountState::naming`, `Account::next`
  and `Spend::next_controller` of kaa-account take it like any other
  name. Whoever writes it into an account closes the account for good.

## Together with a policy that names it

This crate depends on kaa-account and on no other controller's crate,
and no other crate's library depends on it. Whoever names a closed
policy takes both libraries and builds a kit over the same apps, as the
tests and the example of kaa-policy-recovery do, where it is a
dev-dependency:

```rust
let closing = kaa_policy_closed::Scripts::compile(build_dir)?;   // the closed policy
let rec = recovery_scripts.kit(&framework, &[&closing.closed])?;  // a kit that knows both

let closed = Closed::verify_genesis(&opening, &rec, &state)?;    // a closed policy, verified
let names = RecoverableState { spend, recovery: closed.id };      // a recovery path closed for good
```
