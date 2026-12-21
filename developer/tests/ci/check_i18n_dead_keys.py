#!/usr/bin/env python3
"""Report unused messages and literal t() calls without a registered message.

Report-only by default. --strict rejects unused and missing keys.
--check-missing rejects missing keys without treating possible dead keys as failures.
Scanned for usages: apps/writing-vue/src (minus i18n/messages) and plug/.

A key counts as used when:
  * it appears verbatim as a string literal anywhere in the scanned sources, or
  * it matches a dynamic pattern:
      - template literal `prefix.${x}suffix`  -> key startswith prefix, endswith suffix
      - concatenation 'prefix.' + x           -> key startswith prefix
Dynamic patterns are listed in the report so over-broad ones can be reviewed.
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
MESSAGES = ROOT / "apps/writing-vue/src/i18n/messages"
SCAN_DIRS = [ROOT / "apps/writing-vue/src", ROOT / "plug"]
SCAN_SUFFIXES = {".vue", ".js", ".mjs", ".cjs", ".ts", ".html", ".json"}
SKIP_PARTS = {"node_modules", "dist", "target", ".git"}

LITERAL_CALL = re.compile(r"""(?<![\w$.])t\s*\(\s*(["'`])([\w.\-]+)\1\s*[,)]""")
# Each quote style is scanned independently: Vue attributes such as
# :aria-label="t('a.b')" nest single quotes inside double quotes.
QUOTED = [re.compile(r"'((?:[^'\\\n]|\\.)*)'"), re.compile(r'"((?:[^"\\\n]|\\.)*)"')]
TEMPLATE = re.compile(r"`((?:[^`\\]|\\.)*)`", re.S)
KEYISH = re.compile(r"^[A-Za-z0-9_.\-]+$")


def load_keys() -> dict[str, list[str]]:
    """Read the same objects as Vue, including generated dictation dictionaries."""
    script = """
        import { messageModules } from './index.js'
        const registered = new Set(Object.values(messageModules))
        const keys = {}
        for (const file of process.argv.slice(1)) {
            const exports = await import('./messages/' + file)
            const dictionaries = Object.values(exports).filter(value => registered.has(value))
            keys[file] = dictionaries.flatMap(dictionary => Object.keys(dictionary))
            if (!keys[file].length) throw new Error('Empty or unregistered dictionary: ' + file)
            for (const dictionary of dictionaries) registered.delete(dictionary)
        }
        if (registered.size) throw new Error('Registered dictionary missing from messages/')
        process.stdout.write(JSON.stringify(keys))
    """
    names = sorted(path.name for path in MESSAGES.glob("*.js"))
    if not names:
        raise SystemExit("No message dictionaries found")
    return json.loads(subprocess.check_output(
        ["node", "--input-type=module", "-e", script, *names], cwd=MESSAGES.parent, encoding="utf-8",
    ))


def source_files():
    for base in SCAN_DIRS:
        if not base.exists():
            continue
        for path in base.rglob("*"):
            if not path.is_file() or path.suffix not in SCAN_SUFFIXES:
                continue
            if SKIP_PARTS & set(path.parts) or MESSAGES in path.parents:
                continue
            yield path


def collect_usage(declared: set[str]):
    exact: set[str] = set()
    dynamic: list[tuple[str, str, str]] = []  # (prefix, suffix, origin)
    missing = []
    for path in source_files():
        text = path.read_text(encoding="utf-8", errors="ignore")
        rel = path.relative_to(ROOT).as_posix()
        for call in LITERAL_CALL.finditer(text):
            key = call.group(2)
            exact.add(key)
            if key not in declared:
                line = text.count("\n", 0, call.start()) + 1
                missing.append(f"{rel}:{line} missing message {key}")
        for m in (hit for rx in QUOTED for hit in rx.finditer(text)):
            body = m.group(1)
            if not KEYISH.match(body):
                continue
            exact.add(body)
            after = text[m.end():m.end() + 8].lstrip()
            if body.endswith((".", "-")) and after.startswith("+"):
                dynamic.append((body, "", rel))
        for m in TEMPLATE.finditer(text):
            body = m.group(1)
            if "${" not in body:
                if KEYISH.match(body):
                    exact.add(body)
                continue
            prefix = body.split("${", 1)[0]
            suffix = body.rsplit("}", 1)[-1] if "}" in body else ""
            if not KEYISH.match(suffix or "a"):
                suffix = ""
            if len(prefix) >= 3 and KEYISH.match(prefix):
                dynamic.append((prefix, suffix, rel))
    return exact, dynamic, missing


def is_broad(prefix: str, suffix: str) -> bool:
    """A bare namespace prefix such as 'settings.' matches too much to prove liveness."""
    return not suffix and prefix.endswith(".") and prefix.count(".") == 1


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--strict", action="store_true", help="reject unused and missing keys")
    parser.add_argument("--check-missing", action="store_true", help="reject missing literal translations")
    parser.add_argument("--quiet", action="store_true", help="do not list dynamic patterns")
    parser.add_argument("--file", help="only report this message file name, e.g. shell-pages.js")
    args = parser.parse_args()

    by_file = load_keys()
    if args.file is not None and args.file not in by_file:
        parser.error(f"Unknown message file: {args.file}")
    declared = {key for keys in by_file.values() for key in keys}
    exact, dynamic, missing = collect_usage(declared)
    for issue in sorted(missing):
        print(issue)
    dead_total = 0
    for name, keys in by_file.items():
        if args.file and name != args.file:
            continue
        dead, dyn_covered, broad = [], [], []
        for key in keys:
            if key in exact:
                continue
            hits = [(p, s) for p, s, _ in dynamic
                    if key.startswith(p) and key.endswith(s) and len(key) > len(p) + len(s) - 1]
            if not hits:
                dead.append(key)
            elif all(is_broad(p, s) for p, s in hits):
                broad.append(key)
            else:
                dyn_covered.append(key)
        print(f"{name}: {len(keys)} keys, {len(dead)} unreferenced, "
              f"{len(broad)} only under a broad dynamic prefix (review), {len(dyn_covered)} kept by dynamic pattern")
        for key in dead:
            print(f"  DEAD {key}")
        for key in broad:
            print(f"  REVIEW {key}")
        dead_total += len(dead)
    if not args.quiet:
        print(f"dynamic patterns ({len(dynamic)}):")
        for p, s, origin in sorted(set(dynamic)):
            print(f"  {p}*{s}  <- {origin}")
    return int(bool((args.strict and dead_total) or ((args.strict or args.check_missing) and missing)))


if __name__ == "__main__":
    sys.exit(main())
