#!/usr/bin/bash
# The map of the decisions follows the code, and defines each parameter: docs/decisions-materiel.md.
set -euo pipefail
cd "$(dirname "$0")/.."
tools/decision-map.py --check
