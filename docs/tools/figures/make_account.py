"""Figures for kaa-core-account: an account that moves KCC-20 tokens.
Usage: make_account.py <out dir> (core/account/docs/images).
A label states a rule in words, never a script's contents."""
import pathlib, sys
import svg
from svg import Fig, MUTED

svg.KINDS["account"] = ("#eaf2ff", "#2b6cd4")
svg.KINDS["controller"] = ("#fdecef", "#c2385a")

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


# ---------------------------------------------------------------- tokens
f = Fig("tokens", 960, 580, "A transaction of an account that moves KAS and KCC-20 tokens, and which script checks what",
        "Inputs: the account, its controller, a coin and a token output whose owner is the account ID. "
        "Outputs, in any order: the successors of the account and the controller, change, tokens for a payee and token "
        "change back to the account ID. The token's script checks its own amounts and asks for an input of its owner's "
        "covenant, which is the account. The coin asks for the account too, the account for its controller, and the "
        "controller authenticates every output.")
f.rect(30, 22, 900, 362, "frame", rx=10)
f.text(50, 50, "One spend", 13, bold=True, fill=MUTED)
header(f, 50, 82, "Inputs")
header(f, 500, 82, "Outputs, in any order")
ins = [("account", "Account A", "at any input"),
       ("controller", "Controller C", "its witness starts with the reference to the account"),
       ("coin", "Coin, 10 KAS", "at any other input"),
       ("token", "Token input, 500 tokens", "token T, owner = the account ID A")]
outs = [("account", "Account A", "same script and value, bound to the account's input"),
        ("controller", "Controller C", "bound to its input"),
        ("coin", "Change, 9.9 KAS", "to the account's address: a new coin"),
        ("token", "Token output, 120 tokens", "token T, owner = the payee"),
        ("token", "Token output, 380 tokens", "token T, owner = the account ID A")]
for i, (kind, title, line) in enumerate(ins):
    f.box(50, 96 + i * 56, 380, 48, kind, title, [line])
for i, (kind, title, line) in enumerate(outs):
    f.box(500, 96 + i * 56, 410, 48, kind, title, [line])
f.text(50, 344, "A deposit of tokens is an ordinary KCC-20 transfer", 13, fill=MUTED, limit=380)
f.text(50, 362, "to A. It involves neither the account nor its controller.", 13, fill=MUTED, limit=380)

f.comment("who checks what")
checks = [("token", "The token checks", "its own rules: 500 in, 500 out, and that its owner, the account, is an input."),
          ("coin", "The coin checks", "the account is an input of this transaction. Nothing else."),
          ("account", "The account checks", "its controller is an input and receives the reference to it, and it comes back bound to its input."),
          ("controller", "The controller checks", "everything else. It authenticates every output, token outputs included.")]
for i, (kind, title, line) in enumerate(checks):
    y = 404 + i * 30
    f.rect(30, y, 18, 18, kind, rx=4, sw=1.2)
    f.text(58, y + 14, title, 13, bold=True)
    f.text(214, y + 14, line, 13, limit=716)
notes(f, 540, ["Token outputs stand anywhere among the outputs, in the order of their transfer.",
               "The token knows nothing about accounts, and the account's two scripts know nothing about tokens."])
figs.append(f)


out.mkdir(parents=True, exist_ok=True)
for f in figs:
    (out / f"{f.name}.svg").write_text(f.render())
    for w in f.warnings:
        print("WARN", w)
print("wrote", [f.name for f in figs])
