#!/usr/bin/python3 -I
"""Reads a plan with DaVinci Resolve (pixodrome-cli plan --json), and writes the options that leave
out of it what neither Resolve nor the graphics card needs."""

import json
import sys

plan = json.load(sys.stdin)
if plan["result"] != "plan":
    sys.exit(json.dumps(plan))
retained = {entry["id"]: entry for entry in plan["retained"]}
if "davinci-resolve" not in retained:
    sys.exit(f"DaVinci Resolve is not in the plan: {json.dumps(plan['excluded'])}")
needed, left = set(), ["davinci-resolve"]
while left:
    entry = retained.get(left.pop())
    if entry and entry["id"] not in needed:
        needed.add(entry["id"])
        left += entry["requires"] + entry["requires_any"]
others = [name for name, entry in retained.items() if name not in needed and entry["mode"] != "essential"]
others += [entry["id"] for entry in plan["leftovers"] if entry["to_run"]]
print(*(f"--refuse {name}" for name in others))
print("Pixodrome applies:", *sorted(needed), file=sys.stderr)
