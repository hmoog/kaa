#!/usr/bin/env bash
#
# Reflows the comments of the workspace's Rust and Argent files: joins the lines of each comment
# paragraph into one and wraps it again at the comment width of .rustfmt.toml, then formats with
# ./.github/scripts/fmt.sh. Run it after rewording comments, or to bring comments wrapped by hand to the
# width. Running it twice changes nothing the second time.
#
# An Argent file has the same `//` comments as a Rust file and the same width. No formatter knows
# its code, so only its comments change.
#
# A paragraph ends where Markdown ends one: at a blank comment line. So a line break meant to stay
# needs a blank comment line, or a list. Never joined: fenced code blocks, Markdown headings,
# tables, list items (a list item's indented continuation lines join it), block quotes, link
# definitions, ruler lines (`// -----`), indented or column-aligned lines (two spaces inside a
# line), hard line breaks, and lines of a `//` comment that end like code (`;`, `{`, `}`). Lines
# inside string literals and block comments are never touched.
#
# The script wraps before rustfmt does, because rustfmt carries what it wraps off a line over into
# the next line, across any break. rustfmt then only reflows list items, as it always does.
# Afterwards the script lists the comment lines still wider than the width: table rows, and words
# longer than the width.
#
# Usage:
#   ./.github/scripts/reflow.sh            # reflow the tracked .rs and .ag files of the workspace
#   ./.github/scripts/reflow.sh FILE...    # reflow only these files
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

if [ "$#" -gt 0 ]; then
  files=("$@")
else
  mapfile -t files < <(git ls-files \
    'core/*.rs' 'devkit/*.rs' 'examples/*.rs' 'testing/*.rs' \
    'core/*.ag' 'devkit/*.ag' 'examples/*.ag' 'testing/*.ag')
fi

read -r -d '' REFLOW <<'PY' || true
import re
import sys

COMMENT = re.compile(r"^(\s*)(///(?!/)|//!|//)(.*)$")
FENCE = re.compile(r"^\s*(```|~~~)")
# A line that starts a Markdown block of its own, so it is never joined to the line before.
STARTS_BLOCK = re.compile(r"^(\s*([-*+]|\d+[.)])\s|\||#|>|<|\[[^\]]+\]:)")
# A line that is a block of its own: nothing is joined to it, and it is never wrapped.
OWN_BLOCK = re.compile(r"^(\||#|>|<|\[[^\]]+\]:)")
RULER = re.compile(r"^([-=*_~+/#])\1{2,}$")
LIST_ITEM = re.compile(r"^(([-*+]|\d+[.)])\s+)")
RAW_STRING = re.compile(r"b?r(#*)\"")
ENDS_LIKE_CODE = (";", "{", "}")


def code_starts(text):
    """For each line, whether it starts outside every string literal and block comment."""
    starts, state, i, n = [True], None, 0, len(text)
    while i < n:
        c = text[i]
        if c == "\n":
            starts.append(state is None)
            i += 1
        elif state is None:
            raw = RAW_STRING.match(text, i)
            if text.startswith("//", i):
                end = text.find("\n", i)
                i = n if end < 0 else end
            elif text.startswith("/*", i):
                state, i = ["block", 1], i + 2
            elif raw and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
                state, i = ["raw", '"' + raw.group(1)], raw.end()
            elif c == '"':
                state, i = ["string"], i + 1
            elif c == "'" and i + 1 < n and text[i + 1] == "\\":
                line_end = text.find("\n", i)
                end = text.find("'", i + 3, n if line_end < 0 else line_end)
                i = i + 1 if end < 0 else end + 1
            elif c == "'" and i + 2 < n and text[i + 2] == "'":
                i += 3
            else:
                i += 1
        elif state[0] == "block":
            if text.startswith("/*", i):
                state[1], i = state[1] + 1, i + 2
            elif text.startswith("*/", i):
                state[1], i = state[1] - 1, i + 2
                if state[1] == 0:
                    state = None
            else:
                i += 1
        elif state[0] == "raw":
            if text.startswith(state[1], i):
                state, i = None, i + len(state[1])
            else:
                i += 1
        elif c == "\\":
            # An escape, but not of a line break (a string continued on the next line).
            i += 1 if text.startswith("\n", i + 1) else 2
        elif c == '"':
            state, i = None, i + 1
        else:
            i += 1
    return starts


def comment_lines(text):
    """Yields each line with its comment's indent, prefix and body: None outside comments, and
    a body of None inside fenced code blocks."""
    lines, starts = text.split("\n"), code_starts(text)
    if len(starts) != len(lines):
        raise ValueError("lost track of the lines")
    group, fenced = None, False
    for line, start in zip(lines, starts):
        m = COMMENT.match(line) if start else None
        if not m:
            group, fenced = None, False
            yield line, None
            continue
        indent, prefix, rest = m.groups()
        body = rest[1:] if rest.startswith(" ") else rest
        if (indent, prefix) != group:
            group, fenced = (indent, prefix), False
        fence = bool(FENCE.match(body))
        if fenced or fence:
            fenced ^= fence
            yield line, (indent, prefix, None)
            continue
        yield line, (indent, prefix, body)


def prose(body):
    """Whether a comment line's body is prose, which may join or be joined, and be wrapped."""
    stripped = (body or "").strip()
    return bool(stripped) and not (OWN_BLOCK.match(stripped) or RULER.match(stripped) or "  " in stripped)


def join(text):
    out = []
    # The comment the last line of `out` belongs to, the body of its last original line (None
    # when nothing may join it), and the content indent of the list item its paragraph is (None
    # when it is no list item).
    group, last, item = None, None, None
    for line, comment in comment_lines(text):
        if comment is None or comment[2] is None:
            group, last, item = comment and comment[:2], None, None
            out.append(line)
            continue
        indent, prefix, body = comment
        if (indent, prefix) != group:
            group, last, item = (indent, prefix), None, None
        lead = len(body) - len(body.lstrip(" "))
        stripped = body.strip()
        joins = (
            last is not None
            and prose(body)
            and prose(last)
            and not STARTS_BLOCK.match(body)
            and not last.endswith(("  ", "\\"))
            and (lead == 0 if item is None else lead == item)
            and not (prefix == "//" and (last.rstrip().endswith(ENDS_LIKE_CODE) or stripped.endswith(ENDS_LIKE_CODE)))
        )
        if joins:
            out[-1] = out[-1].rstrip() + " " + stripped
        else:
            out.append(line)
            list_item = LIST_ITEM.match(body.lstrip(" "))
            item = lead + len(list_item.group(1)) if list_item else None
            if lead and item is None:
                # An indented line of its own (code, or a table in a list item): nothing joins it.
                last = None
                continue
        last = body if stripped else None
    return "\n".join(out)


def wrap(text, width):
    out = []
    for line, comment in comment_lines(text):
        body = comment and comment[2]
        if not prose(body) or len(line) <= width:
            out.append(line)
            continue
        indent, prefix, _ = comment
        lead = len(body) - len(body.lstrip(" "))
        list_item = LIST_ITEM.match(body[lead:])
        hang = " " * (lead + (len(list_item.group(1)) if list_item else 0))
        words = body.split()
        current = f"{indent}{prefix} {body[:lead]}{words[0]}"
        for word in words[1:]:
            if len(current) + 1 + len(word) <= width:
                current += " " + word
            else:
                out.append(current)
                current = f"{indent}{prefix} {hang}{word}"
        out.append(current)
    return "\n".join(out)


mode, paths = sys.argv[1], sys.argv[2:]
config = open(".rustfmt.toml", encoding="utf-8").read()
width = int(re.search(r"^comment_width\s*=\s*(\d+)", config, re.M).group(1))
for path in paths:
    with open(path, encoding="utf-8") as f:
        text = f.read()
    if mode == "report":
        for number, line in enumerate(text.split("\n"), 1):
            if len(line) > width and line.lstrip().startswith("//"):
                print(f"{path}:{number}: {len(line)} columns")
        continue
    try:
        new = wrap(join(text), width)
    except ValueError as error:
        print(f"{path}: left as it is, {error}", file=sys.stderr)
        continue
    if new != text:
        with open(path, "w", encoding="utf-8") as f:
            f.write(new)
PY

echo ":: joining and wrapping comment paragraphs"
python3 -c "$REFLOW" reflow "${files[@]}"

echo ":: formatting"
./.github/scripts/fmt.sh

echo ":: comment lines still wider than comment_width"
python3 -c "$REFLOW" report "${files[@]}"

echo ":: done"
