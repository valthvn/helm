#!/usr/bin/env python3
"""Collects the licences of every Rust crate Helm's programs contain.

usage: crate-licenses.py <output.txt>
"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PROGRAMS = [(ROOT / "Cargo.toml", "zeron"), (ROOT / "apps/zgx/Cargo.toml", "zeron-zgx")]
LICENCE_FILE = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicense)", re.IGNORECASE)


def contained(manifest, program):
    host = re.search(r"^host: (\S+)", subprocess.check_output(["rustc", "-vV"], text=True), re.M)[1]
    command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", host]
    metadata = json.loads(subprocess.check_output([*command, "--manifest-path", str(manifest)], encoding="utf-8"))
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    todo = [package["id"] for package in packages.values() if package["name"] == program]
    seen = set()
    while todo:
        current = todo.pop()
        if current in seen:
            continue
        seen.add(current)
        for dependency in nodes[current]["deps"]:
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                todo.append(dependency["pkg"])
    return [packages[identifier] for identifier in seen if packages[identifier]["source"]]


def main():
    crates = {}
    for manifest, program in PROGRAMS:
        for package in contained(manifest, program):
            crates[package["name"], package["version"]] = package
    if len(crates) < 100:
        sys.exit(f"only {len(crates)} crates found")

    texts, index = {}, []
    for (name, version), package in sorted(crates.items()):
        index.append(f"{name} {version}: {package['license'] or 'see below'}")
        folder = Path(package["manifest_path"]).parent
        named = [folder / package["license_file"]] if package["license_file"] else []
        files = {path.resolve() for path in [*folder.iterdir(), *named] if path.is_file()}
        for path in sorted(files):
            if LICENCE_FILE.match(path.name) or path in [entry.resolve() for entry in named]:
                text = path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
                texts.setdefault(text, []).append(f"{name} {version}")

    rule = "=" * 80
    with open(sys.argv[1], "w", encoding="utf-8", newline="\n") as out:
        out.write("Rust crates contained in Helm, with their licences\n\n")
        out.write("\n".join(index) + "\n")
        for text, users in texts.items():
            out.write(f"\n{rule}\n{', '.join(users)}\n{rule}\n\n{text}\n")
    print(f"{len(crates)} crates, {len(texts)} licence texts")


if __name__ == "__main__":
    main()
