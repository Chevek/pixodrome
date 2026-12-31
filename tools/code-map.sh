#!/usr/bin/bash
# Shows what each source file and script is for, from its first lines: the detailed map of
# the code, which docs/architecture.md does not copy. Fails if a file does not say it.
#
#   tools/code-map.sh [TEXT]     only the lines with this text, whatever its case
set -euo pipefail
cd "$(dirname "$0")/.."
python3 -I - "${1:-}" <<'END'
import re, subprocess, sys
from pathlib import Path

files = subprocess.check_output(["git", "ls-files", "--cached", "--others", "--exclude-standard",
    "crates/*.rs", "system", "tests/*.sh", "tools", "packaging/*.sh"], text=True).splitlines()
missing = []
for path in map(Path, sorted(files)):
    if not path.is_file() or path.parts[:2] == ("system", "keys"):
        continue
    mark, lines = {".rs": "//!", ".lua": "--"}.get(path.suffix, "#"), path.read_text().splitlines()
    if path.suffix == ".py":
        mark = ""
        lines = [lines[0], *"\n".join(lines).split('"""')[1:2]] if '"""' in "\n".join(lines) else lines
    if path.suffix == ".html":
        mark = ""
        lines = "\n".join(lines).partition("<!--")[2].partition("-->")[0].strip().splitlines() or [""]
    text = []
    for line in lines[lines[0].startswith("#!"):]:
        if "shellcheck" in line and not text:
            continue
        if not line.startswith(mark) or not line[len(mark):].strip():
            break
        text.append(line[len(mark):].strip())
    text = " ".join(text)
    if not text:
        missing.append(str(path))
        continue
    first = re.split(r"(?<=[.:]) (?=[A-Z])", text)[0]
    if sys.argv[1].lower() in f"{path} {text}".lower():
        print(f"{path}: {first}")
for path in missing:
    print(f"{path} does not say what it is for", file=sys.stderr)
sys.exit(bool(missing))
END
