#!/usr/bin/bash
# Tests what can be checked of the documentation, so that it follows the code: the links
# between documents, with their headings, and the paths of files exist; each source file says
# what it is for; docs/architecture.md names every file that Pixodrome writes for itself; the
# head of modifications.toml explains every field in use.
set -euo pipefail
cd "$(dirname "$0")/.."
tools/code-map.sh > /dev/null
echo "ok   each source file says what it is for"

python3 -I - <<'END'
import re, subprocess, sys, unicodedata
from pathlib import Path

files = [Path(f) for f in subprocess.check_output(
    ["git", "ls-files", "--cached", "--others", "--exclude-standard"], text=True).splitlines()]
files = [f for f in files if f.is_file()]
errors = []

def anchors(path):
    """The names that GitHub gives to the headings."""
    seen, code = {}, False
    for line in path.read_text().splitlines():
        if line.startswith("```"):
            code = not code
        heading = None if code else re.match(r"#{1,6} (.*)", line)
        if heading:
            name = re.sub(r"\[([^]]*)\]\([^)]*\)", r"\1", heading[1]).strip().lower()
            name = "".join(c for c in name if c in " -_" or unicodedata.category(c)[0] in "LNM")
            name = name.replace(" ", "-")
            seen[name] = seen.get(name, -1) + 1
            yield name if seen[name] == 0 else f"{name}-{seen[name]}"

roots = "docs documentations crates system tests tools packaging".split()
named = re.compile(rf"(?<![\w./~$-])((?:{'|'.join(roots)})/[\w./-]*)(.?)")
document = re.compile(r"(?<![\w/])((?:docs|documentations)/[\w/-]+\.md)")
for path in files:
    markdown = path.suffix == ".md"
    if not markdown and path.suffix not in {".rs", ".sh", ".toml", ".yml", ".spec", ".py", ".install"} and path.parts[0] not in ("system", "tests"):
        continue
    try:
        lines = path.read_text().splitlines()
    except UnicodeDecodeError:
        continue
    for number, line in enumerate(lines, 1):
        where = f"{path}:{number}"
        for target in document.findall(line):
            if not Path(target).is_file():
                errors.append(f"{where}: no {target}")
        if not markdown:
            continue
        for target in re.findall(r"`([^`]+)`", line):
            # The name of a document alone: beside this one, or the only one with this name.
            if re.fullmatch(r"[\w-]+\.md", target) and target not in {f.name for f in files}:
                errors.append(f"{where}: no {target}")
            for name, then in named.findall(target):
                # A pattern, such as tests/*.sh, is not a path.
                if then not in "*{<…" or not then:
                    name = name.rstrip(".-")
                else:
                    continue
                if not Path(name).exists() and not document.fullmatch(name):
                    errors.append(f"{where}: no {name}")
        for target, anchor in re.findall(r"\]\(([^)#\s]*)(?:#([^)\s]+))?\)", line):
            if re.match(r"[a-z]+:", target):
                continue
            to = path.parent / target if target else path
            if not to.exists():
                errors.append(f"{where}: no {target}")
            elif anchor and to.suffix == ".md" and anchor not in anchors(to):
                errors.append(f"{where}: no heading #{anchor} in {to}")

architecture = "docs/architecture.md"
own = re.compile(r"/(?:run|var/lib|var/log)/pixodrome[\w./-]*\w")
code = [f for f in files if f.parts[0] in ("system", "packaging", "modifications.toml") or f.parts[0] == "crates" and f.parts[2] == "src"]
# The directories say nothing by themselves, nor the names that a variable completes.
alone = {"/run/pixodrome", "/var/lib/pixodrome", "/var/log/pixodrome"}
written = {path for f in code if f.suffix != ".der" for path in own.findall(f.read_text())
    if not path.startswith("/var/log/")} - alone
told = {path for path in own.findall(Path(architecture).read_text()) if not path.startswith("/var/log/")} - alone
errors += [f"{architecture}: does not name {path}, which the code uses" for path in sorted(written - told)]
errors += [f"{architecture}: {path} is not in the code any more" for path in sorted(told - written)]

import tomllib
catalogue = Path("modifications.toml").read_text()
head = "\n".join(line for line in catalogue[:catalogue.index("\n[[")].splitlines() if line.startswith("#"))
entries = tomllib.loads(catalogue)
fields = {field for entry in entries["modification"] + entries["leftover"] for field in entry}
errors += [f"modifications.toml: its head does not explain {field}" for field in sorted(fields)
    if not re.search(rf"(^# |[:;] |  |\"){field}\b", head, re.M)]
listed = re.search(r"# category.*l'une de : ([^#]*(?:#  [^#]*)*)", head)[1]
used = {entry["category"] for entry in entries["modification"] if "category" in entry}
if used != set(re.findall(r"[a-z]+", listed)):
    errors.append(f"modifications.toml: the categories in use are {', '.join(sorted(used))}")
print("\n".join(errors) or "ok   every link and path exists, and the files of Pixodrome are all described")
sys.exit(bool(errors))
END
