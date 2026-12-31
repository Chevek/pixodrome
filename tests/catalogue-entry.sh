#!/usr/bin/bash
# Tests tools/catalogue-entry.sh on the real catalogue: each entry is shown whole, and alone.
set -euo pipefail
cd "$(dirname "$0")/.."
python3 -I - <<'END'
import re, subprocess, sys, tomllib

def shown(*asked):
    return subprocess.run(["tools/catalogue-entry.sh", *asked], capture_output=True, text=True)

catalogue = tomllib.load(open("modifications.toml", "rb"))
entries = [(kind, entry) for kind in ("modification", "leftover") for entry in catalogue[kind]]
names = [entry["id"] for _, entry in entries]
file = open("modifications.toml").read().splitlines()
together = shown(*names).stdout.splitlines()
numbered = [re.match(r" *(\d+) (.*)", line) for line in together if line]
if wrong := [found[1] for found in numbered if file[int(found[1]) - 1] != found[2]]:
    sys.exit(f"FAIL these numbers are not those of the file: {wrong[:5]}")
print("ok   each line has its number")
if tomllib.loads("\n".join(found[2] for found in numbered)) != {
    kind: [entry for of, entry in entries if of == kind] for kind in ("modification", "leftover")
}:
    sys.exit("FAIL together, the entries are not the catalogue")
print("ok   nothing is missing from the entries")
if (kind := tomllib.loads(re.sub(r"(?m)^ *\d+ ", "", shown("rocm").stdout))).keys() != {"modification"} or [
    entry["id"] for entry in kind["modification"]
] != ["rocm"]:
    sys.exit("FAIL another entry comes with the one that was asked")
print("ok   one entry comes alone")
if len(shown().stdout.splitlines()) != len(names):
    sys.exit("FAIL the list does not have every entry")
print("ok   the list has every entry")
unknown = shown("resolve")
if unknown.returncode != 1 or "davinci-resolve" not in unknown.stderr:
    sys.exit(f"FAIL an unknown identifier: {unknown}")
print("ok   an unknown identifier gives those that look like it")
END
