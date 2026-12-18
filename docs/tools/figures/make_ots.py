"""Figures for the one-time-signature sigscheme: the key chain, and what one spend checks.
Usage: make_ots.py <out dir> (examples/sigscheme/ots/docs/images).

One concept per figure. A label states a rule in words, never a script's
contents."""
import pathlib, sys
import svg
from svg import Fig, MUTED

svg.KINDS["sigscheme"] = ("#e6f4f5", "#1d7f86")
svg.KINDS["sigschemewhite"] = ("#ffffff", "#1d7f86")

out = pathlib.Path(sys.argv[1])
figs = []


def header(f, x, y, label, sub=None):
    f.text(x, y, label.upper(), 12, bold=True, fill=MUTED)
    if sub:
        f.text(x, y + 18, sub, 13, fill=MUTED)


def numbered(f, x, y, n, line, limit, bold=False):
    f.badge(x + 11, y - 4.5, n)
    f.text(x + 32, y, line, 13, bold=bold, limit=limit)


def labelled(f, pts, label, dy=-9):
    f.arrow(pts)
    (x1, y1), (x2, y2) = pts[0], pts[-1]
    f.text((x1 + x2) / 2, (y1 + y2) / 2 + dy, label, 12, anchor="middle", fill=MUTED)


# ---------------------------------------------------------------- 1. chain
f = Fig("chain", 960, 420, "The public keys of a one-time-signature sigscheme",
        "Three public keys in a row, in the order a wallet signs, each of one one-time key. The sigscheme holds "
        "public key 1 first. The spend that key 1 signs installs public key 2, and the spend that key 2 signs "
        "installs public key 3. The spend that the last key signs installs the head of a fresh chain. The script "
        "takes whatever public key a key signs: the order is the wallet's.")
header(f, 30, 34, "The key chain", "the order a wallet signs in")
W, H, Y = 250, 84, 70
xs = [30, 355, 680]
public_keys = [("Public key 1", ["of one-time key 1", "the sigscheme holds it first"]),
               ("Public key 2", ["of one-time key 2", "installed by the spend of key 1"]),
               ("Public key 3", ["of one-time key 3", "installed by the spend of key 2"])]
for x, (title, lines) in zip(xs, public_keys):
    f.box(x, Y, W, H, "sigscheme", title, lines)
for a, b in zip(xs, xs[1:]):
    labelled(f, [(a + W + 2, Y + H / 2), (b - 2, Y + H / 2)], "installs")

f.comment("the keys")
KY = Y + H + 36
for i, x in enumerate(xs):
    f.box(x + 25, KY, W - 50, 52, "sigschemewhite", f"One-time key {i + 1}", ["signs one spend"])
    f.arrow([(x + W / 2, KY - 2), (x + W / 2, Y + H + 2)])

f.comment("what a spend does")
header(f, 30, 280, "What each spend does")
steps = ["The spend is signed by the key whose public key the sigscheme holds. Its witness names the next public key.",
         "The engine verifies the signature under the public key it holds. The script has no rule about the next one.",
         "The sigscheme comes back holding the next public key. The wallet keeps to its chain: the script fixes no order.",
         "The last key of a chain has no key after it. Its spend installs the head of a fresh chain."]
for i, line in enumerate(steps):
    numbered(f, 30, 312 + i * 26, i + 1, line, 868)
figs.append(f)


# ---------------------------------------------------------------- 2. signature
f = Fig("signature", 960, 380, "What one spend of the one-time-signature sigscheme checks",
        "Three checks in order. First, m is this transaction: the script takes m from the engine, which gives it the "
        "signing hash of this input for the hash type that covers every input and every output. A witness holds no hash. "
        "Second, the key whose public key the sigscheme holds signed m: the witness gives a signature, and the script "
        "engine verifies it over m under that public key. Third, the sigscheme comes back holding the next public "
        "key, which the witness names.")
BX, BW = 30, 900

f.comment("1. m is this transaction")
f.rect(BX, 22, BW, 140, "frame", rx=10)
numbered(f, BX + 16, 52, 1, "m is this transaction", 400, bold=True)
f.box(BX + 20, 72, 300, 60, "sigschemewhite", "Engine's signing hash", ["of this input: the transaction"])
f.box(BX + 580, 72, 300, 60, "sigschemewhite", "m", ["never part of a witness"])
labelled(f, [(BX + 322, 102), (BX + 578, 102)], "the script takes it from the engine")
f.text(BX + 20, 152, "The script asks for the hash type that covers every input and every output. A witness holds no hash.", 13, fill=MUTED, limit=860)

f.comment("2. the key of the public key signed m")
f.rect(BX, 178, BW, 124, "frame", rx=10)
numbered(f, BX + 16, 208, 2, "The key whose public key the sigscheme holds signed m", 560, bold=True)
steps = [("sigschemewhite", "m", ["the transaction,", "taken in 1"]),
         ("sigscheme", "One-time signature", ["from the witness,", "1,728 bytes"]),
         ("sigscheme", "Public key", ["the engine verifies the", "signature over m under it"])]
SW = 250
for i, (kind, title, lines) in enumerate(steps):
    f.box(BX + 20 + i * 305, 222, SW, 68, kind, title, lines)
for i in range(2):
    f.arrow([(BX + 20 + i * 305 + SW + 2, 256), (BX + 20 + (i + 1) * 305 - 2, 256)])

f.comment("3. the successor")
f.rect(BX, 318, BW, 44, "frame", rx=10)
numbered(f, BX + 16, 345, 3, "The sigscheme comes back holding the next public key: the one output bound to its input.", 840, bold=True)
figs.append(f)


out.mkdir(parents=True, exist_ok=True)
for f in figs:
    (out / f"{f.name}.svg").write_text(f.render())
    for w in f.warnings:
        print("WARN", w)
print("wrote", [f.name for f in figs])
