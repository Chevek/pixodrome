#!/usr/bin/bash
# Shows whole entries of modifications.toml, with the comments just above them and the numbers of
# their lines: this file is too long to be read from one end to the other.
#
#   tools/catalogue-entry.sh              the identifier of each one, with its line and its title
#   tools/catalogue-entry.sh ID...        these ones. If an ID is not there, those that look like it
#
# What each field means is at the top of modifications.toml.
set -euo pipefail
cd "$(dirname "$0")/.."
python3 -I - "$@" <<'END'
import re, sys, tomllib
from pathlib import Path

text = Path("modifications.toml").read_text()
lines = text.splitlines()
catalogue = tomllib.loads(text)
known = {entry["id"]: entry for kind in ("modification", "leftover") for entry in catalogue[kind]}
starts = [at for at, line in enumerate(lines) if line in ("[[modification]]", "[[leftover]]")]
places = {}
for start, end in zip(starts, [*starts[1:], len(lines)]):
    # What follows the last field is about the next entry.
    while not lines[end - 1].strip() or lines[end - 1].startswith("#"):
        end -= 1
    name = next(found[1] for line in lines[start:end] if (found := re.match(r'id = "(.+)"$', line)))
    while lines[start - 1].startswith("#"):
        start -= 1
    places[name] = (start, end)
if places.keys() != known.keys():
    sys.exit("modifications.toml is no longer written as this script reads it")

if not sys.argv[1:]:
    for name, (start, _) in places.items():
        print(f"{start + 1:5} {name}: {known[name]['title']}")
code = 0
for asked in sys.argv[1:]:
    if asked in places:
        start, end = places[asked]
        print(*(f"{at + 1:5} {lines[at]}" for at in range(start, end)), "", sep="\n")
        continue
    code = 1
    alike = [name for name in places if asked.lower() in f"{name} {known[name]['title']}".lower()]
    print(f"{asked} is not in the catalogue. These look like it: {', '.join(alike) or 'none'}", file=sys.stderr)
sys.exit(code)
END
