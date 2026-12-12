#!/usr/bin/env sh
# Regenerates crates/wordtrail-cli/data/languages.tsv from Wiktionary's language, etymology-only
# language and family code tables (CC BY-SA 4.0).
set -eu
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
base="https://en.wiktionary.org/w/index.php?action=raw&title="
curl -fsSL -o "$tmp/l.lua" "${base}Module:languages/code_to_canonical_name"
curl -fsSL -o "$tmp/e.lua" "${base}Module:etymology_languages/code_to_canonical_name"
curl -fsSL -o "$tmp/f.lua" "${base}Module:families/code_to_canonical_name"
python3 - "$tmp" crates/wordtrail-cli/data/languages.tsv <<'PY'
import re, sys
tmp, out = sys.argv[1], sys.argv[2]
pat = re.compile(r'\[\s*"((?:[^"\\]|\\.)+)"\s*\]\s*=\s*"((?:[^"\\]|\\.)*)"')
seen, rows = set(), []
for name, kind in (("l", "language"), ("e", "etymology"), ("f", "family")):
    for code, label in pat.findall(open(f"{tmp}/{name}.lua", encoding="utf-8").read()):
        if code not in seen:
            seen.add(code)
            rows.append((code, label.replace('\\"', '"'), kind))
with open(out, "w", encoding="utf-8") as f:
    f.write("# code\tname\tkind — from Wiktionary Module:languages, Module:etymology_languages and "
            "Module:families (code_to_canonical_name), CC BY-SA 4.0. Regenerate with scripts/update-languages.sh\n")
    for r in rows:
        f.write("\t".join(r) + "\n")
print(f"{len(rows)} codes")
PY
