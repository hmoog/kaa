"""Figure for kaa-controller-schnorr: payment.
Usage: make_schnorr.py <out dir>

The numbers are the ones `cargo test -p kaa-controller-schnorr --test
measurements -- --nocapture` prints (`what_the_reference_payment_costs`).
A label states a script's rule in words, never the script's contents."""
import pathlib, sys
import svg
from svg import Fig, MUTED

svg.KINDS["account"] = ("#eaf2ff", "#2b6cd4")
svg.KINDS["rosewhite"] = ("#ffffff", "#c2385a")

out = pathlib.Path(sys.argv[1])
SCRIPT = "143"               # measurements test: script of the Schnorr controller
WITNESS = "248"              # measurements test: input 1, witness bytes
PAYMENT = "1,041"            # measurements test: transaction bytes
# The amounts of the payment the test measures. It does not print them:
# tests/measurements.rs, ASSET_100, 60 KAS to the payee, FEE 0.05 KAS.
DEPOSITED = "100"
PAID = "60"
CHANGE = "39.95"
figs = []


def header(f, x, y, label, sub=None):
    f.text(x, y, label.upper(), 12, bold=True, fill=MUTED)
    if sub:
        f.text(x, y + 18, sub, 13, fill=MUTED)


def notes(f, y, lines, step=22):
    f.comment("notes")
    for i, line in enumerate(lines):
        f.text(30, y + i * step, line, 13, limit=900)


def row(f, x, y, w, kind, title, lines, h):
    f.box(x, y, w, h, kind, title, lines)


# ---------------------------------------------------------------- 1. payment
f = Fig("payment", 960, 520, "One payment of an account that names the Schnorr controller",
        "One transaction. Inputs: the account at input 0, which names the controller and is spent only with it right "
        "after it; the Schnorr controller at input 1, which holds one public key and is spent only under a signature by that key over this transaction, "
        f"hash type all; and an asset of {DEPOSITED} KAS at input 2, spent only beside the account. Outputs: the account "
        "as it was at output 0; the Schnorr controller at output 1, the index of its own input, with its value, holding "
        f"the key the witness names, which may be the same key; a payment of {PAID} KAS to the payee at output 2; and "
        f"change of {CHANGE} KAS at the account's own address at output 3. The signature is checked against the engine's "
        "signing hash of input 1, which covers every input by its outpoint and every output. The controller's script "
        f"does not read the account. The transaction is {PAYMENT} bytes.")
f.rect(30, 22, 900, 368, "frame", rx=10)
f.text(50, 50, "One signature over the engine's signing hash of input 1: every input by its outpoint, every output.",
       13, bold=True, fill=MUTED, limit=860)
header(f, 50, 82, "Inputs")
header(f, 500, 82, "Outputs")
H = 62
ins = [("account", "0  Account", ["names the controller at input 1", "rule: spent only with it right after it"]),
       ("rosewhite", "1  Schnorr controller", ["holds one public key", "rule: spent only under a signature by it"]),
       ("asset", f"2  Asset, {DEPOSITED} KAS", ["received at the account's address", "rule: spent only beside the account"])]
outs = [("account", "0  Account successor", ["the account as it was"]),
        ("rosewhite", "1  Schnorr controller successor", ["at its own input's index, with its value,", "holding the next key: the same or another"]),
        ("plain", f"2  Payment, {PAID} KAS", ["to the payee: any address"]),
        ("asset", f"3  Change, {CHANGE} KAS", ["to the account's address: a new asset"])]
for i, (kind, title, lines) in enumerate(ins):
    row(f, 50, 96 + i * 70, 400, kind, title, lines, H)
for i, (kind, title, lines) in enumerate(outs):
    row(f, 500, 96 + i * 70, 410, kind, title, lines, H)
f.text(50, 330, "The signature is 64 bytes. The script adds the hash", 13, fill=MUTED, limit=400)
f.text(50, 348, "type \"all\" itself, so the witness cannot choose", 13, fill=MUTED, limit=400)
f.text(50, 366, "one that leaves inputs or outputs out.", 13, fill=MUTED, limit=400)

notes(f, 420, [
    "The controller's script does not read the account. The signature covers the account's input and its successor all the same.",
    "Nobody can add to the transaction or change it after the signature: not the payee, not the fee, not the next key.",
    f"Measured offline: the script is {SCRIPT} bytes, the controller's witness {WITNESS} bytes, the payment {PAYMENT} bytes.",
    "The account's script fixes inputs 0 and 1. The controller's own script fixes no input.",
])
figs.append(f)


out.mkdir(parents=True, exist_ok=True)
for fig in figs:
    (out / f"{fig.name}.svg").write_text(fig.render())
    for warning in fig.warnings:
        print("warning:", warning)
print(f"wrote {len(figs)} figure(s) to {out}")
