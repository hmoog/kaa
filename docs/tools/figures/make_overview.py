"""Figures for the root README: one concept per figure, in the order the
README introduces them. Usage: make_overview.py <out dir> (docs/images).
A label states a rule in words, never a script's contents."""
import pathlib, sys
import svg
from svg import Fig, MUTED

svg.KINDS["account"] = ("#eaf2ff", "#2b6cd4")
svg.KINDS["controller"] = ("#fdecef", "#c2385a")
svg.KINDS["sigscheme"] = ("#e6f4f5", "#1d7f86")
svg.KINDS["policy"] = ("#f3ecff", "#7446c9")
svg.KINDS["absent"] = ("#f4f5f7", "#7b8794")
svg.KINDS["accountwhite"] = ("#ffffff", "#2b6cd4")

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
    f.text((x1 + x2) / 2 + dx, (y1 + y2) / 2 + dy, label, 12, anchor="middle", fill=MUTED)


def legend_requires(f, y):
    f.arrow([(30, y), (76, y)])
    f.text(86, y + 4.5, "requires as an input of the same transaction", 13, fill=MUTED)


# ---------------------------------------------------------------- 1. ownership
f = Fig("ownership", 960, 380, "An account owns assets",
        "Left: what an account owns. Coins, ordinary outputs at the account's address, and KCC-20 token outputs that name the "
        "account ID as their owner. Each is spent only in a transaction that also spends the account. Right: the account, one "
        "output whose covenant ID is the account ID.")
header(f, 30, 34, "Assets", "what the account owns")
header(f, 620, 34, "Account", "its identity")
f.box(30, 80, 330, 72, "coin", "Coin", ["KAS paid to the account's address", "spent only if the account is spent too"])
f.box(30, 162, 330, 52, "coin", "Another coin", ["every payment received is a coin of its own"])
f.box(30, 224, 330, 72, "token", "KCC-20 token output", ["owner = the account ID A", "spent only if the account is spent too"])
f.box(620, 140, 300, 96, "account", "Account A", ["its covenant ID A is the account ID", "fixed for the life of the account"])
labelled(f, [(362, 116), (618, 170)], "requires", dy=-12)
f.arrow([(362, 188), (618, 188)])
labelled(f, [(362, 260), (618, 206)], "requires", dy=16)
legend_requires(f, 328)
notes(f, 360, ["The address is an ordinary P2SH address. A payment to it is an ordinary payment and touches nothing of the account."])
figs.append(f)


# ---------------------------------------------------------------- 2. controller
f = Fig("controller", 960, 320, "The account requires its controller, and the controller decides",
        "Three outputs in a row. An asset requires the account. The account names its controller and requires it among the "
        "inputs, with the reference to the account. The controller's script decides whether the transaction is fine. The account "
        "checks no signature.")
W, H, Y = 270, 108, 60
f.box(30, Y, W, H, "coin", "Asset", ["a coin or a token of A", "requires the account"])
f.box(345, Y, W, H, "account", "Account A", ["names its controller C", "requires C, with a reference to A", "checks no signature"])
f.box(660, Y, W, H, "controller", "Controller C", ["its script decides whether", "the transaction is fine"])
f.arrow([(302, Y + H / 2), (343, Y + H / 2)])
f.arrow([(617, Y + H / 2), (658, Y + H / 2)])
legend_requires(f, 214)
notes(f, 250, [
    "The account comes back unchanged in every spend, except for the controller it names, which may change if C approves it.",
    "So an account whose opening was checked is exactly as sound as the controller it names.",
])
figs.append(f)


# ---------------------------------------------------------------- 3. transaction
f = Fig("transaction", 960, 480, "A payment and which script checks what",
        "Inputs: the account, its controller, here a sigscheme, and two coins. Outputs: the successors of the "
        "account and the controller, a payment and change. The account checks that its controller is an input and receives the "
        "reference to the account, and that the account comes back bound to its input with its value. Each coin checks only that the account is an input. The controller "
        "checks everything else.")
f.rect(30, 22, 900, 330, "frame", rx=10)
f.text(50, 50, "One payment", 13, bold=True, fill=MUTED)
header(f, 50, 82, "Inputs, in any order")
header(f, 500, 82, "Outputs, in any order")
ins = [("account", "Account A", "at any input"),
       ("sigscheme", "Controller C, a sigscheme", "its witness starts with the reference to the account"),
       ("coin", "Coin, 10 KAS", "at any other input"),
       ("coin", "Coin, 5 KAS", "any number of them")]
outs = [("account", "Account A", "same script and value, bound to the account's input"),
        ("sigscheme", "Controller C", "with its next key, bound to its input"),
        ("plain", "Payment, 12 KAS", "to any address"),
        ("coin", "Change, 2.9 KAS", "to the account's address: a new coin")]
for i, (kind, title, line) in enumerate(ins):
    f.box(50, 96 + i * 62, 380, 52, kind, title, [line])
for i, (kind, title, line) in enumerate(outs):
    f.box(500, 96 + i * 62, 410, 52, kind, title, [line])
checks = [("account", "The account checks", "its controller is an input and receives the reference to it, and it comes back bound to its input with its value"),
          ("coin", "Each coin checks", "the account is an input of this transaction. Nothing else."),
          ("sigscheme", "The controller checks", "everything else: a signature over the whole transaction, the controller the account names next")]
for i, (kind, title, line) in enumerate(checks):
    y = 376 + i * 30
    f.rect(30, y, 18, 18, kind, rx=4, sw=1.2)
    f.text(58, y + 14, title, 13, bold=True)
    f.text(214, y + 14, line, 13, limit=716)
figs.append(f)


# ---------------------------------------------------------------- 4. kinds
f = Fig("kinds", 960, 500, "Two kinds of controller",
        "A tree. At the top, a controller: what an account or a policy names. Below it two kinds. A sigscheme checks a signature "
        "and names no other controller: one-time signatures, Schnorr and masked Schnorr are the examples of this repository. "
        "A policy names other controllers and checks no signature: the recovery policy is the example.")
f.box(355, 30, 250, 84, "controller", "Controller", ["named by an account or a policy", "decides whether a spend is fine"], dashed=True)
f.line([(480, 116), (480, 140)])
f.line([(245, 140), (715, 140)])
f.line([(245, 140), (245, 168)])
f.line([(715, 140), (715, 168)])
f.box(80, 168, 330, 76, "sigscheme", "Sigscheme", ["checks a signature", "names no other controller"])
f.box(550, 168, 330, 76, "policy", "Policy", ["names other controllers", "checks no signature"])
leaves = [
    (100, "sigscheme", [("One-time signatures", "kaa-examples-sigscheme-ots"), ("Schnorr", "kaa-examples-sigscheme-schnorr"),
                        ("Masked Schnorr", "kaa-examples-sigscheme-schnorr-masked")]),
    (570, "policy", [("Recovery policy", "kaa-examples-policy-recovery")]),
]
for x, kind, items in leaves:
    mids = []
    for i, (title, crate) in enumerate(items):
        y = 272 + i * 62
        f.box(x + 24, y, 286, 50, kind, title, [crate], line_fill=MUTED)
        mids.append(y + 25)
        f.line([(x, y + 25), (x + 22, y + 25)])
    f.line([(x, 246), (x, mids[-1])])
notes(f, 476, ["Every chain of names ends in a sigscheme, or in a recovery slot that names nothing."])
figs.append(f)


# ---------------------------------------------------------------- 5. composition
f = Fig("composition", 960, 582, "Policies compose",
        "A tree of names. Account A names the recovery policy P1. P1 names sigscheme S1 for spending and the recovery policy P2 "
        "for recovery. P2 names sigscheme S2 for spending and sigscheme S3 for recovery. S1 signs payments. If S1's keys "
        "are lost, S2 still pays, through P1 and P2. S3 repairs P1 and P2: it is the one sigscheme that changes a name.")
f.box(355, 30, 250, 64, "account", "Account A", ["names P1"])
f.box(355, 134, 250, 80, "policy", "Recovery policy P1", ["spend: S1", "recovery: P2"])
f.box(80, 264, 320, 76, "sigscheme", "Sigscheme S1", ["one-time signatures", "signs every payment"])
f.box(560, 254, 320, 96, "policy", "Recovery policy P2", ["spend: S2", "recovery: S3"])
f.box(420, 396, 250, 76, "sigscheme", "Sigscheme S2", ["a backup key", "pays when S1 is lost"])
f.box(690, 396, 240, 76, "sigscheme", "Sigscheme S3", ["the recovery key", "repairs P1 and P2"])
labelled(f, [(480, 96), (480, 132)], "names", dx=26, dy=4)
labelled(f, [(400, 200), (280, 262)], "spend", dx=-26)
labelled(f, [(560, 200), (690, 252)], "recovery", dx=30)
labelled(f, [(650, 352), (560, 394)], "spend", dx=-24)
labelled(f, [(790, 352), (810, 394)], "recovery", dx=36)
notes(f, 504, [
    "A payment asks P1, and P1 asks S1. With S1 lost, P1 asks P2 about a spend, and P2 asks S2: the backup key pays.",
    "A repair is a change: P1 asks P2 about it, and P2 answers a change only through S3, which gives P1 a new spend controller.",
    "Each arrow points to the controller that is asked. S2 changes nothing, and S3 is the one sigscheme that changes a name.",
])
figs.append(f)


# ---------------------------------------------------------------- 5b. paths
f = Fig("paths", 960, 450, "Only the path a transaction takes is in it",
        "The tree of the previous figure twice. Left, a payment: the account A, the recovery policy P1 and the sigscheme S1 are "
        "inputs. P2, S2 and S3 are not in the transaction and add nothing to it. Right, a repair of P1: P1 and P2 on their "
        "recovery paths and S3 are inputs. The account need not be in it.")
BLUE = "#2b6cd4"
nodes = {
    "A": (157, 70, 120, "account", "Account A"),
    "P1": (157, 140, 120, "policy", "Policy P1"),
    "S1": (30, 220, 136, "sigscheme", "Sigscheme S1"),
    "P2": (275, 220, 130, "policy", "Policy P2"),
    "S2": (140, 300, 136, "sigscheme", "Sigscheme S2"),
    "S3": (288, 300, 136, "sigscheme", "Sigscheme S3"),
}
edges = {
    ("A", "P1"): [(217, 112), (217, 138)],
    ("P1", "S1"): [(190, 182), (110, 218)],
    ("P1", "P2"): [(245, 182), (330, 218)],
    ("P2", "S2"): [(310, 262), (230, 298)],
    ("P2", "S3"): [(350, 262), (356, 298)],
}
for px, title, on, foot in [
    (30, "A payment", {"A", "P1", "S1"}, "In it: A, P1 and S1. The recovery side adds nothing."),
    (495, "A repair of P1", {"P1", "P2", "S3"}, "In it: P1, P2 and S3. The account need not be."),
]:
    f.rect(px, 22, 435, 370, "frame", rx=10)
    f.text(px + 20, 50, title, 13, bold=True, fill=MUTED)
    for name, (x, y, w, kind, label) in nodes.items():
        if name in on:
            f.box(px + x, y, w, 40, kind, label, [], title_size=14)
        else:
            f.box(px + x, y, w, 40, "absent", label, [], title_size=14, dashed=True)
    for (a, b), pts in edges.items():
        moved = [(px + x, y) for x, y in pts]
        if a in on and b in on:
            f.arrow(moved, color=BLUE, sw=2)
        else:
            f.arrow(moved, dashed=True)
    f.text(px + 20, 372, foot, 13, fill=MUTED, limit=395)
f.rect(30, 412, 18, 18, "person", rx=4, sw=1.2)
f.text(58, 426, "an input of the transaction", 13, fill=MUTED)
f.rect(300, 412, 18, 18, "absent", dashed=True, rx=4, sw=1.2)
f.text(328, 426, "not in the transaction: its script is not revealed and costs nothing", 13, fill=MUTED, limit=600)
figs.append(f)


# ---------------------------------------------------------------- 6. recovery
f = Fig("recovery", 960, 380, "The two paths of the recovery policy",
        "Left, the spend path: the recovery policy P asks its spend controller S, for an account that is only spent, and "
        "comes back as it was. Right, the recovery path: P asks its recovery controller R and comes back "
        "holding two new names. Each controller approves the whole transaction it is in.")
for px, title, beside, beside_lines, after_lines, foot in [
    (30, "Spend path", "Spend controller S", ["approves the transaction"], ["spend: S", "recovery: R"],
     "P and the account that names it come back as they were."),
    (495, "Recovery path", "Recovery controller R", ["approves the transaction,", "the new names included"], ["spend: S2", "recovery: R2"],
     "P comes back holding the two names R approved."),
]:
    f.rect(px, 22, 435, 330, "frame", rx=10)
    f.text(px + 20, 50, title, 13, bold=True, fill=MUTED)
    f.box(px + 20, 74, 170, 92, "policy", "Policy P", ["spend: S", "recovery: R"])
    f.box(px + 245, 74, 170, 92, "policy", "Policy P", after_lines)
    f.arrow([(px + 192, 120), (px + 243, 120)])
    f.box(px + 20, 220, 230, 70, "controller", beside, beside_lines)
    labelled(f, [(px + 105, 168), (px + 105, 218)], "asks", dx=24, dy=4)
    f.text(px + 20, 322, foot, 13, fill=MUTED, limit=395)
figs.append(f)


# ---------------------------------------------------------------- 7. rotation
f = Fig("rotation", 960, 300, "Rotating a key",
        "A sigscheme C holds key K1. A spend signed by K1 installs key K2. C keeps its covenant ID, so the account that names C, "
        "its address and its assets do not change.")
header(f, 30, 34, "Before")
header(f, 620, 34, "After")
f.box(30, 60, 310, 92, "sigscheme", "Sigscheme C", ["holds key K1"])
f.box(620, 60, 310, 92, "sigscheme", "Sigscheme C", ["holds key K2", "the same covenant ID"])
labelled(f, [(342, 106), (618, 106)], "a spend signed by K1")
f.box(30, 190, 900, 64, "coin", "Unchanged", ["The account still names C. Its ID, its address and every asset stay as they are."])
figs.append(f)


# ---------------------------------------------------------------- 8. move
f = Fig("move", 960, 380, "Changing the controller",
        "Left: account A names controller C1. Middle: a transaction that C1 approves writes the ID C2 into the account. Right: "
        "the account names C2. The account ID, the address and every asset are the same before and after.")
header(f, 30, 34, "Before")
header(f, 370, 34, "The change")
header(f, 690, 34, "After")


def account_naming(f, x, y, names):
    f.rect(x, y, 240, 86, "account")
    f.text(x + 14, y + 26, "Account A", 15, bold=True)
    f.rect(x + 14, y + 38, 212, 34, "accountwhite", rx=6, sw=1.2)
    f.text(x + 26, y + 60, "controller", 13, bold=True)
    f.text(x + 112, y + 60, names, 13)


account_naming(f, 30, 54, "C1")
f.box(30, 180, 240, 76, "controller", "Controller C1", ["for example a sigscheme"])
f.arrow([(150, 140), (150, 178)])
f.rect(350, 54, 260, 202, "frame", rx=10)
f.text(366, 80, "One transaction, approved by C1", 13, bold=True, fill=MUTED, limit=232)
f.box(366, 94, 228, 46, "account", "in  Account A", ["names C1"])
f.box(366, 146, 228, 46, "controller", "in  Controller C1", ["approves the change"])
f.box(366, 198, 228, 46, "account", "out  Account A", ["names C2"])
account_naming(f, 690, 54, "C2")
f.box(690, 180, 240, 76, "controller", "Controller C2", ["any sigscheme or policy", "opened and verified first"])
f.arrow([(810, 140), (810, 178)])
f.arrow([(272, 97), (348, 97)])
f.arrow([(612, 97), (688, 97)])
f.box(30, 290, 900, 64, "coin", "Unchanged", ["The account ID A, the address, and every asset the account holds. Nothing is sent anywhere."])
figs.append(f)


out.mkdir(parents=True, exist_ok=True)
for f in figs:
    (out / f"{f.name}.svg").write_text(f.render())
    for w in f.warnings:
        print("WARN", w)
print("wrote", [f.name for f in figs])
