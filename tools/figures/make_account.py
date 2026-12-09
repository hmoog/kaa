"""Figures for kas-account, tokens named by account ID. Usage: make9.py <out dir>"""
import pathlib, sys
import svg
from svg import Fig, INK, MUTED, LINE

svg.KINDS["account"] = ("#eaf2ff", "#2b6cd4")
svg.KINDS["controller"] = ("#fdecef", "#c2385a")
svg.KINDS["rosewhite"] = ("#ffffff", "#c2385a")

out = pathlib.Path(sys.argv[1])
BLUE = "#2b6cd4"
figs = []


def header(f, x, y, label, sub=None):
    f.text(x, y, label.upper(), 12, bold=True, fill=MUTED)
    if sub:
        f.text(x, y + 18, sub, 13, fill=MUTED)


def row(f, x, y, w, kind, title, line, h=62):
    f.box(x, y, w, h, kind, title, [line])


# ---------------------------------------------------------------- 1. account
f = Fig("account", 960, 470, "An account, its controller and what it holds",
        "Three columns. Left: a controller, the live output of an account type, with a covenant ID of its own. "
        "Middle: the account output, whose covenant ID is the account ID. Its only state is the ID of its controller. "
        "Right: assets, ordinary outputs at the account's receive address. An asset's script has one rule, that the account is an input of the "
        "same transaction, and the account requires its controller. A KCC-20 token output names the account ID as its owner "
        "and requires the account as well.")
header(f, 30, 34, "Account type", "somebody's script, not part of this framework")
header(f, 350, 34, "Account", "this framework: one output, 153 bytes of script")
header(f, 690, 34, "Holdings", "an asset: this framework, 59 bytes")

f.comment("the controller")
f.box(30, 84, 250, 142, "controller", "Controller", ["covenant ID C", "the live output of a type", "decides who may spend,", "and how that is proven"])
for i, line in enumerate(["A type is a script: a signature scheme,", "a policy, a recovery rule. Anyone can", "write and deploy one."]):
    f.text(30, 256 + i * 18, line, 13, fill=MUTED, limit=300)

f.comment("the account")
f.rect(350, 84, 270, 232, "account")
f.text(366, 110, "Account", 15, bold=True)
f.text(366, 131, "covenant ID A = the account ID", 13, limit=238)
f.rect(366, 150, 238, 40, "white", rx=6, sw=1.2)
f.text(378, 175, "controller", 13, bold=True)
f.text(464, 175, "the ID C", 13, limit=132)
for i, line in enumerate(["A router. That one ID is all it", "stores. It holds no key and", "verifies no signature. Its one", "rule: it is spent only beside C,", "and it comes back."]):
    f.text(366, 218 + i * 19, line, 13, limit=240)

f.comment("the holdings")
f.box(690, 84, 220, 72, "asset", "Asset", ["KAS paid to the address", "script: spent only beside A"])
f.box(690, 166, 220, 52, "asset", "Another asset", ["every payment is an output"])
f.box(690, 250, 220, 54, "token", "KCC-20 token output", ["owner = the account ID A"])

f.comment("who requires whom")
f.arrow([(366, 170), (282, 170)])
f.text(324, 161, "requires", 12, anchor="middle", fill=MUTED)
f.arrow([(690, 120), (622, 120)])
f.text(656, 111, "requires", 12, anchor="middle", fill=MUTED)
f.arrow([(690, 192), (622, 192)])
f.arrow([(690, 277), (622, 277)])
f.text(656, 268, "requires", 12, anchor="middle", fill=MUTED)

f.comment("legend and notes")
f.arrow([(30, 352), (76, 352)])
f.text(86, 356.5, "requires as an input of the same transaction", 13, fill=MUTED)
f.text(30, 392, "The account ID A is the identity. The receive address is the address of the asset script, whose one rule is: spent only beside A.", 13, limit=900)
f.text(30, 414, "To move an account to another type, its controller approves a transaction that writes another ID in place of C.", 13, limit=900)
f.text(30, 436, "The account cannot see what C is. Whoever writes an ID into an account checks the output behind it first.", 13, limit=900)
f.text(30, 458, "A token is somebody else's covenant. It names A as its owner and asks for the account, as an asset does.", 13, limit=900)
figs.append(f)


# ---------------------------------------------------------------- 2. transaction
f = Fig("transaction", 960, 470, "One transaction of an account and which script checks what",
        "Inputs: the account at input 0, its controller right after it at input 1, then assets. Outputs: the account's successor "
        "at output 0, the index of the account's input, then whatever the type returns and allows. The account may stand at any "
        "input. It checks that the input right after it carries the ID it names, and that it comes back at the output of its own "
        "index with its value. Each asset checks only that the account is an input. "
        "Everything else is checked by the controller's script.")
f.rect(30, 22, 900, 330, "frame", rx=10)
f.text(50, 50, "One transaction", 13, bold=True, fill=MUTED)
header(f, 50, 82, "Inputs")
header(f, 500, 82, "Outputs")
ins = [("account", "0  Account", "at any input, here input 0"),
       ("controller", "1  Controller", "the output the account names, right after it"),
       ("asset", "2  Asset, 10 KAS", "anywhere after the controller"),
       ("asset", "3  Asset, 5 KAS", "any number of them")]
outs = [("account", "0  Account successor", "same script, same value, at the account's index"),
        ("controller", "1  Whatever the type returns", "usually its own successor"),
        ("plain", "2  Payment, 12 KAS", "to any address"),
        ("asset", "3  Change, 2.9 KAS", "to the receive address: a new asset")]
for i, (kind, title, line) in enumerate(ins):
    row(f, 50, 96 + i * 62, 380, kind, title, line, h=52)
for i, (kind, title, line) in enumerate(outs):
    row(f, 500, 96 + i * 62, 410, kind, title, line, h=52)

f.comment("who checks what")
checks = [("account", "The account checks", "the input right after it carries the ID it names, and it returns at its own index with its value"),
          ("asset", "Each asset checks", "the account is an input of this transaction. Nothing else."),
          ("controller", "The controller checks", "everything else: who signed, where the funds go, what the account names next")]
for i, (kind, title, line) in enumerate(checks):
    y = 372 + i * 30
    f.rect(30, y, 18, 18, kind, rx=4, sw=1.2)
    f.text(58, y + 14, title, 13, bold=True)
    f.text(214, y + 14, line, 13, limit=716)
figs.append(f)


# ---------------------------------------------------------------- 3. types
f = Fig("types", 960, 380, "One account under two types, one after the other",
        "Left: the account names controller C1, of a one-time-signature type. Middle: a transaction that C1 approves writes "
        "the ID C2 into the account. Right: the account names C2, of another type. The account ID, the receive address and "
        "every asset are the same before and after.")
header(f, 30, 34, "Before")
header(f, 370, 34, "The move")
header(f, 690, 34, "After")

def account(f, x, y, names):
    f.rect(x, y, 240, 86, "account")
    f.text(x + 14, y + 26, "Account A", 15, bold=True)
    f.rect(x + 14, y + 38, 212, 34, "white", rx=6, sw=1.2)
    f.text(x + 26, y + 60, "controller", 13, bold=True)
    f.text(x + 112, y + 60, names, 13)

account(f, 30, 54, "C1")
f.box(30, 180, 240, 76, "controller", "Controller C1", ["type: one-time signatures", "holds a key chain"])
f.arrow([(150, 140), (150, 178)])
f.text(160, 164, "requires", 12, fill=MUTED)

f.rect(350, 54, 260, 202, "frame", rx=10)
f.text(366, 80, "One transaction, approved by C1", 13, bold=True, fill=MUTED, limit=232)
row(f, 366, 94, 228, "account", "in 0  Account A", "names C1", h=46)
row(f, 366, 146, 228, "controller", "in 1  Controller C1", "its rules decide", h=46)
row(f, 366, 198, 228, "account", "out 0  Account A", "names C2", h=46)

account(f, 690, 54, "C2")
f.box(690, 180, 240, 76, "controller", "Controller C2", ["type: anything else", "opened and verified first"])
f.arrow([(810, 140), (810, 178)])
f.text(820, 164, "requires", 12, fill=MUTED)

f.arrow([(272, 97), (348, 97)])
f.arrow([(612, 97), (688, 97)])

f.comment("what stays")
f.box(30, 290, 900, 70, "asset", "Unchanged by the move", ["The account ID A, the receive address, and every asset and token the account holds. Nothing is re-sent."])
figs.append(f)


# ---------------------------------------------------------------- 4. tokens
f = Fig("tokens", 960, 560, "One transaction of an account that moves KAS and KCC-20 tokens",
        "Inputs: the account, its controller, one KAS asset and one token output of a KCC-20 token whose owner is the "
        "account ID. Outputs: the two successors, KAS change, tokens for a payee and token change back to the "
        "account ID. The token's script checks its own amounts and asks for an input of its owner's covenant, which is the "
        "account. The asset asks for the account too, the account for its controller, and the controller's type authenticates "
        "every output.")
f.rect(30, 22, 900, 362, "frame", rx=10)
f.text(50, 50, "One transaction", 13, bold=True, fill=MUTED)
header(f, 50, 82, "Inputs")
header(f, 500, 82, "Outputs")
ins = [("account", "0  Account, ID A", "names its controller"),
       ("controller", "1  Controller", "its type approves the whole transaction"),
       ("asset", "2  Asset, 10 KAS", "pays the fee"),
       ("token", "3  Token output, 500 tokens", "token T, owner = the account ID A")]
outs = [("account", "0  Account successor", "as before"),
        ("controller", "1  Controller successor", "as its type returns it"),
        ("asset", "2  Change, 9.9 KAS", "to the receive address"),
        ("token", "3  Token output, 120 tokens", "token T, owner = the payee"),
        ("token", "4  Token output, 380 tokens", "token T, owner = the account ID A")]
for i, (kind, title, line) in enumerate(ins):
    row(f, 50, 96 + i * 56, 380, kind, title, line, h=48)
for i, (kind, title, line) in enumerate(outs):
    row(f, 500, 96 + i * 56, 410, kind, title, line, h=48)
f.text(50, 344, "A deposit of tokens is an ordinary KCC-20 transfer to A.", 13, fill=MUTED, limit=380)
f.text(50, 362, "It involves neither the account nor its controller.", 13, fill=MUTED, limit=380)

f.comment("who checks what")
checks = [("token", "The token checks", "its own rules: 500 in, 500 out, and that its owner is an input of this transaction. Here: the account."),
          ("asset", "The asset checks", "the account is an input of this transaction."),
          ("account", "The account checks", "its controller stands right after it, and it returns at its own index."),
          ("controller", "The controller checks", "everything else. Its type must authenticate every output, token outputs included.")]
for i, (kind, title, line) in enumerate(checks):
    y = 404 + i * 30
    f.rect(30, y, 18, 18, kind, rx=4, sw=1.2)
    f.text(58, y + 14, title, 13, bold=True)
    f.text(214, y + 14, line, 13, limit=716)
f.text(30, 540, "The token knows nothing about accounts, and the account's two scripts know nothing about tokens.", 13, fill=MUTED, limit=900)
figs.append(f)


out.mkdir(parents=True, exist_ok=True)
for f in figs:
    (out / f"{f.name}.svg").write_text(f.render())
    for w in f.warnings:
        print("WARN", w)
print("wrote", [f.name for f in figs])
