"""The figure of kaa-sigscheme-schnorr-masked: what the chain and the
witnesses hold over one spend, how long a key is exposed, and the rules.
Usage: make_masked_schnorr.py <out dir>

The numbers are the ones `cargo test --test measure -- --nocapture`
prints in crates/sigscheme-schnorr-masked. A label states a script's rule
in words, never the script's contents."""
import pathlib, sys
import svg
from svg import Fig, MUTED

svg.KINDS["masked"] = ("#e6f4f5", "#1d7f86")
svg.KINDS["maskedwhite"] = ("#ffffff", "#1d7f86")
svg.KINDS["window"] = ("#fff4d9", "#b97f00")

out = pathlib.Path(sys.argv[1])
SCRIPT = "191"        # tests/measure.rs, script_bytes
PAYMENT = "1,122"     # tests/measure.rs, tx_bytes: the benchmark's reference payment
AMBER = "#8a5d00"
figs = []


def header(f, x, y, label, sub=None):
    f.text(x, y, label.upper(), 12, bold=True, fill=MUTED)
    if sub:
        f.text(x, y + 18, sub, 13, fill=MUTED)


def top_box(f, x, y, w, h, kind, title, lines):
    """A box whose title sits at the top, so that boxes of one row with
    different numbers of lines start level."""
    f.rect(x, y, w, h, kind)
    f.text(x + 14, y + 29, title, 15, bold=True, limit=w - 28)
    for i, line in enumerate(lines):
        f.text(x + 14, y + 50 + i * 19, line, 13, limit=w - 28)


f = Fig("lifecycle", 960, 712, "A masked Schnorr controller over one spend",
        "Top: three boxes. The controller's output holds the commitment to key 1, and key 1 stands on no output. The "
        "witness of spend 1 reveals key 1, carries a signature by key 1 over the whole transaction, and names key 2 only "
        "by its commitment. The controller's successor holds the commitment to key 2, and key 1 opens it no more. Middle: "
        "a timeline of key 1. From the opening until spend 1 is broadcast, the chain holds only its commitment. From "
        "broadcast until spend 1 confirms, key 1 stands in a witness and the controller still holds its commitment: "
        "whoever derives the secret key from key 1 in that window can sign a competing spend that pays itself and installs "
        "a commitment of its own. If spend 1 never confirms, "
        "the window does not close. After spend 1 confirms, key 1 opens nothing. Bottom: the five rules of the script in "
        "words. The key given is the one the commitment was made of. A signature by that key covers the whole "
        "transaction, hash type all. The next commitment differs from the one held. The successor stands at the output "
        "with the controller's own index. The successor keeps the controller's value. The script holds no history, so a "
        "wallet must not install a key that has signed before. The script is " + SCRIPT + " bytes and the benchmark's "
        "reference payment with this controller is " + PAYMENT + " bytes, measured offline.")
header(f, 30, 34, "One spend of a masked Schnorr controller",
       "Each box is what an output holds or what a witness shows.")

Y1, H, W = 76, 128, 266
xs = [30, 347, 664]
top = [("masked", "Controller output", ["holds the commitment to key 1", "key 1 stands on no output", "rule: opened only by key 1 and", "a signature by it"]),
       ("window", "Witness of spend 1", ["reveals key 1", "a signature by key 1 over the", "whole transaction", "names key 2 only by its commitment"]),
       ("masked", "Controller successor", ["holds the commitment to key 2", "key 2 stands on no output", "key 1 opens it no more"])]
for x, (kind, title, lines) in zip(xs, top):
    top_box(f, x, Y1, W, H, kind, title, lines)
for a, b, label in zip(xs, xs[1:], ["spent by", "installs"]):
    f.arrow([(a + W + 2, Y1 + H / 2), (b - 2, Y1 + H / 2)])
    f.text((a + W + b) / 2, Y1 + H / 2 - 9, label, 12, anchor="middle", fill=MUTED)

f.comment("the timeline of key 1")
TY = 250
header(f, 30, TY, "How long key 1 is exposed")
SY, SH = TY + 20, 84
segments = [(30, 300, "plain", "Opening to broadcast", ["the chain holds only the", "commitment to key 1"]),
            (330, 300, "window", "Broadcast to confirmation", ["key 1 stands in a witness, and the", "controller still holds its commitment"]),
            (630, 300, "masked", "After confirmation", ["key 1 opens nothing", "key 2 is masked as key 1 was"])]
for x, w, kind, title, lines in segments:
    f.rect(x, SY, w, SH, kind, rx=0)
    f.text(x + 14, SY + 27, title, 14, bold=True, limit=w - 28)
    for i, line in enumerate(lines):
        f.text(x + 14, SY + 48 + i * 18, line, 13, limit=w - 28)
for x, label in [(30, "opened"), (330, "spend 1 broadcast"), (630, "spend 1 confirms")]:
    f.line([(x, SY + SH), (x, SY + SH + 12)], color=MUTED)
    f.text(x + 4, SY + SH + 26, label, 12, fill=MUTED)
f.text(30, SY + SH + 56, "In the middle window, whoever derives the secret key from key 1 can sign a competing spend that pays itself", 13,
       bold=True, fill=AMBER, limit=900)
f.text(30, SY + SH + 76, "and installs a commitment of its own. If spend 1 never confirms, the window does not close.", 13,
       bold=True, fill=AMBER, limit=900)

f.comment("the rules")
RY = SY + SH + 118
header(f, 30, RY, "The script's rules, in words")
rules = ["The key given is the one the commitment was made of.",
         "A signature by that key covers the whole transaction: hash type all, fixed by the script.",
         "The next commitment differs from the one the controller holds.",
         "The successor stands at the output with the index the controller is spent at.",
         "The successor keeps the controller's value."]
for i, line in enumerate(rules):
    f.badge(41, RY + 26 + i * 26, i + 1)
    f.text(62, RY + 30.5 + i * 26, line, 13, limit=870)

f.comment("notes")
NY = RY + 26 + 5 * 26 + 18
for i, line in enumerate([
        "The script holds no history. It refuses only the commitment it holds now: a wallet must not install a key that has signed before.",
        "The script reads no account. Its signature covers the account, the assets and every output, as it covers everything else.",
        f"The script is {SCRIPT} bytes. The benchmark's reference payment with this controller is {PAYMENT} bytes, measured offline."]):
    f.text(30, NY + i * 22, line, 13, limit=900)
figs.append(f)


out.mkdir(parents=True, exist_ok=True)
for f in figs:
    (out / f"{f.name}.svg").write_text(f.render())
    for w in f.warnings:
        print("WARN", w)
print("wrote", [f.name for f in figs])
