#!/usr/bin/python3 -I
"""Claude Code asks this before each command of its Bash tool (.claude/settings.json).

Refuses what this project never does on this computer, and submits to the maintainer what
goes to other projects. Each rule says what to do instead. Tests: tests/agent-hooks.sh.

It guards against a mistake, not against a will: a script in a file is not read. What runs
in a container, in a machine or in a text (quotes, heredoc) is not judged.
"""

import json
import re
import subprocess
import sys
from pathlib import Path
from typing import NamedTuple

OURS = "chevek/pixodrome"
PROJECT = Path(__file__).resolve().parents[2]


class Decision(Exception):
    def __init__(self, decision, reason):
        super().__init__(reason)
        self.decision, self.reason = decision, reason


def refuse(reason):
    raise Decision("deny", reason)


# --- Reading the shell -------------------------------------------------------------------

SEPARATORS = set(";&|()\n")
KEYWORDS = {"do", "then", "else", "elif", "if", "while", "until", "!", "{", "}", "time"}
ASSIGNMENT = re.compile(r"[A-Za-z_]\w*\+?=")
HEREDOC = re.compile(r"<<(-?)[ \t]*['\"\\]?([\w.-]+)['\"]?")
# The commands that run another, and their options that take a value.
WRAPPERS = {
    "timeout": {"-k", "-s", "--kill-after", "--signal"},
    "env": {"-u", "-C", "--unset", "--chdir"},
    "nice": {"-n"},
    "ionice": {"-c", "-n"},
    "nohup": set(),
    "setsid": set(),
    "exec": {"-a"},
    "command": set(),
    "stdbuf": {"-i", "-o", "-e"},
    "xargs": {"-n", "-P", "-I", "-L", "-s", "-d", "-a", "-E"},
}


def end_of_substitution(text, start):
    """The index after the ")" that closes the "$(" whose content starts here."""
    depth, i, heredocs = 1, start, []
    while i < len(text):
        c = text[i]
        if heredoc := HEREDOC.match(text, i):
            heredocs.append((heredoc[2], bool(heredoc[1])))
            i = heredoc.end()
            continue
        if c == "\n" and heredocs:
            i, heredocs = after_heredocs(text, i + 1, heredocs), []
            continue
        if c == "#" and text[i - 1].isspace():
            i = (text + "\n").index("\n", i)
            continue
        if c == "\\":
            i += 1
        elif c == "'":
            i = text.index("'", i + 1)
        elif c == '"':
            i = end_of_quotes(text, i + 1) - 1
        elif c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    raise ValueError("not closed")


def end_of_quotes(text, start):
    i = start
    while i < len(text):
        if text[i] == "\\":
            i += 1
        elif text[i] == '"':
            return i + 1
        elif text.startswith("$(", i):
            i = end_of_substitution(text, i + 2) - 1
        i += 1
    raise ValueError("not closed")


def substitutions(text):
    """The commands of each $(...) and `...` of a word."""
    found, i = [], 0
    while i < len(text):
        if text[i] == "\\":
            i += 1
        elif text.startswith("$((", i):
            i = end_of_substitution(text, i + 2) - 1
        elif text.startswith("$(", i):
            end = end_of_substitution(text, i + 2)
            found += commands(text[i + 2 : end - 1])
            i = end - 1
        elif text[i] == "`":
            end = text.index("`", i + 1)
            found += commands(text[i + 1 : end])
            i = end
        i += 1
    return found


def after_heredocs(text, i, heredocs):
    for mark, tabs in heredocs:
        while i < len(text):
            line = text[i:].partition("\n")[0]
            i += len(line) + 1
            if (line.lstrip("\t") if tabs else line) == mark:
                break
    return i


def commands(text):
    """The simple commands of a script, each a list of words without their quotes."""
    found, words, word, heredocs = [], [], None, []
    i = 0
    while i < len(text):
        c, piece, end = text[i], None, i + 1
        if c == "\\":
            end = i + 2
            piece = None if text[i + 1 : end] == "\n" else text[i + 1 : end]
        elif c == "'":
            end = text.index("'", i + 1)
            while (word or "").endswith("$") and text[end - 1] == "\\":  # $'it\'s'
                end = text.index("'", end + 1)
            piece = text[i + 1 : end]
            end += 1
        elif c == '"':
            end = end_of_quotes(text, i + 1)
            piece = text[i + 1 : end - 1]
            found += substitutions(piece)
        elif c == "`" or text.startswith("$(", i):
            end = text.index("`", i + 1) + 1 if c == "`" else end_of_substitution(text, i + 2)
            piece = text[i:end]
            found += substitutions(piece)
        elif text.startswith("${", i):
            end = text.index("}", i) + 1
            piece = text[i:end]
        elif text.startswith("((", i) and word is None:  # arithmetic, where << is no heredoc
            end = text.index("))", i) + 2
        elif text.startswith("<<<", i):
            piece, end = "<<<", i + 3
        elif heredoc := HEREDOC.match(text, i):
            heredocs.append((heredoc[2], bool(heredoc[1])))
            end = heredoc.end()
        elif c == "#" and word is None:
            end = text.find("\n", i)
            end = len(text) if end < 0 else end
        elif c == "&" and (text[i + 1 : i + 2] == ">" or text[i - 1 : i] in {">", "<"}):
            piece = c
        elif c in SEPARATORS or c.isspace():
            if word is not None:
                words.append(word)
            word = None
            if c in SEPARATORS and words:
                found.append(words)
                words = []
            if c == "\n" and heredocs:
                end = after_heredocs(text, end, heredocs)
                heredocs = []
        else:
            piece = c
        if piece is not None:
            word = (word or "") + piece
        i = end
    if word is not None:
        words.append(word)
    return [*found, words] if words else found


def name_of(word):
    return word.rsplit("/", 1)[-1]


def without_redirections(words):
    kept, skip = [], False
    for word in words:
        if skip:
            skip = False
        elif re.fullmatch(r"(\d*|&)(>>?|<<?<?|>\||<>)", word):
            skip = True
        elif not re.match(r"(\d*|&)[<>]", word):
            kept.append(word)
    return kept


class Command(NamedTuple):
    words: list
    by_xargs: bool  # xargs completes the words
    has_input: bool  # "<" gives it something to read, even nothing


def simple(words):
    """What really runs: without the keywords, the variables and the commands that run another.
    "bash -c" gives several."""
    has_input = any(re.match(r"0?<", word) for word in words)
    words = without_redirections(words)
    by_xargs = False
    while words:
        first = name_of(words[0])
        if words[0] in KEYWORDS or ASSIGNMENT.match(words[0]):
            words.pop(0)
        elif first in WRAPPERS:
            if first == "command" and words[1:2] in (["-v"], ["-V"]):
                return []
            by_xargs = by_xargs or first == "xargs"
            words.pop(0)
            while words and words[0].startswith("-"):
                del words[: 2 if words[0] in WRAPPERS[first] else 1]
            if first == "timeout" and words:
                words.pop(0)
        elif first == "eval":
            return each(" ".join(words[1:]))
        elif first in {"bash", "sh"}:
            words.pop(0)
            while words and words[0].startswith("-"):
                option = words.pop(0)
                if option.startswith("--"):
                    continue
                if "n" in option:
                    return []
                if "c" in option:
                    return each(words[0]) if words else []
                if option.endswith("o"):
                    del words[:1]
        else:
            return [Command(words, by_xargs, has_input)]
    return []


def each(text):
    return [command for words in commands(text) for command in simple(words)]


# --- The rules ---------------------------------------------------------------------------


def has_flag(words, letter, long):
    return any(w == long or re.fullmatch(rf"-[a-zA-Z]*{letter}[a-zA-Z]*", w) for w in words)


def comes_from_pgrep(word, text):
    if "pgrep" in word:
        return True
    names = "|".join(re.findall(r"\$\{?(\w+)", word))
    return bool(names) and bool(
        re.search(rf"\b({names})=\(?[\"']?(\$\(|`)[^)`]*pgrep", text)
        or re.search(rf"\bfor ({names}) in [^;\n]*pgrep", text)
        or re.search(rf"pgrep[^\n]*\|[^\n]*\bread\b[^;\n]*\b({names})\b", text)
    )


def kills(all_commands, text):
    by_line = any(name_of(w[0]) == "pgrep" and has_flag(w[1:], "f", "--full") for w, *_ in all_commands)
    for words, by_xargs, _ in all_commands:
        name, rest = name_of(words[0]), words[1:]
        full = name == "pkill" and has_flag(rest, "f", "--full")
        found = by_line and (by_xargs or any(comes_from_pgrep(w, text) for w in rest))
        if full or (name == "kill" and found and "-0" not in rest):
            refuse(
                "A search in command lines also finds the shell that runs it, and the processes of others. "
                "Keep the number of what you start ($!) and use: kill NUMBER. For a background task, use TaskStop."
            )


def computer(words):
    name, rest = name_of(words[0]), words[1:]
    asks_help = bool({"--help", "-h", "--version"} & set(rest))
    if name in {"sudo", "pkexec", "run0"} and not asks_help:
        refuse(
            "This computer stays as it is: try it in a container (tests/containers) or a machine (tests/vm). "
            "If something must change here, give the maintainer the command to run."
        )
    if name == "cargo" and {"run", "r"} & set(rest[:2]) and "--" in rest:
        before, rest = rest[: rest.index("--")], rest[rest.index("--") + 1 :]
        programs = [p for w in before if (p := w.split("=")[-1]) in {"pixodrome-cli", "pixodrome-helper"}]
        name = programs[-1] if programs else name
    actions = {"apply", "uninstall"}
    changes = name in {"pixodrome-helper", "pixodrome-gnome-extension"} or (
        name == "pixodrome-cli" and actions & set(rest) and "script" not in rest
    )
    if changes and not asks_help:
        refuse(
            f"{name} would change this computer or its session: run it in a container (tests/containers) or a "
            "machine (tests/vm). To see a plan: pixodrome-cli plan."
        )


def waits_for_an_answer(words, has_input):
    answers = {"-y", "--assumeyes", "--assumeno", "--help", "-h", "--version"}
    if name_of(words[0]) in {"dnf", "dnf5"} and not has_input and not answers & set(words):
        refuse(
            "Even to search, dnf can ask whether to accept the key of a repository, and nobody answers: one waited "
            f"for two hours. Write: {name_of(words[0])} ... < /dev/null"
        )


BUILDS = {"build", "b", "run", "r", "test", "t", "check", "c", "clippy", "bench", "doc", "install"}


def builds_in_memory(text):
    """cargo that writes in /tmp, by CARGO_TARGET_DIR, --target-dir or the "cd" before it."""
    values, directory = {}, ""

    def expanded(word):
        return re.sub(r"\$\{?(\w+)\}?", lambda name: values.get(name[1], name[0]), word)

    for words in commands(text):
        for word in words:
            if ASSIGNMENT.match(word):
                name, _, value = word.partition("=")
                values[name] = expanded(value)
        if words[0] == "unset":
            for name in words[1:]:
                values.pop(name, None)
        if words[0] == "cd" and len(words) > 1:
            directory = str(Path(directory, expanded(words[1])))
        for command in simple(words):
            if name_of(command.words[0]) != "cargo" or not BUILDS & set(command.words[1:3]):
                continue
            target = value_of(command.words, "--target-dir")
            target = expanded(target) if target else values.get("CARGO_TARGET_DIR") or directory
            if Path("/tmp") in Path(target).parents:
                refuse(
                    "/tmp is in memory, and too small for a build, which then fails or fills it. Build in the worktree, "
                    "or with CARGO_TARGET_DIR=~/.cache/pixodrome-notes/NAME/target, to delete at the end."
                )


def seconds(duration):
    """What this argument of sleep lasts. 0: only the shell knows."""
    found = re.fullmatch(r"(\d+(?:\.\d+)?)([smhd]?)", duration)
    return float(found[1]) * {"": 1, "s": 1, "m": 60, "h": 3600, "d": 86400}[found[2]] if found else 0


def slow(words, in_background):
    name, rest = name_of(words[0]), words[1:]
    if name == "sleep" and not in_background and sum(map(seconds, rest)) >= 60:
        refuse(
            "This waits even when the work has ended. Run a trial of less than 10 minutes in the foreground, "
            "several in one command. Run a longer one with run_in_background, without &: its end is announced. "
            "Meanwhile, do something else or end the turn."
        )
    if name in {"leftovers.sh", "nvidia-update.sh"}:
        cases = [w for i, w in enumerate(rest) if rest[i - 1 : i] not in (["--jobs"], ["--compilers"])]
        if all(w in {"44", "45", "--remake"} or w.startswith(("--jobs", "--compilers")) for w in cases):
            refuse(
                f"All the cases of {name} take hours, and GitHub runs them each night. Name those of this "
                "change: tests/containers/README.md says which, and --list shows them."
            )
    waits = rest[:2] == ["run", "watch"] or (rest[:2] == ["pr", "checks"] and "--watch" in rest)
    if name == "gh" and waits and not in_background:
        refuse(
            "The work does not wait for GitHub: tools/check.sh and the trial of the change, run here, are enough. "
            "If the maintainer asked to wait for GitHub, run this in the background."
        )


def searches_command_lines(words):
    """pgrep -f, as a command or in a substitution."""
    found = simple(list(words))
    for word in words:
        try:
            found += [command for inner in substitutions(word) for command in simple(inner)]
        except ValueError:  # a text in quotes, with a single `
            pass
    return any(name_of(c.words[0]) == "pgrep" and has_flag(c.words[1:], "f", "--full") for c in found)


def script_of(words):
    """What "bash -c" runs here, and whether "timeout" ends it. Not in a container or a machine."""
    limited = False
    words = [w for w in words if w not in KEYWORDS and not ASSIGNMENT.match(w)]
    if words and name_of(words[0]) not in {*WRAPPERS, "bash", "sh"}:
        return None, False
    for i, word in enumerate(words):
        limited = limited or name_of(word) == "timeout"
        if name_of(word) in {"bash", "sh"}:
            options = [j for j in range(i + 1, len(words) - 1) if re.fullmatch(r"-[a-z]*c", words[j])]
            return (words[options[0] + 1] if options else None), limited
    return None, False


def loops(text, limited=False):
    """Each "while" and "until", with those of "bash -c": its condition, all its commands, and
    whether "timeout" ends it."""
    opened = []
    for words in commands(text):
        words = list(words)
        script, ends = script_of(words)
        if script:
            yield from loops(script, limited or ends)
        while words and words[0] in KEYWORDS | {"for", "select", "done"}:
            word = words.pop(0)
            if word in {"while", "until", "for", "select"}:
                opened.append((word, [], []))
            elif word == "do" and opened:
                opened[-1] = (*opened[-1][:2], opened[-1][2] or [["do"]])
            elif word == "done" and opened:
                kind, condition, body = opened.pop()
                if kind in {"while", "until"}:
                    yield condition, condition + body, limited
        if words:
            for _, condition, body in opened:
                (body or condition).append(words)


def waits_without_end(text, in_background):
    for condition, every, limited in loops(text):
        sleeps = any(name_of(command.words[0]) == "sleep" for words in every for command in simple(list(words)))
        if any(map(searches_command_lines, every if sleeps else condition)):
            refuse(
                "pgrep -f also finds the shell of this very loop, which then never ends: one waited for 6 hours. Keep "
                "the number of what you start ($!) and use: wait NUMBER, or timeout 600 tail --pid=NUMBER -f /dev/null. "
                "The end of a background task is announced: nothing has to wait for it."
            )
        reads = any(name_of(command.words[0]) == "read" for words in condition for command in simple(list(words)))
        counts = re.search(r"\bSECONDS\b", text)
        if in_background and sleeps and not (limited or reads or counts):
            refuse(
                "If what this loop waits for never comes, nobody will know. Give it a limit: timeout 1800 bash -c "
                "'until ...; do sleep 5; done'. Or use Monitor, which has one. The end of a background task is "
                "announced: nothing has to wait for it."
            )


def shows_another_code(words):
    """echo "$(date) $?": the code is the one of date."""
    if name_of(words[0]) not in {"echo", "printf"}:
        return
    text, i, substituted = "\n".join(words[1:]), 0, False
    while i < len(text):
        if text.startswith("$((", i):
            i = end_of_substitution(text, i + 2)
        elif text.startswith("$(", i):
            i, substituted = end_of_substitution(text, i + 2), True
        elif text[i] == "`" and "`" in text[i + 1 :]:
            i, substituted = text.index("`", i + 1) + 1, True
        elif substituted and re.match(r"\$(\?|\{\?\})", text[i:]):
            refuse(
                "This $? is the code of the $(...) before it, not of the command before this line: a failure was read "
                "as 0. Write: COMMAND; code=$?; echo \"$(...) $code\""
            )
        else:
            i += 1


def run(*command, cwd):
    result = subprocess.run(command, cwd=cwd, capture_output=True, text=True, timeout=20)
    return result.stdout.strip() if result.returncode == 0 else ""


def after_git(words):
    """The subcommand of git and what follows, without the general options."""
    rest = words[1:]
    while rest and rest[0].startswith("-"):
        del rest[: 2 if rest[0] in {"-C", "-c", "--git-dir", "--work-tree"} else 1]
    return rest


def branch_after(words, branch):
    """The current branch after this command of git. None: the one that git says."""
    rest = after_git(words)
    if rest[:1] not in (["switch"], ["checkout"]) or "--" in rest:
        return branch
    created = value_of(rest, "-c", "-C", "-b", "-B", "--create")
    return created or next((w for w in rest[1:] if not w.startswith("-")), "unknown")


def without_options(words, valued):
    """The arguments that are neither an option nor its value."""
    return [w for i, w in enumerate(words) if not w.startswith("-") and (i == 0 or words[i - 1] not in valued)]


def push(words, cwd, branch):
    rest = after_git(words)
    if rest[:1] != ["push"]:
        return
    options = {w for w in rest[1:] if w.startswith("-")}
    remote, *refs = without_options(rest[1:], {"-o", "--push-option", "--receive-pack", "--exec"}) or [""]
    if "codeberg" in remote:
        refuse("codeberg is the old repository, which does not accept code written with an AI. Push to origin.")
    targets = {ref.rsplit(":", 1)[-1].lstrip("+").removeprefix("refs/heads/") for ref in refs}
    if (not targets or {"HEAD", "@"} & targets) and "--tags" not in options:
        targets.add(branch or run("git", "branch", "--show-current", cwd=cwd))
    ours = remote in {"", "origin"} or OURS in remote.lower()
    if ours and ("main" in targets or {"--all", "--mirror"} & options):
        refuse("main only changes by a pull request that the maintainer accepts. Push a branch, then: gh pr create.")


WRITES = {
    "issue": {"create", "comment", "edit", "close", "reopen", "delete", "lock", "transfer"},
    "pr": {"create", "comment", "edit", "close", "reopen", "merge", "review", "ready"},
    "release": {"create", "edit", "upload", "delete"},
    "discussion": {"create", "comment", "edit", "close"},
}


def value_of(words, *names):
    """The value of an option: "--name value", "--name=value", "-n value" or "-nvalue"."""
    for i, word in enumerate(words):
        for name in names:
            if word == name:
                return words[i + 1] if i + 1 < len(words) else ""
            long = name.startswith("--")
            if word.startswith(name + "=" if long else name):
                return word[len(name) + long :]
    return None


def split_repository(rest):
    """What follows gh without its option -R, which may be anywhere, and its value."""
    where = value_of(rest, "-R", "--repo")
    kept = [w for i, w in enumerate(rest) if not w.startswith(("-R", "--repo")) and rest[i - 1 : i] not in (["-R"], ["--repo"])]
    return kept, where


def written_by_gh(rest):
    """Whether gh writes something, and in which repository if the command says it."""
    rest, repository = split_repository(rest)
    kind, action = (rest + ["", ""])[:2]
    if kind == "api":
        if "graphql" in rest:
            return any("mutation" in w for w in rest), "GitHub, by GraphQL"
        fields = value_of(rest, "-f", "-F", "--field", "--raw-field", "--input")
        method = value_of(rest, "-X", "--method") or ("GET" if fields is None else "POST")
        path = next((w for w in rest[1:] if re.match(r"/?repos/", w)), "")
        where = "/".join(path.strip("/").split("/")[1:3])
        return method.upper() != "GET", None if where == "{owner}/{repo}" else where
    links = [link[1] for w in rest if (link := re.fullmatch(r"https://github\.com/([^/]+/[^/]+)/\w+/\d+\S*", w))]
    return action in WRITES.get(kind, set()), repository or (links + [None])[0]


def published_files(words, all_commands):
    """The files whose content a command publishes."""
    files = [value_of(words, "-F", "--body-file", "--notes-file", "--file", "--input")]
    files += [w.partition("=@")[2] for w in words]
    files += [name for w in words for name in re.findall(r"\$\((?:cat |< ?)[\"']?([^)\"']+)", w)]
    if "-" in files:  # from another command
        files += [w for other, *_ in all_commands if name_of(other[0]) == "cat" for w in other[1:]]
    return [file for file in files if file]


def publication(words, all_commands, text, cwd, repository):
    if name_of(words[0]) == "gh":
        writes, where = written_by_gh(words[1:])
    else:
        writes, where = name_of(words[0]) == "git" and after_git(words)[:1] in (["commit"], ["tag"]), None
    if not writes:
        return
    files = published_files(words, all_commands)
    # The rest of the script may name the home directory without publishing it.
    text = text.replace(str(Path.home()), "~") + "\n" + "\n".join(w for w in words if w not in files)
    for file in files:
        if (path := Path(cwd, file).expanduser()).is_file():
            text += "\n" + path.read_text(errors="replace")
    found = subprocess.run(
        [PROJECT / "tools/private-details.py", "--text"], input=text, cwd=repository, capture_output=True, text=True, timeout=20
    )
    if found.returncode == 1 and found.stdout:
        refuse(
            f"This text is public and holds a private detail: {found.stdout.strip()}. Write « un PC AMD, Fedora 45 "
            "GNOME » and the result, nothing more."
        )
    if where and where.lower() != OURS:
        raise Decision(
            "ask", f"This writes in {where}, outside of this project. Has the maintainer read this very text and agreed?"
        )


def github_agrees(number, cwd):
    """Refuses if the checks of this pull request ended badly. Those that still run are only waited
    for if the ones before them, on this branch, failed: nobody may have read it."""

    def checks(bucket):
        names = f'[.[] | select(.bucket == "{bucket}") | .name] | join(", ")'
        return run("gh", "pr", "checks", *number, "--json", "name,bucket", "--jq", names, cwd=cwd)

    if failed := checks("fail"):
        refuse(
            f"GitHub ended with a failure: {failed}. Read it (gh run view --log-failed), tell the maintainer, and "
            "correct it on the branch. If the cause is outside of the project, gh run rerun --failed."
        )
    if not checks("pending"):
        return
    branch = run("gh", "pr", "view", *number, "--json", "headRefName", "--jq", ".headRefName", cwd=cwd)
    last = (
        'map(select(.conclusion != "cancelled" and .conclusion != "skipped")) | group_by(.workflowName) | map(.[0]) '
        '| map(select(.conclusion == "failure" or .conclusion == "timed_out") | .workflowName) | join(", ")'
    )
    options = ("--status", "completed", "--limit", "20", "--json", "workflowName,conclusion", "--jq", last)
    if failed := run("gh", "run", "list", "--branch", branch, *options, cwd=cwd):
        refuse(
            f"The last run of GitHub that ended on {branch} failed: {failed}. The one of the present commit still "
            "runs. Read the failure (gh run view --log-failed), tell the maintainer, and correct it if that is not "
            "done. Then let this run end: with run_in_background, gh run watch NUMBER --exit-status."
        )


CLOSES = re.compile(r"\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?):?[ \t]+#(\d+)", re.IGNORECASE)


def closed_untriaged(number, head, cwd):
    """The tickets that this merge would close although the maintainer has not triaged them. GitHub
    also reads "not fixed: #180" as "fixed: #180", in the pull request and in each commit."""
    listed = "[.closingIssuesReferences[].number | tostring] | join(\" \")"
    closed = set(run("gh", "pr", "view", *number, "--json", "closingIssuesReferences", "--jq", listed, cwd=cwd).split())
    closed |= set(CLOSES.findall(run("git", "log", "--format=%B", f"origin/main..{head}", cwd=cwd)))
    if not closed:
        return []
    untriaged = run(
        "gh", "issue", "list", "--label", "needs-triage", "--limit", "500", "--json", "number", "--jq", ".[].number", cwd=cwd
    )
    return sorted(closed & set(untriaged.split()), key=int)


def merge(words, cwd):
    rest, _ = split_repository(words[1:])
    by_api = next((found for w in rest if (found := re.search(r"/pulls/(\d+)/merge$", w))), None)
    if by_api:
        number = [by_api[1]]
    elif rest[:2] == ["pr", "ready"] and "--undo" not in rest:
        return github_agrees(without_options(rest[2:], set())[:1], cwd)
    elif rest[:2] == ["pr", "merge"]:
        valued = {"-t", "--subject", "-b", "--body", "-F", "--body-file", "-A", "--author-email", "--match-head-commit"}
        number = without_options(rest[2:], valued)[:1]
    else:
        return
    head = value_of(rest, "--match-head-commit")
    if not head or "$" in head:
        head = run("gh", "pr", "view", *number, "--json", "headRefOid", "--jq", ".headRefOid", cwd=cwd)
    # What main will hold after the merge: more than the branch, if main has moved since.
    run("git", "fetch", "--quiet", "origin", "main", head, cwd=cwd)
    tree = run("git", "merge-tree", "--write-tree", "origin/main", head, cwd=cwd)
    checked = Path(cwd, run("git", "rev-parse", "--git-common-dir", cwd=cwd), "checked-trees")
    if not tree or not checked.is_file() or tree not in checked.read_text().split():
        refuse(
            "tools/check.sh has not passed on what this merge would give. On the branch of the pull request: merge "
            "origin/main if it has moved, commit everything, run tools/check.sh, push, then merge."
        )
    github_agrees(number, cwd)
    if closed := closed_untriaged(number, head, cwd):
        refuse(
            f"This merge would close tickets that still have needs-triage: {', '.join('#' + n for n in closed)}. If it "
            'corrects them, remove the label. If not, no "fixed", "closed" or "resolved" just before their number, even '
            'after "not", in the pull request or a commit: write "Still open: #N".'
        )


def directory_after(words, before, text, cwd):
    """Where the next commands run. None: only the shell knows."""
    if words[0] != "cd":
        return cwd
    target = words[1] if len(words) > 1 else "~"
    path = Path(target).expanduser()
    if re.search(r"[$`*?]|^-", target) or not (path.is_absolute() or cwd):
        return None
    path = Path(cwd or "/", path)
    is_made = any(path.name in word for other, *_ in before for word in other[1:])
    stops = re.search(rf"\bcd\s+[\"']?{re.escape(target)}[\"']?\s*(&&|\|\|)|\bset -\w*e", text)
    if not (path.is_dir() or is_made or stops):
        refuse(
            f"{target} does not exist: what follows would run in another directory. Create it first, or write: "
            f"cd {target} || exit"
        )
    return str(path) if path.is_dir() else None


def judge(call):
    text = call["tool_input"].get("command") or ""
    repository = place = call.get("cwd") or "."
    try:
        all_commands = each(text)
    except (ValueError, IndexError):
        return  # bash will say what is wrong
    kills(all_commands, text)
    builds_in_memory(text)
    waits_without_end(text, bool(call["tool_input"].get("run_in_background")))
    branch = None
    for i, (words, _, has_input) in enumerate(all_commands):
        place = directory_after(words, all_commands[:i], text, place)
        cwd = place or repository
        computer(words)
        waits_for_an_answer(words, has_input)
        shows_another_code(words)
        slow(words, bool(call["tool_input"].get("run_in_background")))
        if name_of(words[0]) == "git":
            push(words, cwd, branch)
            branch = branch_after(words, branch)
        if name_of(words[0]) == "gh" and "--help" in words:
            continue
        if name_of(words[0]) == "gh":
            merge(words, cwd)
        publication(words, all_commands, text, cwd, repository)


try:
    try:
        judge(json.load(sys.stdin))
    except Decision:
        raise
    except Exception as error:  # otherwise every rule would be off, and nobody would know
        raise Decision("ask", f"{Path(__file__).name} failed and judged nothing: {error!r}. Repair it.") from error
except Decision as decision:
    answer = {
        "hookEventName": "PreToolUse",
        "permissionDecision": decision.decision,
        "permissionDecisionReason": decision.reason,
    }
    print(json.dumps({"hookSpecificOutput": answer}))
