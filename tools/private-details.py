#!/usr/bin/python3 -I
"""Searches for what describes this computer or its user in what this public repository holds.

  tools/private-details.py          the files, and the messages of the commits not on main yet
  tools/private-details.py --text   the standard input

The values are read on this computer each time, and none is written here: its model, its
board, its processor, its name, the home directory and the email of git. Other words to keep
private go in .git/private-words, one on each line, which git never publishes.

Ends with 1 and says where, never what. It sees neither a free description nor which software
is installed: that stays a matter of judgement.
"""

import os
import re
import subprocess
import sys
from pathlib import Path

# What manufacturers and Fedora write when they have nothing to say.
EMPTY = re.compile(
    r"to be filled|default string|system product|not (applicable|specified)|unknown|undefined|virtual|qemu|kvm"
    r"|^fedora$|^localhost",
    re.IGNORECASE,
)


def read(path):
    try:
        return Path(path).read_text(errors="replace").strip()
    except OSError:
        return ""


def git(*arguments):
    return subprocess.run(["git", *arguments], capture_output=True, text=True, errors="replace").stdout


def details():
    dmi = Path("/sys/class/dmi/id")
    processor = re.search(r"^model name\s*:\s*(.+)$", read("/proc/cpuinfo"), re.MULTILINE)
    # As people write it: without the marks, nor the count of cores and what follows.
    ending = r"\((R|TM)\)|\b\w+-Core\b.*|\bCPU\b.*|\bProcessor\b.*|\bw/.*"
    name, home = os.uname().nodename.split(".")[0], str(Path.home())
    email = git("config", "user.email").strip()
    found = [
        ("the model of this computer", read(dmi / "product_name")),
        ("its board", read(dmi / "board_name")),
        ("its processor", re.sub(rf"^(AMD|Intel)\b|{ending}", "", processor[1]) if processor else ""),
        # A plain word, such as "desktop", would be found everywhere.
        ("its name", name if re.search(r"[\d-]", name) else ""),
        ("the home directory", home if home.startswith("/home/") else ""),
        ("an email", "" if "noreply" in email else email),
    ]
    private = Path(git("rev-parse", "--git-common-dir").strip() or ".git", "private-words")
    found += [("a word of .git/private-words", line) for line in read(private).splitlines()]
    for what, value in found:
        if len(value.strip()) >= 5 and not EMPTY.search(value):
            words = r"\s+".join(re.escape(word) for word in value.split())
            yield what, re.compile(rf"(?<!\w){words}(?!\w)", re.IGNORECASE)


def main():
    known = list(details())
    if "--text" in sys.argv:
        text = sys.stdin.read()
        found = [what for what, pattern in known if pattern.search(text)]
        print(", ".join(dict.fromkeys(found)))
        return bool(found)
    if os.environ.get("CI"):
        print("Not the computer of the maintainer: nothing to search")
        return False
    texts = {"a commit message": git("log", "--format=%B", "main..HEAD")}
    for name in git("ls-files", "-z", "--cached", "--others", "--exclude-standard").split("\0"):
        if name:
            texts[name] = read(name)
    found = [f"{name}: {what}" for name, text in texts.items() for what, pattern in known if pattern.search(text)]
    print("\n".join(found) or f"{len(known)} details of this computer, in none of {len(texts)} texts")
    return bool(found)


sys.exit(main())
