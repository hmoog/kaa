"""The figure of kaa-sigscheme-schnorr-masked: the commitment, the spend
that reveals the key, and how long the revealed key stays in force.
Usage: make_masked_schnorr.py <out dir> (crates/sigscheme-schnorr-masked/docs/images).
A label states a rule in words, never a script's contents."""
import pathlib, sys
import svg
from svg import Fig, INK, MUTED

svg.KINDS["sigscheme"] = ("#e6f4f5", "#1d7f86")
svg.KINDS["public"] = (INK, INK)

out = pathlib.Path(sys.argv[1])
figs = []


def header(f, x, y, label, sub=None):
    f.text(x, y, label.upper(), 12, bold=True, fill=MUTED)
    if sub:
        f.text(x, y + 18, sub, 13, fill=MUTED)


# ---------------------------------------------------------------- lifecycle
f = Fig("lifecycle", 960, 394, "A masked Schnorr sigscheme over one spend",
        "Top: three boxes. The masked Schnorr sigscheme holds the commitment to key K1, and K1 is on no output. Spend 1 "
        "reveals K1 in its witness with a signature by K1 over the whole transaction, and names the next key K2 only by its "
        "commitment. After spend 1 the sigscheme, with the same covenant ID, holds the commitment to K2, and K1 opens it no "
        "more. Below: K1 over time. Until spend 1 is broadcast, K1 is hidden. From broadcast until spend 1 confirms, K1 is "
        "public and still in force: whoever derives its secret key in that window can sign a competing spend of the same "
        "outputs. After spend 1 confirms, K1 is public and opens nothing, and K2 is hidden as K1 was.")
header(f, 30, 34, "One spend")

XS, W, Y, H = [30, 350, 670], 260, 54, 112
f.box(XS[0], Y, W, H, "sigscheme", "Masked Schnorr sigscheme", ["holds the commitment to K1", "K1 is on no output"])
f.box(XS[1], Y, W, H, "frame", "Spend 1",["its witness reveals K1", "a signature by K1 covers the", "whole transaction", "K2 is named by its commitment"])
f.box(XS[2], Y, W, H, "sigscheme", "Masked Schnorr sigscheme", ["holds the commitment to K2", "the same covenant ID", "K1 opens it no more"])
for a, b, label in zip(XS, XS[1:], ["spent by", "installs"]):
    f.arrow([(a + W + 2, Y + H / 2), (b - 2, Y + H / 2)])
    f.text((a + W + b) / 2, Y + H / 2 - 9, label, 12, anchor="middle", fill=MUTED)

f.comment("key K1 over time")
TY = 214
header(f, 30, TY, "Key K1 over time")
BY, BH = TY + 18, 74
EDGES = [30, 320, 640, 930]
# Grey is kept for the closed policy and for what is not in a transaction,
# so only the last phase, in which K1 opens nothing, is grey.
SEGMENTS = [("sigscheme", INK, "Hidden", ["only its commitment is on chain"]),
            ("public", "#ffffff", "Public and still in force", ["whoever derives its secret key", "can sign a competing spend"]),
            ("plain", INK, "Public and opens nothing", ["K2 is hidden, as K1 was"])]
for (x0, x1), (kind, ink, title, lines) in zip(zip(EDGES, EDGES[1:]), SEGMENTS):
    f.rect(x0, BY, x1 - x0, BH, kind, rx=0)
    f.text(x0 + 14, BY + 26, title, 14, bold=True, fill=ink, limit=x1 - x0 - 28)
    for i, line in enumerate(lines):
        f.text(x0 + 14, BY + 46 + i * 18, line, 13, fill=ink, limit=x1 - x0 - 28)
for x, label in [(30, "opened"), (320, "spend 1 broadcast"), (640, "spend 1 confirms")]:
    f.line([(x, BY + BH), (x, BY + BH + 12)], color=MUTED)
    f.text(x + 4, BY + BH + 26, label, 12, fill=MUTED)

f.comment("notes")
f.text(30, BY + BH + 64, "The window lasts from broadcast to confirmation. If spend 1 never confirms, it does not close.", 13,
       fill=MUTED, limit=900)
figs.append(f)


out.mkdir(parents=True, exist_ok=True)
for f in figs:
    (out / f"{f.name}.svg").write_text(f.render())
    for w in f.warnings:
        print("WARN", w)
print("wrote", [f.name for f in figs])
