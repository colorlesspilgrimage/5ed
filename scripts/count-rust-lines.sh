#!/usr/bin/env bash
# Count product Rust lines under crates/: all .rs files excluding
# */tests/*, tests.rs, and inline #[cfg(test)] modules.
set -euo pipefail
root="${1:-$(cd "$(dirname "$0")/.." && pwd)}"
python3 - "$root" <<'PY'
import os, sys
root = sys.argv[1]
crates_dir = os.path.join(root, "crates")

def strip_cfg_test(src):
    out = []
    i = 0
    n = len(src)
    tag = "#[cfg(test)]"
    while True:
        j = src.find(tag, i)
        if j < 0:
            out.append(src[i:])
            break
        out.append(src[i:j])
        k = j + len(tag)
        while k < n and src[k] in " \t\r\n":
            k += 1
        # Skip the annotated item: through `;` (declaration) or its matching `}`.
        while k < n and src[k] not in "{;":
            k += 1
        if k < n and src[k] == ";":
            k += 1
        else:
            depth = 0
            mode = None  # None, '"', "'", 'line', 'block'
            while k < n:
                c = src[k]
                if mode == "line":
                    if c == "\n":
                        mode = None
                elif mode == "block":
                    if src.startswith("*/", k):
                        mode = None
                        k += 1
                elif mode in ('"', "'"):
                    if c == "\\":
                        k += 1
                    elif c == mode:
                        mode = None
                else:
                    if src.startswith("//", k):
                        mode = "line"
                        k += 1
                    elif src.startswith("/*", k):
                        mode = "block"
                        k += 1
                    elif c == '"':
                        mode = '"'
                    elif c == "'":
                        mode = "'"
                    elif c == "{":
                        depth += 1
                    elif c == "}":
                        depth -= 1
                        if depth == 0:
                            k += 1
                            break
                k += 1
        if k < n and src[k] == "\n":
            k += 1
        i = k
    return "".join(out)

per_crate = {}
total = 0
for crate in sorted(os.listdir(crates_dir)):
    cdir = os.path.join(crates_dir, crate)
    if not os.path.isdir(cdir):
        continue
    lines = 0
    for dirpath, dirnames, filenames in os.walk(cdir):
        # exclude target dirs
        dirnames[:] = [d for d in dirnames if d != "target"]
        rel_parts = os.path.relpath(dirpath, cdir).split(os.sep)
        if "tests" in rel_parts:
            continue
        for fn in filenames:
            if not fn.endswith(".rs") or fn == "tests.rs":
                continue
            p = os.path.join(dirpath, fn)
            with open(p, encoding="utf-8", errors="replace") as f:
                src = f.read()
            src = strip_cfg_test(src)
            lines += len(src.splitlines())
    per_crate[crate] = lines
    total += lines
for k in sorted(per_crate, key=lambda x: -per_crate[x]):
    print(f"{k:16s} {per_crate[k]:6d}")
print(f"{'TOTAL':16s} {total:6d}")
PY
