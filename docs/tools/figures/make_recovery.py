"""Figures for kaa-examples-policy-recovery. Usage: make_recovery.py <out dir>
(examples/policy-recovery/docs/images).

repair: a chain of three levels and the inputs of the two repairs that
`cargo run --example chain` signs in its steps 6 and 7, in the order the
signing library lays them out. A label states a rule in words, never a
script's contents."""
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
f = Fig("repair", 960, 682, "Repairs through a chain of recovery",
        "Left: account A names level 1. Each level is a recovery policy. Level 1 names sigscheme S1 for spending and level 2 "
        "for recovery, level 2 names sigscheme S2 and level 3, level 3 names sigscheme S3 and no recovery controller, ever. Each of S1, "
        "S2 and S3 is a one-time-signature sigscheme. Right: the inputs of two repairs, in order. Level 2 repairs level 1: "
        "level 2 on its spend path at input 0, the account, level 1 on its recovery path, S2, which signs, and a coin of A. "
        "Level 3 repairs levels 1 and 2: level 3 on its spend path at input 0, the account, level 1 and level 2 on their "
        "recovery paths, S3, which signs, and a coin of A. The account and the level on its spend path come back as they "
        "were, and each level on its recovery path comes back naming a fresh sigscheme. The account is in these repairs "
        "because a coin of A pays the fee: a repair needs no account.")
header(f, 30, 34, "A chain of three levels")
header(f, 490, 34, "Two repairs", "The inputs of each, in order.")

# GAP is the room between two boxes of the chain. It is chosen so that the
# chain ends level with the second repair on the right.
CX, CW, KX, KW, GAP = 30, 214, 300, 168, 60
mid = CX + CW / 2
f.box(CX, 60, CW, 52, "account", "Account A", ["names level 1"])
labelled(f, [(mid, 114), (mid, 112 + GAP - 2)], "names", dx=9, dy=4)
for n in (1, 2, 3):
    y = 112 + GAP + (n - 1) * (76 + GAP)
    below = f"level {n + 1}" if n < 3 else "never"
    f.box(CX, y, CW, 76, "policy", f"Level {n}", [f"spend: S{n}", f"recovery: {below}"])
    f.box(KX, y + 12, KW, 52, "sigscheme", f"Sigscheme S{n}", ["one-time signatures"])
    labelled(f, [(CX + CW + 2, y + 38), (KX - 2, y + 38)], "spend", dx=-17)
    if n < 3:
        labelled(f, [(mid, y + 78), (mid, y + 76 + GAP - 2)], "recovery", dx=9, dy=4)

f.comment("the two repairs")
FX, FW, SPLIT = 490, 440, 210


def repair(y, title, rows):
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


end = repair(60, "Level 2 repairs level 1", [
    ("policy", "Level 2, spend path", "comes back as it was"),
    ("account", "Account A", "comes back as it was"),
    ("policy", "Level 1, recovery path", "names a fresh sigscheme"),
    ("sigscheme", "Sigscheme S2", "signs the whole transaction"),
    ("coin", "Coin of A", "pays the fee"),
])
repair(end + 16, "Level 3 repairs levels 1 and 2", [
    ("policy", "Level 3, spend path", "comes back as it was"),
    ("account", "Account A", "comes back as it was"),
    ("policy", "Level 1, recovery path", "names a fresh sigscheme"),
    ("policy", "Level 2, recovery path", "names a fresh sigscheme"),
    ("sigscheme", "Sigscheme S3", "signs the whole transaction"),
    ("coin", "Coin of A", "pays the fee"),
])

notes(f, 566, [
    "A level's recovery path asks only that the level below it is among the inputs. So level 3 also repairs level 1.",
    "The lower level whose sigscheme signs takes its spend path at input 0, where no input stands before it to hold.",
    "The account stands right before level 1, the level it names. One signature covers every input and every output.",
    "Level 3 names no recovery controller, ever: its recovery slot holds zero, which no input carries, so nothing repairs it.",
    "The account is in these repairs because a coin of A pays the fee. A repair needs no account.",
])
figs.append(f)


out.mkdir(parents=True, exist_ok=True)
for f in figs:
    (out / f"{f.name}.svg").write_text(f.render())
    for w in f.warnings:
        print("WARN", w)
print("wrote", [f.name for f in figs])
