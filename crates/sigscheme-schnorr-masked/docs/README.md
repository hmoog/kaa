# Documents

| Document | What it covers |
| --- | --- |
| [protocol.md](protocol.md) | The exact bytes: the state and its domain tag, the witness, what the signature covers and what it leaves out, the hash type the script fixes, the five rules in the order the script checks them, what the script fixes, the order the library lays inputs and outputs in, the package's one tag and the function behind it. **Start here.** |
| [security.md](security.md) | The claim and its limits. What the masking protects and for how long, and what it does not. What the signing hash binds, with the tests that bend a signed payment. Each rule and what gets through without it, and why the two rules no attack was found for are kept. The script's lack of history. Assumptions, what is not verified, the observed costs, and what the controller does not protect against. |
| [measurements.md](measurements.md) | The benchmark's reference payment, the openings, a payment and a repair behind a recoverable policy, and a comparison with the one-time-signature sigscheme, with the commands that print every number. |

Elsewhere in the package:

| Document | What it covers |
| --- | --- |
| [../README.md](../README.md) | What this is, what it protects, one payment, how it composes, how to build and test. |
| [../tests/README.md](../tests/README.md) | The six test files, one line per test. |
| [../contracts/README.md](../contracts/README.md) | The contract and the generated Silverscript. |
| [../src/README.md](../src/README.md) | The Rust crate. |

The framework is documented in
[kaa-account](../../account/docs/README.md). Its `docs/types.md` is
the interface a controller implements, and it says what a sigscheme and
a policy are. This controller is a sigscheme.

## Figures

| Figure | Shows |
| --- | --- |
| [images/lifecycle.svg](images/lifecycle.svg) | One spend: what the controller's output holds, what the spend's witness shows and what the successor holds. How long a key is exposed. The script's five rules in words. |

The figure is plain hand-laid-out SVG with its own background, so it
reads the same in light and dark themes. It is written by
`tools/figures/make_masked_schnorr.py` at the root of the workspace. A
label in it states a rule in words. The rules as the script spells them
are in [protocol.md](protocol.md#the-rules-in-the-order-the-script-checks-them).
