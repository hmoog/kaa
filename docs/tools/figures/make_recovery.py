"""Figures for kaa-examples-policy-recovery. Usage: make_recovery.py <out dir>
(examples/policy/recovery/docs/images).

repair: a chain of two levels and the inputs of the payment and the
repair that `cargo run --example chain` signs in its steps 6 and 7, in
the order the signing library lays them out. A label states a rule in
words, never a script's contents."""
import pathlib, sys
import svg
from svg import Fig, MUTED

svg.KINDS["account"] = ("#eaf2ff", "#2b6cd4")
svg.KINDS["sigscheme"] = ("#e6f4f5", "#1d7f86")
svg.KINDS["policy"] = ("#f3ecff", "#7446c9")

out = pathlib.Path(sys.argv[1])
figs = []


def header(f, x, y, label, sub=None):
    f.text(x, y, label.upper(), 12, bold=True, fill=MUTED)
    if sub:
        f.text(x, y + 18, sub, 13, fill=MUTED)


def notes(f, y, lines, step=22):
    f.comment("notes")
    for i, line in enumerate(lines):
        f.text(30, y + i * step, line, 13, fill=MUTED, limit=900)


def labelled(f, pts, label, dx=0, dy=-9):
    f.arrow(pts)
    (x1, y1), (x2, y2) = pts[0], pts[-1]
    f.text((x1 + x2) / 2 + dx, (y1 + y2) / 2 + dy, label, 12, fill=MUTED)


# ---------------------------------------------------------------- repair
f = Fig("repair", 960, 660, "A payment and a repair through a chain of recovery",
        "Left: account A names level 1. Each level is a recovery policy. Level 1 names sigscheme S1 for spending and level 2 "
        "for recovery, level 2 names sigscheme S2 for spending and sigscheme S3 for recovery. Each of S1, S2 and S3 is a "
        "one-time-signature sigscheme. Right: the inputs of two transactions, in order. S2 pays, with S1 lost: the account, "
        "level 1 on its recovery path, level 2 on its spend path, S2, which signs, and a coin of A. Every one of them comes "
        "back as it was. S3 repairs level 1: the account, level 1 on its recovery path, which comes back naming a fresh "
        "sigscheme, level 2 on its recovery path, S3, which signs, and a coin of A. The account is in the repair because a "
        "coin of A pays the fee: a repair needs no account.")
header(f, 30, 34, "A chain of two levels")
header(f, 490, 34, "Two transactions", "The inputs of each, in order.")

CX, CW, KX, KW, GAP = 30, 214, 300, 168, 60
mid = CX + CW / 2
f.box(CX, 60, CW, 52, "account", "Account A", ["names level 1"])
labelled(f, [(mid, 114), (mid, 112 + GAP - 2)], "names", dx=9, dy=4)
for n in (1, 2):
    y = 112 + GAP + (n - 1) * (76 + GAP)
    below = "level 2" if n == 1 else "S3"
    f.box(CX, y, CW, 76, "policy", f"Level {n}", [f"spend: S{n}", f"recovery: {below}"])
    f.box(KX, y + 12, KW, 52, "sigscheme", f"Sigscheme S{n}", ["one-time signatures"])
    labelled(f, [(CX + CW + 2, y + 38), (KX - 2, y + 38)], "spend", dx=-17)
    labelled(f, [(mid, y + 78), (mid, y + 76 + GAP - 2)], "recovery", dx=9, dy=4)
f.box(CX, 112 + GAP + 2 * (76 + GAP), CW, 52, "sigscheme", "Sigscheme S3", ["one-time signatures"])

f.comment("the two transactions")
FX, FW, SPLIT = 490, 440, 210


def transaction(y, title, rows):
    h = 46 + len(rows) * 32
    f.rect(FX, y, FW, h, "frame", rx=10)
    f.text(FX + 16, y + 26, title, 14, bold=True, limit=FW - 140)
    f.text(FX + FW - 16, y + 26, f"{len(rows)} inputs", 13, anchor="end", fill=MUTED)
    for i, (kind, name, what) in enumerate(rows):
        ry = y + 38 + i * 32
        f.rect(FX + 16, ry, FW - 32, 26, kind, rx=6, sw=1.2)
        f.text(FX + 28, ry + 17.5, f"{i}  {name}", 13, bold=True, limit=SPLIT - 24)
        f.text(FX + 16 + SPLIT, ry + 17.5, what, 13, limit=FW - 32 - SPLIT - 12)
    return y + h


end = transaction(60, "S2 pays, with S1 lost", [
    ("account", "Account A", "comes back as it was"),
    ("policy", "Level 1, recovery path", "comes back as it was"),
    ("policy", "Level 2, spend path", "comes back as it was"),
    ("sigscheme", "Sigscheme S2", "signs the whole transaction"),
    ("coin", "Coin of A", "is paid out"),
])
transaction(end + 16, "S3 repairs level 1", [
    ("account", "Account A", "comes back as it was"),
    ("policy", "Level 1, recovery path", "names a fresh sigscheme"),
    ("policy", "Level 2, recovery path", "comes back as it was"),
    ("sigscheme", "Sigscheme S3", "signs the whole transaction"),
    ("coin", "Coin of A", "pays the fee"),
])

notes(f, 548, [
    "Each controller receives the reference to the input that asks it: that input's index, and whether it is changed.",
    "A level on its recovery path that comes back as it was asks the level below about a spend. That level's spend path answers.",
    "A level that is changed asks about a change. Only a recovery path answers one, so the question goes down to S3.",
    "S2 pays and changes nothing. S3 is the one sigscheme that changes a level, moves the account or closes it.",
    "The account is in the repair because a coin of A pays the fee. A repair needs no account.",
])
figs.append(f)


out.mkdir(parents=True, exist_ok=True)
for f in figs:
    (out / f"{f.name}.svg").write_text(f.render())
    for w in f.warnings:
        print("WARN", w)
print("wrote", [f.name for f in figs])
