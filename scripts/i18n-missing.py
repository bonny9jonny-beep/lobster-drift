#!/usr/bin/env python3
"""List the English interface strings that have no translation yet.

usage: scripts/i18n-missing.py <code>      e.g. scripts/i18n-missing.py de

Strings are collected from the Settings UI sources (settings_rows.rs, settings.rs) and the
settings IPC tab names. Writes nothing; add the missing keys to data/i18n/<code>.json.
"""
import glob, json, os, re, sys

root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
code = sys.argv[1] if len(sys.argv) > 1 else "ru"
table_path = os.path.join(root, "data", "i18n", f"{code}.json")
table = json.load(open(table_path, encoding="utf8")) if os.path.exists(table_path) else {}

src = ""
for f in glob.glob(os.path.join(root, "crates/lobster-ui/src/**/*.rs"), recursive=True):
    src += open(f, encoding="utf8").read() + "\n"
src += open(os.path.join(root, "crates/lobster-common/src/ipc.rs"), encoding="utf8").read()
src = src.replace("\\u{2026}", "…")

keys = set()
keys.update(re.findall(r'title: "([^"]+)"', src))
keys.update(re.findall(r'heading\(\d+, "([^"]+)"\)', src))
keys.update(re.findall(r'\(\s*"([^"]+)",\s*"[^"]*"\s*\)', src))
keys.update(re.findall(r'SETTINGS_TABS: \[&str; \d+\] = \[(.*?)\];', src, re.S) and
            re.findall(r'"([^"]+)"', re.findall(r'SETTINGS_TABS: \[&str; \d+\] = \[(.*?)\];', src, re.S)[0]))
keys = {k for k in keys if not re.fullmatch(r"[\d.%\s°]+|\\u.*|&\w+;", k)}

missing = sorted(k for k in keys if k not in table)
print(f"{code}: {len(keys) - len(missing)}/{len(keys)} translated, {len(missing)} missing")
for k in missing:
    print("  " + k)
