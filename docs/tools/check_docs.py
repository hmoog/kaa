#!/usr/bin/env python3
"""Check the Markdown files of a repository.

1. Every relative link resolves to a file, and an anchor to a heading.
2. Every backticked snake_case name is either a test function in tests/,
   or is printed so that a reader can confirm it is not meant as one.

Usage: check_docs.py <repository root>
"""
import os
import re
import subprocess
import sys

root = os.path.abspath(sys.argv[1])
files = subprocess.run(["git", "-C", root, "ls-files", "-co", "--exclude-standard", "*.md"], capture_output=True, text=True, check=True).stdout.split()
# A file deleted from the working tree but not yet from the index is skipped.
files = sorted({f for f in files if os.path.exists(os.path.join(root, f))})

LINK = re.compile(r"!?\[(?:[^\]\[]|\[[^\]]*\])*\]\(([^)\s]+)\)")
HEADING = re.compile(r"^(#{1,6})\s+(.*?)\s*$")


def slug(title: str) -> str:
    title = re.sub(r"`", "", title)
    title = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", title)
    title = title.strip().lower()
    title = re.sub(r"[^\w\- ]", "", title)
    return title.replace(" ", "-")


def anchors(path: str) -> set:
    found, counts, fenced = set(), {}, False
    with open(path, encoding="utf-8") as handle:
        for line in handle:
            if line.lstrip().startswith("```"):
                fenced = not fenced
                continue
            if fenced:
                continue
            match = HEADING.match(line)
            if match:
                base = slug(match.group(2))
                n = counts.get(base, 0)
                counts[base] = n + 1
                found.add(base if n == 0 else f"{base}-{n}")
    return found


def strip_fences(text: str) -> str:
    out, fenced = [], False
    for line in text.splitlines():
        if line.lstrip().startswith("```"):
            fenced = not fenced
            out.append("")
            continue
        out.append("" if fenced else line)
    return "\n".join(out)


import glob
tests, test_count = set(), 0
tests_dirs = [d for folder in ("core/*", "devkit/*", "examples/*/*", "examples/*/*/*", "testing") for d in glob.glob(os.path.join(root, folder, "tests"))]
for tests_dir in sorted(tests_dirs):
    for name in sorted(os.listdir(tests_dir)):
        if name.endswith(".rs"):
            with open(os.path.join(tests_dir, name), encoding="utf-8") as handle:
                text = handle.read()
            for match in re.finditer(r"#\[test\]\s*(?:#\[[^\]]*\]\s*)*fn\s+([a-z0-9_]+)\s*\(", text):
                tests.add(match.group(1))
                test_count += 1

bad_links, outside, links, cited, others = [], [], 0, {}, {}
for rel in files:
    path = os.path.join(root, rel)
    with open(path, encoding="utf-8") as handle:
        raw = handle.read()
    text = strip_fences(raw)
    for number, line in enumerate(text.splitlines(), 1):
        for match in LINK.finditer(line):
            target = match.group(1)
            if re.match(r"^[a-z]+:", target):
                continue
            links += 1
            file_part, _, anchor = target.partition("#")
            dest = path if not file_part else os.path.normpath(os.path.join(os.path.dirname(path), file_part))
            if not os.path.exists(dest):
                bad_links.append(f"{rel}:{number}: {target} (no such file)")
                continue
            if not dest.startswith(root + os.sep) and dest != root:
                tracked = None
                top = subprocess.run(["git", "-C", os.path.dirname(dest), "rev-parse", "--show-toplevel"], capture_output=True, text=True)
                if top.returncode == 0:
                    inside = os.path.relpath(dest, top.stdout.strip())
                    tracked = subprocess.run(["git", "-C", top.stdout.strip(), "ls-files", "--error-unmatch", inside], capture_output=True).returncode == 0
                outside.append((rel, number, target, tracked))
            if anchor:
                if not dest.endswith(".md") or anchor not in anchors(dest):
                    bad_links.append(f"{rel}:{number}: {target} (no such heading)")
        for match in re.finditer(r"`([^`]+)`", line):
            token = match.group(1)
            if not re.fullmatch(r"[a-z][a-z0-9]*(?:_[a-z0-9]+)+", token):
                continue
            (cited if token in tests else others).setdefault(token, []).append(f"{rel}:{number}")

print(f"{len(files)} Markdown files, {links} relative links, {test_count} tests under {len(tests)} distinct names in the workspace")
print(f"broken links: {len(bad_links)}")
for item in bad_links:
    print("  " + item)
print(f"distinct test names cited: {len(cited)} (all exist)")
never = sorted(tests - set(cited))
print(f"tests never cited in a document: {len(never)}")
for name in never:
    print("  " + name)
print(f"backticked snake_case names that are no test: {len(others)}")
for name in sorted(others):
    print(f"  {name}  ({', '.join(others[name][:3])}{' ...' if len(others[name]) > 3 else ''})")
print("links that leave the repository:")
seen = {}
for rel, number, target, tracked in outside:
    key = os.path.normpath(os.path.join(os.path.dirname(rel), target.partition('#')[0]))
    seen.setdefault((key, tracked), []).append(f"{rel}:{number}")
for (key, tracked), places in sorted(seen.items(), key=lambda item: item[0][0]):
    state = {True: "tracked", False: "NOT TRACKED in its repository", None: "not in a git repository"}[tracked]
    print(f"  {key}  [{state}]  x{len(places)}")
sys.exit(1 if bad_links else 0)
