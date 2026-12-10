# Documents

| Document | What it covers |
| --- | --- |
| [protocol.md](protocol.md) | The exact bytes: the state, the witness, the engine's signing hash and what it covers, the signature check with its fixed hash type, the tags, what the script fixes, and the order the library uses. **Start here.** |
| [security.md](security.md) | What was implemented, the claim, each property with the test that shows it, which rule is necessary against whom and why the others are kept, the assumptions, what is not verified, and what the controller does not protect against. |
| [measurements.md](measurements.md) | The reference payment measured offline, with the command, beside the one-time-signature sigscheme's numbers. |

The framework is documented in
[kaa-account](../../account/docs/README.md). Its `docs/types.md` is
the interface a controller implements, and it says what a sigscheme and
a policy are. This controller is a sigscheme.

The recovery path is not documented here. The recovery policy, a
policy that can stand in front of this controller, is documented in
[kaa-policy-recovery](../../policy-recovery/README.md).

## Figures

| Figure | Shows |
| --- | --- |
| [images/payment.svg](images/payment.svg) | One payment of an account that names the controller: its inputs and outputs, the rule of each script, and that one signature covers all of them. |

The figure is written by
[`docs/tools/figures/make_schnorr.py`](../../../docs/tools/figures/make_schnorr.py).
Its numbers are written in the generator and are the ones the measuring
test prints. To change it, change the generator, write into a scratch
folder from the repository root, and copy the figure into
`docs/images/`:

```sh
python3 docs/tools/figures/make_schnorr.py /tmp/figures
```
