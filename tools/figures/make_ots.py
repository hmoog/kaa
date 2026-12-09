"""Figures for kaa-sigscheme-ots: composition, payment, chain, compared.
Usage: make_ots.py <out dir>

The numbers are the ones `cargo run --release --bin bench` prints. A label
states a script's rule in words, never the script's contents.

The repair by a chain of recoveries is drawn in make_recoverable.py: its
subject is the recoverable policy."""
import pathlib, sys
import svg
from svg import Fig, INK, MUTED, LINE

svg.KINDS["account"] = ("#eaf2ff", "#2b6cd4")
svg.KINDS["controller"] = ("#fdecef", "#c2385a")
svg.KINDS["rosewhite"] = ("#ffffff", "#c2385a")
svg.KINDS["closed"] = ("#f4f5f7", "#7b8794")

out = pathlib.Path(sys.argv[1])
ACCOUNT = "153"              # bench, "Scripts"
ADDRESS = "59"               # bench, "Scripts"
OTS = "6,567"                # bench, "Scripts"
PAYMENT = "9,584"           # bench, one coin, one payee and change
UP_SCRIPT = "7,073"          # bench, "Scripts": kaspa-ots-chain, measured there
UP_PAYMENT = "9,530"         # bench, "Compared with kaspa-ots-chain's vault payment"
DIFFERENCE = "54"           # bench, the sentence under that table
PERCENT = "+0.6%"           # bench, the same sentence
# The amounts of the payment the bench measures. It does not print them:
# src/bin/bench.rs, DEPOSIT, FEE and payment(), 100 - 60 - 0.05 KAS.
DEPOSITED = "100"
PAID = "60"
CHANGE = "39.95"
ROSE = "#c2385a"
GREEN = "#2a8f55"
figs = []


def header(f, x, y, label, sub=None):
    f.text(x, y, label.upper(), 12, bold=True, fill=MUTED)
    if sub:
        f.text(x, y + 18, sub, 13, fill=MUTED)


def notes(f, y, lines, step=24):
    f.comment("notes")
    for i, line in enumerate(lines):
        f.text(30, y + i * step, line, 13, limit=900)


def row(f, x, y, w, kind, title, line, h=52, dashed=False):
    f.box(x, y, w, h, kind, title, [line], dashed=dashed)


def top_box(f, x, y, w, h, kind, title, lines):
    """A box whose title sits at the top, so that boxes of one row with
    different numbers of lines start level."""
    f.rect(x, y, w, h, kind)
    f.text(x + 14, y + 29, title, 15, bold=True, limit=w - 28)
    for i, line in enumerate(lines):
        f.text(x + 14, y + 48 + i * 18, line, 13, limit=w - 28)


def inputs(f, x, y, w, rows, split):
    """The inputs of a transaction, one row each: its index and name, and
    from `split` on what it does."""
    for i, (kind, name, what) in enumerate(rows):
        ry = y + i * 32
        f.rect(x, ry, w, 26, kind, rx=6, sw=1.2)
        f.text(x + 12, ry + 17.5, f"{i}  {name}", 13, bold=True, limit=split - 20)
        f.text(x + split, ry + 17.5, what, 13, limit=w - split - 12)


# ---------------------------------------------------------------- 1. composition
f = Fig("composition", 960, 712, "Where the one-time-signature sigscheme stands",
        "A coin at the address is spent only beside the account A. The account A names one controller and is spent only beside that "
        "controller, which stands right after it. The one-time-signature sigscheme holds the guard of a chain of one-time keys "
        "and names nobody. It is spent by one signature of the next key over the whole transaction. It stands in one of two "
        "places. Named by the account: the inputs are the account at input 0, the one-time-signature sigscheme right after it at input 1 "
        "and the coins from input 2. Its key chain decides everything the account does, also which controller the account "
        "names next. There is no recovery path: a stopped chain is the end of the account. Behind a policy: the account names "
        "a policy, which holds no key and names this one, for example a recoverable policy of "
        "kaa-policy-recoverable. The inputs are the account at input 0, the policy at input 1, the one-time-signature "
        "sigscheme at input 2 and the coins from input 3. The controller stands one input further back for each policy. Its "
        "signature covers the policies like everything else. What its key chain can do to the account is what the policies allow.")
header(f, 30, 34, "Where the one-time-signature sigscheme stands",
       "Each box is an output. Each rule says when its own output is spent.")
H, Y1 = 116, 76
top = [(30, 196, "coin", "Coin", ["one per payment received", "at the account's address", "rule: spent only beside A"]),
       (271, 244, "account", "Account A", ["names one controller", "rule: spent only beside that one,", "which stands right after it"]),
       (560, 370, "rosewhite", "One-time-signature sigscheme",
        ["holds the guard of a chain of one-time keys", "names nobody: it is a sigscheme", "rule: spent by one signature of the next key",
         "over the whole transaction"])]
for x, w, kind, title, lines in top:
    top_box(f, x, Y1, w, H, kind, title, lines)
for (a, w, *_), (b, *_) in zip(top, top[1:]):
    f.arrow([(a + w + 2, Y1 + H / 2), (b - 2, Y1 + H / 2)])
    f.text((a + w + b) / 2, Y1 + H / 2 - 9, "beside", 12, anchor="middle", fill=MUTED)

f.comment("the two places")
PY, PH, PW = 254, 336, 435
LX, RX = 30, 495
SPLIT = 252
places = [
    (LX, "Named by the account", "The inputs of a payment: the path is empty.",
     [("account", "Account A", "names the controller"),
      ("rosewhite", "One-time-signature sigscheme", "signs the transaction"),
      ("coin", "Coin", "more coins follow")],
     ["The account names the controller itself.",
      "The controller stands right after the account.",
      "Its key chain decides everything the account does,",
      "also which controller the account names next.",
      "No recovery path: a stopped chain is the end of the account."]),
    (RX, "Behind a policy", "The inputs of a payment: one policy on the path.",
     [("account", "Account A", "names the policy"),
      ("controller", "Policy, holds no key", "names the controller"),
      ("rosewhite", "One-time-signature sigscheme", "signs the transaction"),
      ("coin", "Coin", "more coins follow")],
     ["The account names a policy, which holds no key and names",
      "this one, for example a recoverable policy of",
      "kaa-policy-recoverable.",
      "The controller stands one input further back for each policy.",
      "Its signature covers the policies like everything else. What",
      "its key chain can do to the account is what the policies allow."]),
]
for x, name, sub, rows, lines in places:
    f.rect(x, PY, PW, PH, "frame", rx=10)
    header(f, x + 16, PY + 26, name, sub)
    inputs(f, x + 16, PY + 58, PW - 32, rows, SPLIT)
    for i, line in enumerate(lines):
        f.text(x + 16, PY + 206 + i * 22, line, 13, limit=PW - 32)

CTRL = top[2][0]
f.arrow([(CTRL + 60, Y1 + H + 2), (CTRL + 60, 222), (247, 222), (247, PY - 2)])
f.arrow([(CTRL + 200, Y1 + H + 2), (CTRL + 200, PY - 2)])
f.text(259, 214, "the account names it: it stands right after it", 12, fill=MUTED)
f.text(CTRL + 210, 219, "a policy names it:", 12, fill=MUTED)
f.text(CTRL + 210, 234, "it stands further back", 12, fill=MUTED)

notes(f, PY + PH + 32, [
    "The controller's script fixes no input. Its successor stands at the output with the index of the controller's own input.",
    "In either place one signature covers every input and every output. Nobody can add to the transaction or change it.",
    "The recoverable policy and its recovery path are the subject of kaa-policy-recoverable. Neither library depends on the other.",
    "The account ID is the identity. Whoever pays the account sees none of the controllers.",
])
figs.append(f)


# ---------------------------------------------------------------- 2. payment
f = Fig("payment", 960, 438, "One payment of an account that names the one-time-signature sigscheme",
        "One transaction. Inputs: the account at input 0, the one-time-signature sigscheme that the account names at "
        f"input 1, with a one-time signature in its witness, and a coin of {DEPOSITED} KAS at input 2. Outputs: the account "
        "as it was at output 0, the one-time-signature sigscheme holding the guard of the next key at output 1, a payment "
        f"of {PAID} KAS to the payee at output 2, and change of {CHANGE} KAS at the account's own address at output 3. One "
        f"signature covers every input and every output. The transaction holds nothing else. It is {PAYMENT} bytes.")
f.rect(30, 22, 900, 308, "frame", rx=10)
f.text(50, 50, "Signed by one one-time signature: every input and every output. The transaction holds nothing else.", 13, bold=True, fill=MUTED, limit=860)
header(f, 50, 82, "Inputs")
header(f, 500, 82, "Outputs")
ins = [("account", "0  Account", "names the controller right after it. Holds no key."),
       ("rosewhite", "1  One-time-signature sigscheme", "verifies the signature over this transaction"),
       ("coin", f"2  Coin, {DEPOSITED} KAS", "received at the account's address")]
outs = [("account", "0  Account successor", "the account as it was"),
        ("rosewhite", "1  One-time-signature sigscheme successor", "holds the guard of the next key"),
        ("plain", f"2  Payment, {PAID} KAS", "to the payee: any address"),
        ("coin", f"3  Change, {CHANGE} KAS", "to the account's address: a new coin")]
for i, (kind, title, line) in enumerate(ins):
    row(f, 50, 96 + i * 56, 380, kind, title, line, h=48)
for i, (kind, title, line) in enumerate(outs):
    row(f, 500, 96 + i * 56, 410, kind, title, line, h=48)
f.text(50, 282, "More coins and outputs fit. The script sets no", 13, fill=MUTED, limit=380)
f.text(50, 300, "bound on either: the mass limits do.", 13, fill=MUTED, limit=380)

notes(f, 360, [
    "Nobody can add to the transaction or change it after the signature, so nobody else can pay or raise its fee.",
    "The signature is a copy of kaspa-ots-chain's with one-byte tags of this package's own: 2,048 bytes of proof and a 32-byte salt.",
    f"This payment is {PAYMENT} bytes, measured offline. The account asks for its controller right after it. The controller's script fixes no input.",
], step=22)
figs.append(f)


# ---------------------------------------------------------------- 3. chain
f = Fig("chain", 960, 430, "The chain of one-time keys behind a one-time-signature sigscheme",
        "Three guards in a row. Guard 1 commits to key 1 and to guard 2. Guard 2 commits to key 2 and to guard 3. "
        "Guard 3 commits to key 3 and to no successor: it is the last. The one-time-signature sigscheme holds guard 1 "
        "first. Each signature reveals the next guard and installs it. The last key's signature installs the head of a "
        "fresh chain, which it signs.")
header(f, 30, 34, "Built once, from the last key backwards", None)

W, H, Y = 250, 96, 60
xs = [30, 355, 680]
labels = [("Guard 1", ["commits to key 1 and to guard 2", "the controller holds it first"]),
          ("Guard 2", ["commits to key 2 and to guard 3", "installed by the first signature"]),
          ("Guard 3", ["commits to key 3 only", "the last guard of the chain"])]
for x, (title, lines) in zip(xs, labels):
    f.box(x, Y, W, H, "controller", title, lines)
for a, b in zip(xs, xs[1:]):
    f.arrow([(a + W + 2, Y + H / 2), (b - 2, Y + H / 2)])
    f.text((a + W + b) / 2, Y + H / 2 - 9, "commits to", 12, anchor="middle", fill=MUTED)

f.comment("the keys")
for i, x in enumerate(xs):
    f.box(x + 20, Y + H + 40, W - 40, 52, "rosewhite", f"One-time key {i + 1}", ["signs exactly one transaction"])
    f.arrow([(x + W / 2, Y + H + 38), (x + W / 2, Y + H + 2)])

f.comment("what a signature does")
header(f, 30, 290, "What each signature does")
steps = ["The witness gives the next guard. The script recovers the public key from the signature, as kaspa-ots-chain does.",
         "It checks that this key and the next guard give the guard it holds, and that the signature covers this exact transaction.",
         "Its successor holds the next guard. The key that just signed opens nothing any more.",
         "The last key commits to no successor. Its signature installs the head of a fresh chain, which is part of what it signs."]
for i, line in enumerate(steps):
    f.badge(41, 316 + i * 26, i + 1)
    f.text(62, 320.5 + i * 26, line, 13, limit=870)
figs.append(f)


# ---------------------------------------------------------------- 4. compared
f = Fig("compared", 960, 546, "The same one-time signature, other places for everything else",
        "Left: kaspa-ots-chain. One vault output verifies the signature, holds the whole balance, receives deposits through "
        "an entry of its own, pays out in three modes and computes its own debit for the fee. Its script is "
        f"{UP_SCRIPT} bytes. Right: kaa-account with this package's one-time-signature sigscheme, which the account names. "
        f"The account, {ACCOUNT} bytes of script, names the controller and holds no key and no funds. The "
        f"one-time-signature sigscheme, {OTS} bytes of script, holds no funds and only verifies the signature over the "
        f"exact transaction. The coins, {ADDRESS} bytes of script each, hold the balance: one coin per payment received at a "
        f"fixed address, paid out to any outputs the signature lists. One payment is {PAYMENT} bytes here and {UP_PAYMENT} "
        f"bytes there, {DIFFERENCE} bytes more ({PERCENT}).")
header(f, 30, 34, "kaspa-ots-chain", "one vault does everything")
header(f, 500, 34, "kaa-account with this controller", "named by the account: the same signature, the rest moved out")

f.comment("upstream")
f.rect(30, 70, 400, 250, "controller")
f.text(46, 96, "Vault", 15, bold=True)
f.text(46, 117, f"{UP_SCRIPT} bytes of script, one output", 13, limit=368)
parts = [("verifies the one-time signature", True), ("holds the whole balance", False), ("receives: a deposit entry and an inbox", False),
         ("pays: direct, by receipt, or vault to vault", False), ("fees: computes its own debit", False)]
for i, (line, shared) in enumerate(parts):
    f.rect(46, 132 + i * 36, 368, 28, "rosewhite" if shared else "white", rx=6, sw=1.2, stroke=(ROSE if shared else "#cbd2d9"))
    f.text(58, 151 + i * 36, line, 13, bold=shared, limit=344)

f.comment("here: the account, the controller it names, the coins")
f.rect(500, 70, 430, 96, "account")
f.text(516, 96, "Account", 15, bold=True)
f.text(516, 117, f"{ACCOUNT} bytes of script, the same for every controller", 13, limit=398)
f.rect(516, 128, 398, 28, "white", rx=6, sw=1.2)
f.text(528, 147, "names the controller: holds no key and no funds", 13, limit=374)

f.rect(500, 176, 430, 96, "controller")
f.text(516, 202, "One-time-signature sigscheme", 15, bold=True)
f.text(516, 223, f"{OTS} bytes of script, holds no funds", 13, limit=398)
f.rect(516, 234, 398, 28, "rosewhite", rx=6, sw=1.2)
f.text(528, 253, "verifies the signature over the exact transaction", 13, bold=True, limit=374)

f.rect(500, 282, 430, 138, "coin")
f.text(516, 308, "Coin", 15, bold=True)
f.text(516, 329, f"{ADDRESS} bytes of script, the same for every controller", 13, limit=398)
for i, line in enumerate(["holds the balance: one coin per payment received", "receives: an ordinary payment to a fixed address", "pays: any outputs the signature lists"]):
    f.rect(516, 340 + i * 26, 398, 22, "white", rx=5, sw=1.2, stroke=GREEN)
    f.text(528, 356 + i * 26, line, 13, limit=374)

f.arrow([(432, 248), (498, 248)])

notes(f, 452, [
    "Same: the signature scheme, its verifier, the key chain and its link rule, copied here with one-byte tags of this package's own.",
    "Different: what is signed. The vault signs a payment intent and computes the rest. Here one signature covers every input and output.",
    f"Cost: one payment is {PAYMENT} bytes here and {UP_PAYMENT} there, {DIFFERENCE} bytes more ({PERCENT}).",
    "Not here: a fee that somebody else pays or raises. Several payers work, but only built by hand.",
], step=22)
figs.append(f)


out.mkdir(parents=True, exist_ok=True)
for f in figs:
    (out / f"{f.name}.svg").write_text(f.render())
    for w in f.warnings:
        print("WARN", w)
print("wrote", [f.name for f in figs])
