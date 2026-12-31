#!/usr/bin/python3 -I
"""Draws what the engine decides about graphics cards, kernels and Secure Boot, from the engine itself.

  tools/decision-map.py                 writes docs/decisions-materiel.md again
  tools/decision-map.py --check         only says whether it still follows the code
  tools/decision-map.py --page DIR      writes the interactive page there, to open in a browser
  tools/decision-map.py --compare FILE  what this other catalogue would change, before any code
  tools/decision-map.py --compare main  what changed since this version of Git, in the code or the catalogue

The answers come from crates/cli/examples/decision-map.rs, which asks the real engine about
thousands of simulated computers. The French words are in tools/decision-map/words.toml: each
detection, modification, reason, warning, script and file must have its definition there.
"""

import argparse
import collections
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import tomllib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DOCUMENT = ROOT / "docs/decisions-materiel.md"
HERE = ROOT / "tools/decision-map"
WORDS = tomllib.loads((HERE / "words.toml").read_text())
CATEGORIES = {"graphics", "kernel", "security"}

DRIVERS = ["nvidia-driver", "nvidia-driver-580xx", "nvidia-signed", "nvidia-signed-580xx"]
KERNELS = ["kernel-cachyos-lto", "kernel-cachyos-gcc", "kernel-cachyos-lts"]
# No key of any kind can be there.
WITHOUT_KEYS = {"bios", "no-secure-boot"}
MOK = ["none", "unknown", "local"]
# What was not simulated on the day of the first measures, to compare with the same computers.
ADDED = [("mok", "local"), ("kernel", "kept"), ("kernel", "unfinished"), ("wish", "cachyos+performance"),
         ("wish", "obs")]
KEYS = ["universal-blue-key", "secure-boot-mok", "akmods-key-removal"]


# --- The answers of the engine -----------------------------------------------------------


def ask(*arguments):
    return Answers(json.loads(run_engine(ROOT, *arguments)))


def run_engine(source, *arguments, **environment):
    command = ["cargo", "run", "--locked", "-q", "--profile", "test", "-p", "pixodrome-cli"]
    command += ["--example", "decision-map", "--", *arguments]
    result = subprocess.run(command, cwd=source, stdout=subprocess.PIPE, env=os.environ | environment)
    if result.returncode:
        sys.exit("The engine did not answer: see above.")
    return result.stdout


def ask_version(commit):
    """The answers of this commit, which never change: they are kept. The files of the project stay
    as they are, and so does what is built from them."""
    kept = ROOT / f"target/decision-map/{commit}.json"
    if not kept.is_file():
        kept.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=kept.parent) as work:
            source, answer = Path(work, "source"), Path(work, "answer")
            source.mkdir()
            archive = subprocess.run(["git", "archive", commit], cwd=ROOT, stdout=subprocess.PIPE, check=True).stdout
            subprocess.run(["tar", "-x", "-C", source], input=archive, check=True)
            if not (source / "crates/cli/examples/decision-map.rs").is_file():
                sys.exit("This version is older than the map: it cannot answer.")
            answer.write_bytes(run_engine(source, CARGO_TARGET_DIR=f"{work}/build"))
            answer.replace(kept)
    return Answers(json.loads(kept.read_bytes()))


class Answers:
    """The plan of each simulated computer, by its values: one for each axis."""

    def __init__(self, data):
        self.data = data
        self.axes = [axis["name"] for axis in data["axes"]]
        self.values = {axis["name"]: axis["values"] for axis in data["axes"]}
        self.plans = [Plan(data["texts"], parts) for parts in data["plans"]]
        self.cases = {self.case(number): self.plans[plan] for number, plan, _ in data["cases"]}

    def case(self, number):
        values = []
        for axis in reversed(self.axes):
            number, index = divmod(number, len(self.values[axis]))
            values.append(self.values[axis][index])
        return tuple(reversed(values))

    def where(self, **wanted):
        """The cases that have these values. An answer that cannot be read is left out, unless asked for."""
        found = {}
        for case, plan in self.cases.items():
            values = dict(zip(self.axes, case))
            if all(value in (wanted[axis] if isinstance(wanted[axis], list) else [wanted[axis]])
                   if axis in wanted else value != "unreadable" for axis, value in values.items()):
                found[case] = plan
        return found


class Plan:
    def __init__(self, texts, parts):
        self.parts = parts
        retained, excluded, self.leftovers, warnings, self.others = ([texts[i] for i in part] for part in parts)
        self.retained = {entry["id"]: entry for entry in retained}
        self.excluded = {entry["id"]: entry for entry in excluded}
        self.warnings = {warning["code"]: warning for warning in warnings}

    def entries(self):
        return self.retained, self.excluded, self.leftovers, self.warnings, self.others

    # Each question of the document: the answer is a name of [answer] in words.toml.

    def driver(self):
        if missing := self.warnings.get("driver-module-missing"):
            return "repair" if missing["repair"] else "repair-on-request"
        for name in DRIVERS:
            if name in self.retained:
                kind = "protected" if "signed" in name else "performance"
                return kind if self.retained[name]["to_run"] else f"{kind}-kept"
        if later := next((name for name in DRIVERS if self.waits(name)), None):
            return "protected-later" if "signed" in later else "performance-later"
        if any(self.excluded[name]["state"] == "done" for name in DRIVERS):
            return "driver-left"
        if any(leftover["id"] == "nvidia-rpmfusion" for leftover in self.leftovers):
            return "rpm-fusion-kept"
        if "nvidia-too-old" in self.warnings:
            return "too-old"
        if "nvidia-free-driver" in self.warnings:
            return "nouveau"
        return self.without_answer() or "none"

    def waits(self, name):
        """Whether it only comes once a key is confirmed on the MOK screen."""
        return any(reason["code"] == "awaiting-local-key" for reason in self.excluded.get(name, {}).get("reasons", []))

    def without_answer(self):
        """An NVIDIA card, perhaps, and nothing proposed for it: something could not be read."""
        for name in DRIVERS:
            reasons = {reason["code"]: reason for reason in self.excluded[name]["reasons"]}
            if "undetermined" in reasons and "not-detected" not in reasons:
                unknown = reasons["undetermined"]["detections"]
                return "unknown-card" if any(name.startswith("gpu-") for name in unknown) else "unknown-firmware"
        return None

    def keys(self):
        return "+".join(k for k in KEYS if k in self.retained and self.retained[k]["to_run"]) or "no-key"

    def kernel(self):
        if "kernel-fedora-default" in self.retained:
            return "back-to-fedora"
        if name := next((name for name in KERNELS if name in self.retained), None):
            return name
        if any(self.waits(name) for name in KERNELS):
            return "cachyos-later"
        if "kernel-kept" in self.warnings:
            return "older-kernel-kept"
        left = any(self.excluded.get(name, {}).get("state") == "done" for name in KERNELS)
        return "kernel-left" if left or any(l["id"] == "other-cachyos-kernel" for l in self.leftovers) else "fedora"

    def entry(self):
        if "eac-boot-entry" in self.retained:
            return "entry"
        return "entry-later" if "eac-entry-later" in self.warnings else "no-entry"

    def camera(self):
        if self.waits("obs-virtual-camera"):
            return "camera-later"
        return "camera" if "obs-virtual-camera" in self.retained else "no-camera"

    def summary(self):
        return (self.driver(), self.keys(), self.kernel(), self.entry())


# --- The exact trees ----------------------------------------------------------------------


def tree(cases, axes, order, question):
    """What to look at, in this order, to know the answer. A value that changes nothing is not
    asked, and those that lead to the same place are together: nothing is lost."""
    answers = {question(plan) for plan in cases.values()}
    if len(answers) == 1:
        return answers.pop()
    for position, axis in enumerate(order):
        index, groups = axes.index(axis), {}
        for case, plan in cases.items():
            groups.setdefault(case[index], {})[case] = plan
        branches = {}
        for value, group in groups.items():
            branch = tree(group, axes, order[position + 1:], question)
            branches.setdefault(json.dumps(branch), (branch, []))[1].append(value)
        if len(branches) > 1:
            return {"axis": axis, "branches": [[values, branch] for branch, values in branches.values()]}
    raise SystemExit(f"{order} is not enough to know the answer: {answers}")


def drawings(answers):
    for drawing in WORDS["drawing"]:
        cases = answers.where(**drawing["where"])
        yield drawing, tree(cases, answers.axes, drawing["order"], getattr(Plan, drawing["question"]))


def names_of(axis, values):
    """The names of these values: a group of them has its own."""
    left, names = set(values), []
    for group in WORDS["axis"][axis].get("groups", []):
        if left >= set(group["values"]):
            left -= set(group["values"])
            names.append(group["name"])
    return "<br>".join(names + [WORDS["axis"][axis]["values"][value] for value in values if value in left])


def answer_of(name):
    return " + ".join(WORDS["answer"][part] for part in name.split("+"))


def graph(node):
    """The nodes, each once, then the arrows: from, value of the axis, to."""
    nodes, arrows, names = [], [], {}

    def visit(node):
        key = json.dumps(node)
        if key not in names:
            names[key] = name = f"n{len(names)}"
            nodes.append((name, node))
            for values, branch in () if isinstance(node, str) else node["branches"]:
                arrows.append((name, values, visit(branch)))
        return names[key]

    visit(node)
    return nodes, arrows


def mermaid(tree):
    nodes, arrows = graph(tree)
    lines = ["flowchart LR"]
    for name, node in nodes:
        lines.append(f'  {name}(["{answer_of(node)}"])' if isinstance(node, str)
                     else f'  {name}{{{{"{WORDS["axis"][node["axis"]]["question"]}"}}}}')
    axis_of = {name: node["axis"] for name, node in nodes if not isinstance(node, str)}
    lines += [f'  {start} -->|"{names_of(axis_of[start], values)}"| {end}' for start, values, end in arrows]
    return "\n".join(["```mermaid", *lines, "```"])


# --- What must have a definition ----------------------------------------------------------


def codes_of(function):
    """The codes that this function of json.rs can write."""
    source = (ROOT / "crates/cli/src/json.rs").read_text()
    body = re.search(rf"\n(?:pub )?fn {function}\(.*?\n}}\n", source, re.S)[0]
    return set(re.findall(r'"code": "([a-z0-9-]+)"', body))


def catalogue():
    return tomllib.loads((ROOT / "modifications.toml").read_text())


def missing_words(answers):
    entries = catalogue()
    source = (ROOT / "crates/engine/src/detections.rs").read_text()
    scripts = {path.name for path in (ROOT / "system").iterdir() if path.is_file()} - {"pixodrome-gnome-extension"}
    expected = {
        "detection": set(re.findall(r'serde\(rename = "([a-z0-9-]+)"\)', source)),
        "modification": {m["id"] for m in entries["modification"] if m.get("category") in CATEGORIES} | {"terra", "ntsync", "obs-studio", "obs-virtual-camera"},
        "field": {field for kind in ("modification", "leftover") for entry in entries[kind] for field in entry},
        "warning": codes_of("warning") | codes_of("older_kernel"),
        "retained": codes_of("retained_reason"),
        "excluded": codes_of("excluded_reason"),
        "state": codes_of("state"),
        "script": scripts,
        "answer": {part for plan in answers.plans for name in (*plan.summary(), plan.camera()) for part in name.split("+")},
    }
    for kind, names in expected.items():
        for name in sorted(names - set(WORDS[kind])):
            yield f"words.toml: [{kind}] does not define {name}"
        for name in sorted(set(WORDS[kind]) - names):
            yield f"words.toml: [{kind}] {name} is not in the code any more"
    # The map leaves the other modifications out: they must be the same on every computer.
    others = {tuple(plan.others) for plan in answers.plans if "driver-module-missing" not in plan.warnings}
    if len(others) > 1:
        yield f"these modifications depend on the hardware too, and the map ignores them: {set.union(*map(set, others)) - set.intersection(*map(set, others))}"
    for life in WORDS["life"]:
        for name in sorted(set(life["scripts"]) - scripts):
            yield f"words.toml: the life {life['name']} names {name}, which is not in system/"
        for name in sorted({name for start, end, _ in life["steps"] for name in (start, end)} ^ set(life["states"])):
            yield f"words.toml: the life {life['name']} does not define, or never reaches, {name}"
    for axis, values in answers.values.items():
        for value in set(values) ^ set(WORDS["axis"].get(axis, {}).get("values", {})):
            yield f"words.toml: [axis.{axis}] and decision-map.rs do not have the same values: {value}"


# --- The document --------------------------------------------------------------------------


def table(rows):
    head, *rows = rows
    lines = ["| " + " | ".join(row) + " |" for row in (head, ["---"] * len(head), *rows)]
    return "\n".join(lines)


def overview(answers):
    """One line for each firmware, one column for each card: a new computer, without any wish."""
    cards = ["amd", "nvidia-current", "nvidia-580"]
    rows = [["Firmware", "Clé MOK", *(WORDS["axis"]["card"]["values"][card] for card in cards)]]
    for firmware in answers.values["firmware"]:
        for mok in MOK:
            cells = []
            for card in cards:
                case = dict(WORDS["usual"], card=card, firmware=firmware, mok=mok)
                plan = answers.cases.get(tuple(case[axis] for axis in answers.axes))
                cells.append(plan and cell(plan))
            if all(cells):
                rows.append([firmware, mok, *cells])
    return table(merged(rows))


def wishes(answers, card):
    # OBS Studio changes nothing here: its camera has its own drawing.
    kinds = [wish for wish in answers.values["wish"] if wish != "obs"]
    rows = [["Firmware", "Clé MOK", *(WORDS["axis"]["wish"]["values"][wish] for wish in kinds)]]
    for firmware in answers.values["firmware"]:
        for mok in MOK:
            cells = []
            for wish in kinds:
                case = dict(WORDS["usual"], card=card, firmware=firmware, mok=mok, wish=wish)
                plan = answers.cases.get(tuple(case[axis] for axis in answers.axes))
                cells.append(cell(plan) if plan else "—")
            if any(text != "—" for text in cells):
                rows.append([firmware, mok, *cells])
    keep = [i for i in range(len(rows[0])) if i < 2 or any(row[i] != "—" for row in rows[1:])]
    return table(merged([[row[i] for i in keep] for row in rows]))


def merged(rows):
    """Lines with the same cells become one."""
    head, *rows = rows
    lines = {}
    for firmware, mok, *cells in rows:
        lines.setdefault(tuple(cells), []).append((firmware, mok))
    result = [head]
    for cells, keys in lines.items():
        by_firmware = {}
        for firmware, mok in keys:
            by_firmware.setdefault(firmware, []).append(mok)
        by_mok = {}
        for firmware, moks in by_firmware.items():
            by_mok.setdefault(names_of("mok", moks), []).append(firmware)
        for moks, firmwares in by_mok.items():
            result.append([names_of("firmware", firmwares), "—" if set(firmwares) <= WITHOUT_KEYS else moks, *cells])
    return result


def cell(plan):
    driver, keys, kernel, entry = plan.summary()
    parts = [answer_of(name) for name in (driver, kernel, entry) if name != "none"]
    if keys != "no-key":
        parts.insert(1, answer_of(keys))
    return "<br>".join(parts)


def measures(answers):
    """How many different lists of modifications each kind of card can get."""
    rows = [[WORDS["note"]["card"], WORDS["note"]["lists"], WORDS["note"]["warnings"]]]
    for card in ("amd", "intel-opencl", "nvidia-580", "nvidia-current"):
        plans = answers.where(card=card).values()
        lists = {tuple(plan.retained) for plan in plans}
        warnings = {tuple(plan.warnings) for plan in plans}
        rows.append([WORDS["axis"]["card"]["values"][card], str(len(lists)), str(len(warnings))])
    return table(rows)


def progress(answers):
    """The two measures of the simplification (ticket 135), before, as it was simulated, and now."""
    steps = {m["id"] for m in catalogue()["modification"] if "role" in m}
    known = [(dict(zip(answers.axes, case)), plan) for case, plan in answers.cases.items()]
    then = [(case, plan) for case, plan in known if not any(case[axis] == value for axis, value in ADDED)]
    is_new = {"driver": "none", "kernel": "fedora", "wish": "nothing"}
    decisions = {
        tuple(name for name, entry in plan.retained.items() if name in steps and entry["to_run"])
        for case, plan in then
        if all(case[axis] == value for axis, value in is_new.items()) and "personal-key" not in case["firmware"]
    }
    counts = [len(decisions), *(len({tuple(plan.warnings) for _, plan in cases}) for cases in (then, known))]
    rows = [[*row, str(count)] for row, count in zip(WORDS["progress"]["rows"], counts)]
    return table([WORDS["progress"]["head"], *rows])


def document(answers):
    text = (HERE / "document.md.in").read_text()
    drawn = {drawing["name"]: mermaid(node) for drawing, node in drawings(answers)}
    parts = {
        "overview": lambda: overview(answers),
        "measures": lambda: measures(answers),
        "progress": lambda: progress(answers),
        "wishes-nvidia": lambda: wishes(answers, "nvidia-current"),
        "wishes-amd": lambda: wishes(answers, "amd"),
        "cases": lambda: spaced(len(answers.cases)),
        "computers": lambda: spaced(len({case[:-1] for case in answers.cases})),
        "plans": lambda: spaced(len(set(answers.cases.values()))),
        "fingerprint": lambda: fingerprint(answers),
        **{f"drawing-{name}": lambda text=text: text for name, text in drawn.items()},
        **{f"words-{kind}": lambda kind=kind: words_table(kind) for kind in WORDS["table"]},
        **{f"life-{life['name']}": lambda life=life: life_mermaid(life) for life in WORDS["life"]},
    }
    return re.sub(r"\{\{([a-z0-9-]+)\}\}", lambda match: parts[match[1]](), text)


def spaced(number):
    return f"{number:,}".replace(",", " ")


def fingerprint(answers):
    """Changes with any plan, even one that no drawing shows: somebody then reads the words again."""
    text = json.dumps([answers.data["texts"], answers.data["plans"], answers.data["cases"]])
    return hashlib.sha256(text.encode()).hexdigest()[:12]


def words_table(kind):
    shape = WORDS["table"][kind]
    rows = [shape["head"]]
    for name, entry in WORDS[kind].items():
        entry = entry if isinstance(entry, dict) else {"text": entry}
        rows.append([f"`{name}`", *(entry.get(field, "") for field in shape["fields"])])
    return table(rows)


def life_mermaid(life):
    lines = ["flowchart TD"]
    for name, state in life["states"].items():
        left, right = ("([", "])") if state.get("kind") == "end" else ("[", "]")
        lines.append(f'  {name}{left}"{state["text"]}"{right}')
    for start, end, label in life["steps"]:
        lines.append(f'  {start} -->|"{label}"| {end}' if label else f"  {start} --> {end}")
    return "\n".join(["```mermaid", *lines, "```"])


# --- The page and the comparison ----------------------------------------------------------


def page(answers, directory):
    directory.mkdir(parents=True, exist_ok=True)
    drawn = [{"name": drawing["name"], "title": drawing["title"], "where": drawing["where"], "tree": node,
              "svg": tree_svg(node), "nodes": {json.dumps(node, ensure_ascii=False): name for name, node in graph(node)[0]}}
             for drawing, node in drawings(answers)]
    lives = [{"title": life["title"], "scripts": life["scripts"], "svg": life_svg(life)} for life in WORDS["life"]]
    # Without the answers that cannot be read, which are half of the file.
    plans, cases = {}, {}
    for case, plan in answers.where().items():
        number = 0
        for axis, value in zip(answers.axes, case):
            number = number * len(answers.values[axis]) + answers.values[axis].index(value)
        cases[number] = plans.setdefault(plan, len(plans))
    data = {
        "commit": git("rev-parse", "--short", "HEAD"),
        "axes": answers.data["axes"],
        "cases": [number for pair in cases.items() for number in pair],
        "plans": [[*plan.parts[:4], plan.summary()] for plan in plans],
        "texts": answers.data["texts"],
        "words": {kind: content for kind, content in WORDS.items() if kind not in ("drawing", "life")},
        "drawings": drawn,
        "lives": lives,
    }
    text = json.dumps(data, ensure_ascii=False, separators=(",", ":"))
    (directory / "decisions.js").write_text(f"const DATA = {text};\n")
    (directory / "index.html").write_text((HERE / "page.html").read_text())


def git(*arguments):
    return subprocess.run(["git", *arguments], cwd=ROOT, capture_output=True, text=True).stdout.strip()


# Graphviz draws the page: the document does without it.
STYLE = """bgcolor=transparent; nodesep=0.3; ranksep=0.5;
node [shape=box, style=rounded, fontname="Figtree,Helvetica", fontsize=13, margin="0.17,0.1"];
edge [fontname="Figtree,Helvetica", fontsize=12, arrowsize=0.7];"""


def svg(direction, lines):
    source = "\n".join([f"digraph {{ rankdir={direction}; {STYLE}", *lines, "}"])
    drawn = subprocess.run(["dot", "-Tsvg"], input=source, check=True, text=True, stdout=subprocess.PIPE).stdout
    drawn = re.sub(r"<!--.*?-->\n?|<title>.*?</title>\n?", "", drawn[drawn.index("<svg"):], flags=re.S)
    return re.sub(r'<svg width="(\d+)pt" height="\d+pt"', r'<svg data-width="\1"', drawn)


def kind_of(answer):
    """What color says of an answer: something is lost, the user must choose, or all is well."""
    return next((kind for kind, names in WORDS["color"].items() if answer in names), "answer")


def label(text, width, around=""):
    lines = "\\n".join(wrapped(part, width) for part in text.split("<br>")).split("\\n")
    return '"' + "\\n".join(around + line + around for line in lines).replace('"', "'") + '"'


def tree_svg(tree):
    nodes, arrows = graph(tree)
    axis_of = {name: node["axis"] for name, node in nodes if not isinstance(node, str)}
    lines = [f'{name} [class="{name} question", label={label(WORDS["axis"][node["axis"]]["question"], 22)}];'
             if name in axis_of else f'{name} [class="{name} {kind_of(node)}", label={label(answer_of(node), 22)}];'
             for name, node in nodes]
    lines += [f'{start} -> {end} [class="{start}-{end}", label={label(names_of(axis_of[start], values), 24)}];'
              for start, values, end in arrows]
    return svg("LR", lines)


def life_svg(life):
    lines = [f'{name} [class="{state.get("kind", "step")}", label={label(state["text"], 26)}];'
             for name, state in life["states"].items()]
    lines += [f'{start} -> {end} [label={label(text, 24, "  ")}];' for start, end, text in life["steps"]]
    return svg("TB", lines)


def wrapped(text, width):
    """Never a line that starts with a colon or a question mark."""
    lines = [""]
    for word in re.sub(r" ([:;?!»])", "\u00a0\\1", text).replace("« ", "«\u00a0").strip().split(" "):
        if lines[-1] and len(lines[-1]) + len(word) >= width:
            lines.append("")
        lines[-1] = f"{lines[-1]} {word}".strip()
    return "\\n".join(lines)


# The changes that touch the most situations.
SHOWN = 20


def compare(other):
    if Path(other).is_file():
        sides = ("these files", ask), (other, lambda: ask(str(Path(other).resolve())))
    elif commit := git("rev-parse", "--verify", "--quiet", f"{other}^{{commit}}"):
        sides = (f"{other} ({commit[:7]})", lambda: ask_version(commit)), ("these files", ask)
    else:
        sys.exit(f"{other} is neither a catalogue nor a version of Git.")
    with ThreadPoolExecutor() as pool:
        old, new = pool.map(lambda side: side[1](), sides)
    for (name, _), answers in zip(sides, (old, new)):
        plans = set(answers.cases.values())
        lists = {tuple(plan.retained) for plan in plans}
        warnings = {tuple(plan.warnings) for plan in plans}
        print(f"{name}: {len(answers.cases)} situations, {len(lists)} lists of modifications, {len(warnings)} sets of warnings")
    if old.axes != new.axes:
        sys.exit(f"They do not simulate the same computers: {', '.join(old.axes)}, then {', '.join(new.axes)}.")
    if gone := len(old.cases.keys() - new.cases.keys()):
        print(f"{gone} situations are not simulated any more")
    if added := len(new.cases.keys() - old.cases.keys()):
        print(f"{added} situations were not simulated before")
    ways = collections.defaultdict(list)
    both = [case for case in old.cases if case in new.cases]
    for case in both:
        if changes := differences(old.cases[case], new.cases[case]):
            ways[tuple(changes)].append(case)
    print(f"{sum(map(len, ways.values()))} situations get another plan. Different changes: {len(ways)}")
    ordered = sorted(ways.items(), key=lambda way: -len(way[1]))
    if ordered[SHOWN:]:
        names = collections.Counter()
        for changes, cases in ordered:
            names.update({name: len(cases) for name in changes})
        print("\n".join(f"  {name}: {times}" for name, times in names.most_common()))
    for changes, cases in ordered[:SHOWN]:
        print(f"\n{len(cases)} situations")
        for name in changes:
            print(f"  {name}")
        for index, axis in enumerate(new.axes):
            values = {case[index] for case in cases}
            if values != {case[index] for case in both}:
                print(f"    only with {axis}: {', '.join(value for value in new.values[axis] if value in values)}")
        print("    for example", " ".join(cases[0]))
        before, after = old.cases[cases[0]], new.cases[cases[0]]
        if before.summary() != after.summary():
            print("     ", " ".join(before.summary()), "->", " ".join(after.summary()))
        for name, fields in differences(before, after).items():
            for field, values in fields.items():
                print(f"      {name.split()[-1]}, {field}:", " -> ".join(json.dumps(value) for value in values))
    if ordered[SHOWN:]:
        print(f"\n{len(ordered) - SHOWN} other changes, with fewer situations, are not shown")


def differences(old, new):
    """What another plan adds (+), leaves out (-) or tells otherwise (~), with the old and the new value
    of each field that differs."""
    if old.entries() == new.entries():
        return {}
    old_parts, new_parts = parts_of(old), parts_of(new)
    found = {}
    for name in sorted({*old_parts, *new_parts}):
        before, after = old_parts.get(name), new_parts.get(name)
        if before is None or after is None:
            found[f"{'+' if before is None else '-'} {name}"] = {}
        elif before != after:
            fields = [field for field in {**before, **after} if before.get(field) != after.get(field)]
            found[f"~ {name}"] = {field: (before.get(field), after.get(field)) for field in fields}
    return found or {"~ the order": {}}


def parts_of(plan):
    parts = {name: {} for name in plan.others} | plan.retained
    parts |= {f"excluded {name}": entry for name, entry in plan.excluded.items()}
    parts |= {f"leftover {entry['id']}": entry for entry in plan.leftovers}
    return parts | {f"warning {code}": entry for code, entry in plan.warnings.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--page", type=Path)
    parser.add_argument("--compare")
    options = parser.parse_args()
    if options.compare:
        return compare(options.compare)
    answers = ask()
    errors = list(missing_words(answers))
    if errors:
        sys.exit("\n".join(errors))
    if options.page:
        return page(answers, options.page)
    text = document(answers)
    if options.check:
        if not DOCUMENT.is_file() or DOCUMENT.read_text() != text:
            sys.exit(f"{DOCUMENT.relative_to(ROOT)} does not follow the code any more: run tools/decision-map.py, "
                     "read what changed (--compare main), then the words about it in tools/decision-map/")
        return print("ok   the map of the decisions follows the code")
    DOCUMENT.write_text(text)


main()
