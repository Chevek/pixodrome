#!/usr/bin/bash
# The map of the decisions follows the code, and defines each parameter: docs/decisions-materiel.md.
set -euo pipefail
cd "$(dirname "$0")/.."
tools/decision-map.py --check

# The comparison, in another repository, with a fake engine that answers for two computers: the older
# version from the files of its commit, and this one from the files as they are.
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
fail() { echo "FAIL $1"; exit 1; }
mkdir -p "$work/bin" "$work/project/crates/cli/examples"
cp -r tools "$work/project/"
cat > "$work/bin/cargo" <<'E'
#!/usr/bin/bash
[[ $PWD == */target/decision-map/* ]] && echo asked >> "$ASKED"
last="${*: -1}"
[[ -f $last ]] || last=crates/cli/examples/decision-map.rs
cat "$last"
E
chmod +x "$work/bin/cargo"
export ASKED="$work/asked"
# The kernel of the second computer: its list, its state, and a warning about it.
answers() {
    jq -n --arg list "$1" --arg state "$2" --argjson warnings "$3" '
        {id: "kernel-cachyos-lto", state: $state, to_run: true, reasons: []} as $kernel
        | ["nvidia-driver", "nvidia-driver-580xx", "nvidia-signed", "nvidia-signed-580xx"]
        | map({id: ., state: null, reasons: []}) as $drivers
        | {axes: [{name: "card", values: ["amd", "nvidia-current"]}], cases: [[0, 0, []], [1, 1, []]],
           texts: ($drivers + [$kernel, {code: "unsigned-kernels"}]),
           plans: [[[], [0, 1, 2, 3], [], [], []],
                   [(if $list == "retained" then [4] else [] end),
                    (if $list == "retained" then [0, 1, 2, 3] else [0, 1, 2, 3, 4] end), [], $warnings, []]]}'
}
project="$work/project" engine="$work/project/crates/cli/examples/decision-map.rs"
git="git -C $project -c user.name=test -c user.email=test@example.org"
compare() { PATH="$work/bin:$PATH" "$project/tools/decision-map.py" --compare "$1"; }
answers retained to-do '[]' > "$engine"
$git init -q -b main
$git add -A
$git commit -q -m first
grep -q "^0 situations get another plan" <<< "$(compare main)" || fail "the same code gives other plans"
answers excluded to-do '[5]' > "$engine"
told="$(compare main)"
for line in "1 situations" "  + excluded kernel-cachyos-lto" "  - kernel-cachyos-lto" "  + warning unsigned-kernels" \
    "    only with card: nvidia-current" "    for example nvidia-current" "      none no-key kernel-cachyos-lto no-entry -> none no-key fedora no-entry"; do
    grep -qxF -- "$line" <<< "$told" || fail "the comparison does not say '$line': $told"
done
answers retained "done" '[]' > "$engine"
told="$(compare main)"
grep -qxF '      kernel-cachyos-lto, state: "to-do" -> "done"' <<< "$told" || fail "the new value of a field is not told: $told"
[[ $(wc -l < "$ASKED") == 1 ]] || fail "an older version is asked again, although it always answers the same"
[[ $(ls "$project/target/decision-map") == "$($git rev-parse main).json" ]] || fail "the comparison leaves more than the answers"
echo "ok   the comparison with a version of Git tells which plans change, and where"
# From these files to the catalogue, which is not decided yet.
answers excluded "done" '[]' > "$work/catalogue"
grep -qxF "  - kernel-cachyos-lto" <<< "$(compare "$work/catalogue")" || fail "a catalogue is compared the other way round"
echo "ok   another catalogue is compared too"
if compare nothing 2> /dev/null; then fail "what does not exist is compared"; fi
echo "ok   what does not exist is refused"
