"""Figures for kaa-examples-sigscheme-ots: the key chain, and what one spend checks.
Usage: make_ots.py <out dir> (examples/sigscheme/ots/docs/images).

One concept per figure. A label states a rule in words, never a script's
contents."""
import pathlib, sys
import svg
from svg import Fig, MUTED

svg.KINDS["account"] = ("#eaf2ff", "#2b6cd4")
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
f = Fig("chain", 960, 420, "The key chain of a one-time-signature sigscheme",
        "Three guards in a row. Guard 1 commits to one-time key 1 and to guard 2. Guard 2 commits to key 2 and to guard 3. "
        "Guard 3 commits to key 3 and to no further guard: it is the last. The sigscheme holds guard 1 first. Each spend is "
        "signed by the key its guard commits to, and the sigscheme comes back holding the next guard. The last key's spend "
        "installs the head of a fresh chain, which it signs.")
header(f, 30, 34, "The key chain", "built once, from its last key backwards")
W, H, Y = 250, 84, 70
xs = [30, 355, 680]
guards = [("Guard 1", ["commits to key 1 and to guard 2", "the sigscheme holds it first"]),
          ("Guard 2", ["commits to key 2 and to guard 3", "installed by the spend of key 1"]),
          ("Guard 3", ["commits to key 3 only", "the last guard of the chain"])]
for x, (title, lines) in zip(xs, guards):
    f.box(x, Y, W, H, "sigscheme", title, lines)
for a, b in zip(xs, xs[1:]):
    labelled(f, [(a + W + 2, Y + H / 2), (b - 2, Y + H / 2)], "commits to")

f.comment("the keys")
KY = Y + H + 36
for i, x in enumerate(xs):
    f.box(x + 25, KY, W - 50, 52, "sigschemewhite", f"One-time key {i + 1}", ["signs one spend"])
    f.arrow([(x + W / 2, KY - 2), (x + W / 2, Y + H + 2)])

f.comment("what a spend does")
header(f, 30, 280, "What each spend does")
steps = ["The spend is signed by the key the guard commits to, and its witness gives the next guard.",
         "The script recovers the key from the signature and checks that the key and the next guard give the guard.",
         "The sigscheme comes back holding the next guard. The key that signed opens nothing any more.",
         "The last key commits to no further guard. Its spend installs the head of a fresh chain, which it signs."]
for i, line in enumerate(steps):
    numbered(f, 30, 312 + i * 26, i + 1, line, 868)
figs.append(f)


# ---------------------------------------------------------------- 2. signature
f = Fig("signature", 960, 520, "What one spend of the one-time-signature sigscheme checks",
        "Four checks in order. First, m is this transaction: the witness carries m and a helper signature by a key whose "
        "secret is 1. The same helper signature is checked against the engine's signing hash of this input and against m, "
        "and passes both only if the two are equal. Second, the message: five 32-byte words, the sigscheme's covenant ID, "
        "the covenant ID of the account at the input the witness names, the guard the sigscheme holds, the guard it holds "
        "afterwards, and m. Third, the key the guard commits to signed the message: the digest of the spend tag, the salt and the message "
        "says how far each of the proof's 64 chain values is hashed, and their ends give the one-time public key, which "
        "with the next guard must give the guard. Fourth, the sigscheme comes back holding the next guard, with its value.")
BX, BW = 30, 900

f.comment("1. m is this transaction")
f.rect(BX, 22, BW, 140, "frame", rx=10)
numbered(f, BX + 16, 52, 1, "m is this transaction", 400, bold=True)
f.box(BX + 20, 72, 240, 60, "sigschemewhite", "Engine's signing hash", ["of this input: the transaction"])
f.box(BX + 330, 72, 240, 60, "sigschemewhite", "Helper signature", ["by a key whose secret is 1"])
f.box(BX + 640, 72, 240, 60, "sigschemewhite", "m", ["from the witness"])
labelled(f, [(BX + 328, 102), (BX + 262, 102)], "checked")
labelled(f, [(BX + 572, 102), (BX + 638, 102)], "checked")
f.text(BX + 20, 152, "One signature passes both checks only if m is the engine's signing hash.", 13, fill=MUTED, limit=860)

f.comment("2. the message")
f.rect(BX, 178, BW, 124, "frame", rx=10)
numbered(f, BX + 16, 208, 2, "The message: five words of 32 bytes", 400, bold=True)
words = [("sigscheme", "Sigscheme ID", ["covenant ID of", "this input"]),
         ("account", "Account ID", ["covenant ID where", "the witness points"]),
         ("sigscheme", "Guard", ["what the sigscheme", "holds now"]),
         ("sigscheme", "Next guard", ["what it holds", "afterwards"]),
         ("sigschemewhite", "m", ["the transaction,", "checked in 1"])]
WW, WG = 164, 10
for i, (kind, title, lines) in enumerate(words):
    f.box(BX + 20 + i * (WW + WG), 222, WW, 68, kind, title, lines)

f.comment("3. the key the guard commits to signed it")
f.rect(BX, 318, BW, 124, "frame", rx=10)
numbered(f, BX + 16, 348, 3, "The key the guard commits to signed the message", 560, bold=True)
steps = [("Digest", ["of the spend tag, the salt", "and the message"]),
         ("One-time public key", ["the proof's 64 chain values,", "hashed as far as the digest says"]),
         ("Guard", ["the public key and the next", "guard must give the guard"])]
SW = 250
for i, (title, lines) in enumerate(steps):
    f.box(BX + 20 + i * 305, 362, SW, 68, "sigscheme", title, lines)
for i in range(2):
    f.arrow([(BX + 20 + i * 305 + SW + 2, 396), (BX + 20 + (i + 1) * 305 - 2, 396)])

f.comment("4. the successor")
f.rect(BX, 458, BW, 44, "frame", rx=10)
numbered(f, BX + 16, 485, 4, "The sigscheme comes back holding the next guard, with its value: the one output bound to its input.", 840, bold=True)
figs.append(f)


out.mkdir(parents=True, exist_ok=True)
for f in figs:
    (out / f"{f.name}.svg").write_text(f.render())
    for w in f.warnings:
        print("WARN", w)
print("wrote", [f.name for f in figs])
