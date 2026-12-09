"""Figures for kaa-controller-recoverable: paths, slots, chain, repair.
Usage: make_recoverable.py <out dir>

The numbers of paths and chain are the ones `cargo test --test chain --
--nocapture` prints (`what_the_controller_costs`), with a fixture in the
slots. The numbers of repair are the ones `cargo run --example chain` prints
in its steps 6 and 7, with a one-time-signature controller of
kaa-controller-ots in every spend slot. A label states a script's rule in
words, never the script's contents."""
import pathlib, sys
import svg
from svg import Fig, INK, MUTED, LINE

svg.KINDS["account"] = ("#eaf2ff", "#2b6cd4")
svg.KINDS["controller"] = ("#fdecef", "#c2385a")
svg.KINDS["rosewhite"] = ("#ffffff", "#c2385a")
svg.KINDS["closed"] = ("#f4f5f7", "#7b8794")

out = pathlib.Path(sys.argv[1])
RECOVERABLE_BYTES = "247"
SECOND_REPAIRS_FIRST = "1673"
THIRD_REPAIRS_BOTH = "2134"
SIGNED_REPAIR_ONE = "10,407"  # example, step 6: 5 inputs, 5 outputs, 10407 bytes
SIGNED_REPAIR_TWO = "10,868"  # example, step 7: 6 inputs, 6 outputs, 10868 bytes
figs = []


def header(f, x, y, label, sub=None):
    f.text(x, y, label.upper(), 12, bold=True, fill=MUTED)
    if sub:
        f.text(x, y + 18, sub, 13, fill=MUTED)


def notes(f, y, lines, step=24):
    f.comment("notes")
    for i, line in enumerate(lines):
        f.text(30, y + i * step, line, 13, limit=900)


# ---------------------------------------------------------------- 1. paths
f = Fig("paths", 960, 602, "An account, its recoverable controller and the two slots",
        "Five kinds of output. An asset is spent only beside the account A. The account A names a recoverable controller C "
        "and is spent only beside C. The recoverable controller C holds no key. It names two outputs: a spend controller S "
        "and a recovery controller R. On its spend path C is spent beside S, and the account and C come back as they were. "
        "On its recovery path C is spent beside R and comes back holding the two names its witness gives, with "
        "the same value. The recovery path checks nothing else, so a repair may also move the account or pay out what the "
        "account holds.")
header(f, 30, 34, "An account, its recoverable controller and the two slots",
       "Each box is an output. Each rule names the output that its own output must be spent beside.")
W, H, Y1 = 270, 96, 76
xs = [30, 345, 660]
f.box(xs[0], Y1, W, H, "asset", "Asset", ["one per payment received", "rule: spent only beside A"])
f.box(xs[1], Y1, W, H, "account", "Account A", ["names its controller C", "rule: spent only beside C"])
f.box(xs[2], Y1, W, H, "controller", "Recoverable controller C", ["names S and R, and holds no key", "rule: spent only beside S or R"])
for a, b in zip(xs, xs[1:]):
    f.arrow([(a + W + 2, Y1 + H / 2), (b - 2, Y1 + H / 2)])
    f.text((a + W + b) / 2, Y1 + H / 2 - 9, "beside", 12, anchor="middle", fill=MUTED)

f.comment("the two paths")
PY, PH, PW = 250, 236, 435
panels = [
    (30, "Spend path", "Spend controller S", "the spend slot: the output C names for spending",
     ["The account comes back as it was. It still names C.",
      "C comes back as it was: both names and its value.",
      "A payment cannot replace S or R or move the account.",
      "Which assets leave, and where to, is for S to decide."]),
    (495, "Recovery path", "Recovery controller R", "the recovery slot: the output C names for recovery",
     ["C comes back holding the two names its witness gives,",
      "with its value. S, R or both are replaced.",
      "Nothing else is checked. A repair may also move the",
      "account or pay out what the account holds."]),
]
for x, name, slot, slot_line, back in panels:
    f.rect(x, PY, PW, PH, "frame", rx=10)
    header(f, x + 16, PY + 26, name)
    f.box(x + 16, PY + 38, PW - 32, 58, "rosewhite", slot, [slot_line])
    f.text(x + 16, PY + 122, "What comes back", 13, bold=True, fill=MUTED)
    for i, line in enumerate(back):
        f.text(x + 16, PY + 146 + i * 22, line, 13, limit=PW - 32)
f.arrow([(xs[2] + 80, Y1 + H + 2), (xs[2] + 80, 210), (247, 210), (247, PY - 2)])
f.arrow([(xs[2] + 190, Y1 + H + 2), (xs[2] + 190, PY - 2)], dashed=True)
f.text(259, 202, "spend path: beside S", 12, fill=MUTED)
f.text(xs[2] + 200, 208, "recovery path:", 12, fill=MUTED)
f.text(xs[2] + 200, 224, "beside R", 12, fill=MUTED)

notes(f, 518, [
    "The witness picks the path, so anybody can pick either. That gives nothing away: C authorizes nothing.",
    "Whatever stands in a slot must itself authenticate everything the transaction does.",
    f"S and R are outputs of their own. A payment carries the script of S and never the script of R. C is {RECOVERABLE_BYTES} bytes of script.",
])
figs.append(f)


# ---------------------------------------------------------------- 2. slots
f = Fig("slots", 960, 470, "What may stand in a slot of a recoverable controller",
        "A recoverable controller has two slots: a spend slot and a recovery slot. Each names one output by covenant ID. "
        "Either slot takes any of three kinds of output. A controller that verifies a signature: the path opens when its "
        "script accepts the transaction. The placeholder: it refuses every transaction, so the path that names it is "
        "closed. Another recoverable controller: the path opens when that controller is spent, on either of its own paths.")
header(f, 30, 34, "What may stand in a slot", "A slot names one output by covenant ID. Either slot takes any of the three kinds on the right.")
f.rect(30, 76, 300, 260, "controller")
f.text(46, 104, "Recoverable controller", 15, bold=True)
f.text(46, 125, "holds two names and no key", 13, limit=268)
f.box(46, 142, 268, 82, "rosewhite", "Spend slot", ["names one output", "for the spend path"])
f.box(46, 238, 268, 82, "rosewhite", "Recovery slot", ["names one output", "for the recovery path"])

f.comment("the three kinds")
BX, BW, BH = 420, 510, 78
kinds = [
    (76, "rosewhite", False, "A controller that verifies a signature",
     ["The path opens when its script accepts the transaction.", "Example: the one-time-signature controller of kaa-controller-ots."]),
    (167, "closed", True, "The placeholder",
     ["It refuses every transaction, so the path that names it is closed.", "The last level of a chain of recoveries names it."]),
    (258, "controller", False, "Another recoverable controller",
     ["The path opens when that controller is spent, on either of its paths.", "It names a spend controller and a recovery controller of its own."]),
]
BUS = 374
for y, kind, dashed, title, lines in kinds:
    f.box(BX, y, BW, BH, kind, title, lines, dashed=dashed)
    f.arrow([(BUS, y + BH / 2), (BX - 2, y + BH / 2)])
f.line([(BUS, 76 + BH / 2), (BUS, 258 + BH / 2)])
for y in (183, 279):
    f.line([(316, y), (BUS, y)])

notes(f, 372, [
    "A slot holds a covenant ID, not a script. A path asks only that the named output is among the inputs.",
    "Being among the inputs shows that an output is there, not that its owner agreed to the transaction.",
    "So whatever stands in a slot must itself authenticate everything the transaction does.",
    "The tests of the script alone put a fixture that checks nothing in the slots. Never name such an output in a real account.",
])
figs.append(f)


# ---------------------------------------------------------------- 3. chain
f = Fig("chain", 960, 714, "A chain of recoveries: three levels and two repairs",
        "Left: an account A names the controller C1 of the first level. Each level is a recoverable controller. C1 names "
        "the spend controller S1 and, for recovery, C2. C2 names S2 and C3. C3 names S3 and the placeholder P, which "
        "refuses every transaction. Right: the inputs of two repairs. When the second level repairs the first, the inputs "
        "are the account, C1 on its recovery path, S2, C2 on its spend path and an asset that pays the fee. When the third "
        "level repairs the second and the first, the inputs are the account, C1 on its recovery path, C2 on its "
        "recovery path, S3, C3 on its spend path and an asset that pays the fee. A controller on its spend path returns "
        "the input right before it as it was, here its spend controller. The account stands right before C1.")
header(f, 30, 34, "Three levels", "Each level is a recoverable controller.")
header(f, 470, 34, "Two repairs", "The inputs of each transaction, in the order the tests lay them out.")

CX, CW, SX, SW = 30, 190, 250, 190
f.box(CX, 76, CW, 52, "account", "Account A", ["names C1"])
levels = [(160, "1", "S1", "C2"), (268, "2", "S2", "C3"), (376, "3", "S3", "P")]
mid = CX + CW / 2
f.arrow([(mid, 130), (mid, 158)])
f.text(mid + 9, 149, "names", 12, fill=MUTED)
for y, n, spend, recovery in levels:
    f.box(CX, y, CW, 76, "controller", f"Level {n}: controller C{n}", [f"spend slot: {spend}", f"recovery slot: {recovery}"])
    f.box(SX, y + 12, SW, 52, "rosewhite", f"Spend controller {spend}", [f"speaks for level {n}"])
    f.arrow([(CX + CW + 2, y + 38), (SX - 2, y + 38)])
    f.arrow([(mid, y + 78), (mid, y + 106)], dashed=True)
    f.text(mid + 9, y + 97, "recovery", 12, fill=MUTED)
f.box(CX, 484, CW, 52, "closed", "Placeholder P", ["refuses every transaction"], dashed=True)

f.comment("the two repairs")
FX, FW = 470, 460


def repair(y, title, size, rows):
    h = 46 + len(rows) * 32
    f.rect(FX, y, FW, h, "frame", rx=10)
    f.text(FX + 16, y + 26, title, 14, bold=True, limit=FW - 150)
    f.text(FX + FW - 16, y + 26, size, 13, anchor="end", fill=MUTED)
    for i, (kind, name, what) in enumerate(rows):
        ry = y + 38 + i * 32
        f.rect(FX + 16, ry, FW - 32, 26, kind, rx=6, sw=1.2)
        f.text(FX + 28, ry + 17.5, f"{i}  {name}", 13, bold=True, limit=168)
        f.text(FX + 204, ry + 17.5, what, 13, limit=FW - 204 - 28)
    return y + h


end = repair(76, "The second level repairs the first", f"5 inputs, {SECOND_REPAIRS_FIRST} bytes", [
    ("account", "Account A", "comes back as it was"),
    ("controller", "C1, recovery path", "comes back naming a fresh S1"),
    ("rosewhite", "S2", "opens the spend path of C2"),
    ("controller", "C2, spend path", "comes back as it was"),
    ("asset", "Asset of A", "pays the fee"),
])
repair(end + 16, "The third level repairs both above it", f"6 inputs, {THIRD_REPAIRS_BOTH} bytes", [
    ("account", "Account A", "comes back as it was"),
    ("controller", "C1, recovery path", "comes back naming a fresh S1"),
    ("controller", "C2, recovery path", "comes back naming a fresh S2"),
    ("rosewhite", "S3", "opens the spend path of C3"),
    ("controller", "C3, spend path", "comes back as it was"),
    ("asset", "Asset of A", "pays the fee"),
])

notes(f, 572, [
    "C1's recovery path opens when C2 is among the inputs, on either of C2's paths. So the third level repairs the first too.",
    "Each controller comes back at the output with the index of its input. Its script fixes no input index.",
    "A controller on its spend path returns the input right before it as it was: here its spend controller.",
    "The account stands right before C1, not before a lower level, so a repair may also move the account.",
    "P refuses every transaction, so nothing repairs the third level.",
    "In tests/chain.rs every spend controller is a fixture that checks nothing. A real one verifies a signature.",
])
figs.append(f)


# ---------------------------------------------------------------- 4. repair
f = Fig("repair", 960, 700, "A repair with a key chain at every level",
        "Left: an account A names level 1. Each of three levels is a recoverable controller, which holds no key. Level 1 "
        "names the controller of key chain 1 for spending and level 2 for recovery. Level 2 names the controller of key "
        "chain 2 and level 3. Level 3 names the controller of key chain 3 and a placeholder, which refuses every "
        "transaction. The controller of each key chain is a one-time-signature controller. Right: the inputs of the two "
        "repairs that examples/chain.rs runs. When level 2 repairs level 1, the inputs are level 2 on its spend path at "
        "input 0, the account at input 1, level 1 on its recovery path at input 2, the controller of key chain 2 at input 3, "
        f"which signs every input and every output, and an asset that pays the fee at input 4: 5 inputs, {SIGNED_REPAIR_ONE} "
        "bytes. When level 3 repairs levels 1 and 2, the inputs are level 3 on its spend path at input 0, the account at "
        "input 1, level 1 on its recovery path at input 2, level 2 on its recovery path at input 3, the controller of key "
        f"chain 3 at input 4, which signs, and an asset that pays the fee at input 5: 6 inputs, {SIGNED_REPAIR_TWO} bytes. "
        "In both, the account and the level on its spend path come back as they were, each level on its recovery path "
        "comes back naming a fresh key chain, and only the last input but one checks a signature.")
header(f, 30, 34, "Three levels", "Each level is a recoverable controller.")
header(f, 508, 34, "Two repairs", "The inputs of each, as examples/chain.rs builds them.")

CX, CW, SX, SW = 30, 204, 256, 236
f.box(CX, 76, CW, 52, "account", "Account A", ["names level 1"])
levels = [(160, 1, "level 2"), (268, 2, "level 3"), (376, 3, "placeholder")]
mid = CX + CW / 2
f.arrow([(mid, 130), (mid, 158)])
f.text(mid + 9, 149, "names", 12, fill=MUTED)
for y, n, below in levels:
    f.box(CX, y, CW, 76, "controller", f"Level {n}", [f"spend slot: key chain {n}", f"recovery slot: {below}"])
    f.box(SX, y + 12, SW, 52, "rosewhite", f"Controller of key chain {n}", ["a one-time-signature controller"])
    f.arrow([(CX + CW + 2, y + 38), (SX - 2, y + 38)])
    f.arrow([(mid, y + 78), (mid, y + 106)], dashed=True)
    f.text(mid + 9, y + 97, "recovery", 12, fill=MUTED)
f.box(CX, 484, CW, 52, "closed", "Placeholder", ["refuses every transaction"], dashed=True)

f.comment("the two repairs")
FX, FW, SPLIT = 508, 422, 216


def signed_repair(y, title, size, rows):
    h = 46 + len(rows) * 32
    f.rect(FX, y, FW, h, "frame", rx=10)
    f.text(FX + 16, y + 26, title, 14, bold=True, limit=FW - 190)
    f.text(FX + FW - 16, y + 26, size, 13, anchor="end", fill=MUTED)
    for i, (kind, name, what) in enumerate(rows):
        ry = y + 38 + i * 32
        f.rect(FX + 16, ry, FW - 32, 26, kind, rx=6, sw=1.2)
        f.text(FX + 28, ry + 17.5, f"{i}  {name}", 13, bold=True, limit=SPLIT - 24)
        f.text(FX + 16 + SPLIT, ry + 17.5, what, 13, limit=FW - 32 - SPLIT - 12)
    return y + h


end = signed_repair(76, "Level 2 repairs level 1", f"5 inputs, {SIGNED_REPAIR_ONE} bytes", [
    ("controller", "Level 2, spend path", "comes back as it was"),
    ("account", "Account A", "comes back as it was"),
    ("controller", "Level 1, recovery path", "names a fresh key chain"),
    ("rosewhite", "Controller of key chain 2", "signs the transaction"),
    ("asset", "Asset of A", "pays the fee"),
])
signed_repair(end + 16, "Level 3 repairs levels 1 and 2", f"6 inputs, {SIGNED_REPAIR_TWO} bytes", [
    ("controller", "Level 3, spend path", "comes back as it was"),
    ("account", "Account A", "comes back as it was"),
    ("controller", "Level 1, recovery path", "names a fresh key chain"),
    ("controller", "Level 2, recovery path", "names a fresh key chain"),
    ("rosewhite", "Controller of key chain 3", "signs the transaction"),
    ("asset", "Asset of A", "pays the fee"),
])

notes(f, 572, [
    "One signature covers each whole transaction. Only the last input but one checks a signature: a level holds no key.",
    "Key chain 2 signs nothing in the second repair. A level is repaired by the level below it, whatever became of its own key chain.",
    "The placeholder refuses every transaction, so nothing repairs level 3.",
    "Whoever holds key chain 2 or 3 holds the account: a repair may also pay out what it holds and move it.",
    "The sizes are those of steps 6 and 7 of the example: local execution in the script engine, not acceptance by a node.",
])
figs.append(f)


out.mkdir(parents=True, exist_ok=True)
for f in figs:
    (out / f"{f.name}.svg").write_text(f.render())
    for w in f.warnings:
        print("WARN", w)
print("wrote", [f.name for f in figs])
