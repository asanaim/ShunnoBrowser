"""Collects the licence texts of every Rust crate in the Windows EXE.

    python scripts/licenses.py THIRD_PARTY_LICENSES.txt

MIT, BSD and Apache ask for their notices to go with the program; CI publishes the file next to the
EXE. The crates must have been downloaded (any `cargo build` or `cargo check` does that).
"""
import collections
import json
import os
import subprocess
import sys

NAMES = ("license", "licence", "copying", "notice", "unlicense", "copyright")


def crates():
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"],
        check=True, capture_output=True, encoding="utf8").stdout
    meta = json.loads(out)
    used = {n["id"] for n in meta["resolve"]["nodes"]}
    return sorted((p for p in meta["packages"] if p["id"] in used and p["name"] != "shunno-browser"), key=lambda p: (p["name"], p["version"]))


def texts(crate):
    folder = os.path.dirname(crate["manifest_path"])
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if name.lower().startswith(NAMES) and os.path.isfile(path):
            with open(path, encoding="utf8", errors="replace") as f:
                yield "\n".join(line.rstrip() for line in f.read().strip().splitlines())


def main():
    by_text, bare = collections.OrderedDict(), []
    for c in crates():
        label = f"{c['name']} {c['version']} ({c['license'] or 'see its repository'}) {c['repository'] or ''}".strip()
        found = list(texts(c))
        for t in found:
            by_text.setdefault(t, []).append(label)
        if not found:
            bare.append(label)
    with open(sys.argv[1], "w", encoding="utf8", newline="\n") as f:
        f.write("Shunno Browser contains these open source Rust crates. Components from others that are not\n"
                "Rust crates are listed in THIRD_PARTY_NOTICES.md. The source of the crates under the Mozilla\n"
                "Public License 2.0, used unmodified, is at the address given with each.\n")
        for text, who in by_text.items():
            f.write("\n" + "=" * 100 + "\n" + "\n".join(who) + "\n" + "-" * 100 + "\n" + text + "\n")
        f.write("\n" + "=" * 100 + "\nWithout a licence file of their own, under the licence named:\n" + "\n".join(bare) + "\n")
    print(f"{len({w for who in by_text.values() for w in who})} crates with {len(by_text)} texts, {len(bare)} by name only")


main()
