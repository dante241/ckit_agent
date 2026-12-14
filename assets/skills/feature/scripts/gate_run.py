#!/usr/bin/env python3
"""Run EVERY step of a phase gate and report all red steps at once.

  python3 gate_run.py <steps-file> [--failed] [--log-dir DIR]

A gate written as `a && b && c` stops at the first failure, so five independent
failures cost five full runs. This runs each step to the end, whatever the others did.

Steps file: a line `=== <name>` starts a step; the lines under it are its shell
script (bash, `set -eo pipefail`, run from the current directory). Lines before the
first `===` are ignored.

  === fmt
  cargo fmt --all --check
  === workspace tests
  cargo test --workspace --no-fail-fast

--failed   rerun only the steps that were red in the last run (after a fix). Green
           there is NOT a gate result: the other steps were not rerun. The gate is
           the full run, and `engine_verify` on the gate task is that run.

Each step's whole output goes to <log-dir>/<nn>-<name>.log (default
.cache/ckit/gate/<steps-file stem>/); stdout carries only the verdict per step and
the failing lines, short enough for a tool result. Exit 1 when a step that ran is red.
"""
import argparse
import json
import re
import subprocess
import sys
import time
from pathlib import Path

STEP_RE = re.compile(r'^===\s*(.+?)\s*$')
# Lines that name what failed, across cargo, vitest/jest, pytest, go, tsc.
FAIL_LINE_RE = re.compile(r'\bFAILED\b|^\s*(FAIL|✗|×|not ok)\b|panicked at|^error(\[|:)|^--- FAIL|AssertionError|\berror TS\d+')
# The engine keeps the first 2000 characters of a verify's output: the more steps are
# red, the fewer lines each one gets, so every red step still shows its first failure.
FAIL_LINE_BUDGET = 10
MAX_LINE = 140


def parse(path: Path) -> list[tuple[str, str]]:
    steps: list[tuple[str, list[str]]] = []
    for line in path.read_text(encoding='utf-8').splitlines():
        m = STEP_RE.match(line)
        if m:
            steps.append((m.group(1), []))
        elif steps:
            steps[-1][1].append(line)
    out = [(name, '\n'.join(body).strip()) for name, body in steps]
    names = [n for n, _ in out]
    if not out:
        sys.exit(f'{path}: no step — start each one with a `=== <name>` line')
    for name, script in out:
        if not script:
            sys.exit(f'{path}: step "{name}" has no command')
        if names.count(name) > 1:
            sys.exit(f'{path}: step name "{name}" is used twice')
    return out


def failing_lines(log: Path, limit: int) -> list[str]:
    lines = log.read_text(encoding='utf-8', errors='replace').splitlines()
    hits = list(dict.fromkeys(l.strip() for l in lines if FAIL_LINE_RE.search(l)))
    picked = hits[:limit] if hits else [l.strip() for l in lines if l.strip()][-min(limit, 3):]
    more = [f'… {len(hits) - limit} more failing lines in the log'] if len(hits) > limit else []
    return [l[:MAX_LINE] for l in picked] + more


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('steps', type=Path)
    ap.add_argument('--failed', action='store_true')
    ap.add_argument('--log-dir', type=Path)
    a = ap.parse_args()

    steps = parse(a.steps)
    log_dir = a.log_dir or Path('.cache/ckit/gate') / a.steps.stem
    log_dir.mkdir(parents=True, exist_ok=True)
    state_path = log_dir / 'last.json'
    last: dict[str, str] = json.loads(state_path.read_text()) if state_path.exists() else {}

    selected = steps
    if a.failed:
        selected = [s for s in steps if last.get(s[0]) == 'fail']
        if not selected:
            sys.exit('no red step recorded for this steps file — run the full gate (without --failed)')

    passed: list[str] = []
    red: list[tuple[str, int, int, Path]] = []
    for name, script in selected:
        idx = [n for n, _ in steps].index(name) + 1
        log = log_dir / f'{idx:02d}-{re.sub(r"[^A-Za-z0-9._-]+", "-", name).strip("-")}.log'
        start = time.monotonic()
        with log.open('w', encoding='utf-8') as fh:
            code = subprocess.run(['bash', '-eo', 'pipefail', '-c', script], stdout=fh, stderr=subprocess.STDOUT).returncode
        secs = int(time.monotonic() - start)
        last[name] = 'pass' if code == 0 else 'fail'
        # Saved after every step: an interrupted run still leaves --failed something to rerun.
        state_path.write_text(json.dumps(last, ensure_ascii=False, indent=1))
        if code == 0:
            passed.append(f'{name} {secs}s')
            continue
        red.append((name, code, secs, log))

    skipped = len(steps) - len(selected)
    if red:
        print(f'GATE RED: {len(red)} of {len(selected)} steps failed: {", ".join(n for n, *_ in red)}')
        per_step = max(1, FAIL_LINE_BUDGET // len(red))
        for name, code, secs, log in red:
            print(f'FAIL {name} (exit {code}, {secs}s) log: {log}')
            print('\n'.join(f'    {l}' for l in failing_lines(log, per_step)))
        if passed:
            print(f'PASS: {", ".join(passed)}')
        print(f'Fix the causes, rerun only the red steps: python3 {sys.argv[0]} {a.steps} --failed')
        sys.exit(1)
    if a.failed:
        print(f'{len(selected)} red step(s) pass now: {", ".join(passed)}')
        print(f'NOT a gate result — {skipped} other step(s) were not rerun. Run the full gate once: engine_verify on the gate task.')
        return
    print(f'GATE GREEN: all {len(steps)} steps passed ({", ".join(passed)})')


if __name__ == '__main__':
    main()
