#!/bin/bash
# Prints the SHRINK_PLAN.md metric: product code in src/ (.cpp, .h, .c),
# without */tests/* and the old lexer test harness.
# physical = all lines, code = lines that are not blank and not comment.
set -eu
cd -- "$(dirname -- "$0")/.."
git ls-files src | python3 -I -c '
import re, sys
phys = code = files = 0
for f in sys.stdin.read().split():
    if not re.search(r"\.(cpp|h|c)$", f) or "/tests/" in f or f.endswith("_lexer_test.cpp"):
        continue
    s = open(f, errors="replace").read()
    files += 1
    phys += s.count("\n")
    s = re.sub(r"/\*.*?\*/", lambda m: "\n" * m.group(0).count("\n"), s, flags=re.S)
    code += sum(1 for l in s.split("\n") if re.sub(r"//.*", "", l).strip())
print(f"files={files} physical={phys} code={code}")
'
