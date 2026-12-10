# docs/tools: what writes the figures and checks the documents

Scripts that are no part of any package. They need Python 3 and no
library beyond its own. The document checker also calls git.

## Figures

Every figure under a `docs/images/` folder is written by a generator in
[`figures/`](figures):

| Generator | Writes the figures of |
| --- | --- |
| `figures/make_overview.py` | [`docs/images/`](../images), the figures of the root README |
| `figures/make_account.py` | [`crates/account/docs/images/`](../../crates/account/docs/images) |
| `figures/make_ots.py` | [`crates/sigscheme-ots/docs/images/`](../../crates/sigscheme-ots/docs/images) |
| `figures/make_recovery.py` | [`crates/policy-recovery/docs/images/`](../../crates/policy-recovery/docs/images) |
| `figures/make_schnorr.py` | [`crates/sigscheme-schnorr/docs/images/`](../../crates/sigscheme-schnorr/docs/images) |
| `figures/make_masked_schnorr.py` | [`crates/sigscheme-schnorr-masked/docs/images/`](../../crates/sigscheme-schnorr-masked/docs/images) |

`figures/svg.py` is their helper. A generator takes the folder to write
into and writes every figure of its package:

```sh
python3 docs/tools/figures/make_ots.py /tmp/figures
```

The numbers in a figure are written in its generator. They are the ones
the benchmark and the tests print, and no generator reads them from a
run. To change a figure, change the generator, write into a scratch
folder, and copy the figures that changed into the package. The other
figures come out byte for byte as they are committed.

## Documents

```sh
python3 docs/tools/check_docs.py .
```

It reads every Markdown file of the repository that git knows. It
reports every relative link whose file or heading does not exist, and
it leaves with status 1 if there is one. It also lists every backticked
name in snake case that is no test function, which is where a cited
test that does not exist shows up.
