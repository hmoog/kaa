# Documents

| Document | What it covers |
| --- | --- |
| [type.md](type.md) | The one-time-signature sigscheme: where it stands, named by the account or behind policies, one payment, the script and its key chain, why it signs the whole transaction, its one rule about position, how tokens fit, a comparison with kaspa-ots-chain, and how an account is opened. **Start here.** |
| [protocol.md](protocol.md) | The exact bytes: the witness, the signed message, the engine's signing hash `m` and what it covers, the helper signature, what the script fixes, the order the library uses, the layouts behind policies, why there is no bound, and every tag of the package with the function behind it. |
| [wallet.md](wallet.md) | The signing journal: what it guarantees, what it cannot, how to use it, its file layout. |
| [measurements.md](measurements.md) | Sizes and masses of payments of an account that names the controller directly, beside kaspa-ots-chain's published numbers. Token transfers. What the two signature checks cost over more inputs and outputs, what the reserve costs, and the comparison with the loop-built commitment this script replaced. |
| [security.md](security.md) | What was implemented, the binding step and what the signing hash covers, each property with the test that shows it, the assumptions, what is not verified, and the observed performance limits. |
| [open-questions.md](open-questions.md) | What is undecided or unsolved. |

The framework is documented in
[kaa-account](../../account/docs/README.md). Its `docs/types.md` is
the interface a controller implements, and it says what a sigscheme and
a policy are. This controller is a sigscheme.

The recovery path is not documented here. The recoverable policy, a
policy that can stand in front of this controller, its two slots, chains
of levels and repairs are documented in
[kaa-policy-recoverable](../../policy-recoverable/README.md).

## Figures

| Figure | Shows |
| --- | --- |
| [images/composition.svg](images/composition.svg) | Who is spent beside whom: the coin, the account and the one-time-signature sigscheme, each with its rule. And the two places the controller stands in: named by the account, or behind a policy. |
| [images/payment.svg](images/payment.svg) | One payment of an account that names the controller: its inputs and outputs, and that one signature covers all of them. |
| [images/chain.svg](images/chain.svg) | The key chain behind a one-time-signature sigscheme and what each signature does. |
| [images/compared.svg](images/compared.svg) | Where kaspa-ots-chain's vault and kaa-account with this controller put the same pieces. |
