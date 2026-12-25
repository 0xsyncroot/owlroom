#!/usr/bin/env python3
"""Print the licenses of everything that ships in the app.

Reads the Rust crates of the three release targets from `cargo metadata` and
the npm packages from src/ui/node_modules (run `bun install` there first), and
prints THIRD_PARTY_NOTICES.md followed by each package with its license text.

Usage: python3 .github/scripts/third_party_licenses.py > THIRD-PARTY-LICENSES.txt
"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
UI = ROOT / "src" / "ui"
TARGETS = [
    "x86_64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "aarch64-apple-darwin",
]
SHIPPED = {"claudette-tauri", "claudette-cli"}
LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|notice|copyright|thirdpartynotices)", re.I)
CODE = {".rs", ".js", ".mjs", ".ts", ".json", ".py", ".c", ".h", ".css", ".yml"}
# Folders inside a package that never reach the app.
SKIPPED = {"node_modules", "test", "tests", "examples", "benches", "target", ".github"}


def crates():
    """Crates linked into the app: normal dependencies, without proc macros."""
    found = {}
    for target in TARGETS:
        command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]
        metadata = json.loads(subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout)
        packages = {package["id"]: package for package in metadata["packages"]}
        nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
        waiting = [i for i, p in packages.items() if p["name"] in SHIPPED and p["source"] is None]
        seen = set()
        while waiting:
            package_id = waiting.pop()
            if package_id in seen:
                continue
            seen.add(package_id)
            for dependency in nodes[package_id]["deps"]:
                kinds = packages[dependency["pkg"]]["targets"]
                if any("proc-macro" in kind["kind"] for kind in kinds):
                    continue
                if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                    waiting.append(dependency["pkg"])
        found.update({i: packages[i] for i in seen if packages[i]["source"]})
    for package in found.values():
        yield {
            "name": package["name"],
            "version": package["version"],
            "license": package["license"] or "see the text below",
            "url": package["repository"] or f"https://crates.io/crates/{package['name']}",
            "authors": ", ".join(package["authors"]),
            "folder": Path(package["manifest_path"]).parent,
        }


def npm_packages():
    """The dependencies of src/ui/package.json and what they need."""

    def folder_of(name, start):
        for parent in [start, *start.parents]:
            candidate = parent / "node_modules" / name
            if (candidate / "package.json").exists():
                return candidate.resolve()
            if parent == UI:
                return None
        return None

    top = json.loads((UI / "package.json").read_text())
    waiting = [(name, UI, True) for name in top["dependencies"]]
    seen = set()
    while waiting:
        name, start, required = waiting.pop()
        folder = folder_of(name, start)
        if folder is None:
            if required:
                sys.exit(f"{name} is not installed; run `bun install --frozen-lockfile` in src/ui")
            continue
        if folder in seen:
            continue
        seen.add(folder)
        package = json.loads((folder / "package.json").read_text())
        waiting += [(n, folder, True) for n in package.get("dependencies", {})]
        waiting += [(n, folder, False) for n in package.get("peerDependencies", {})]
        author = package.get("author") or ""
        repository = package.get("repository") or ""
        yield {
            "name": package["name"],
            "version": package["version"],
            "license": str(package.get("license") or "see the text below"),
            "url": repository.get("url", "") if isinstance(repository, dict) else repository,
            "authors": author.get("name", "") if isinstance(author, dict) else author,
            "folder": folder,
        }


def license_texts(folder):
    for path in sorted(folder.rglob("*")):
        inside = path.relative_to(folder).parts
        if len(inside) > 5 or SKIPPED.intersection(part.lower() for part in inside[:-1]):
            continue
        if path.is_file() and LICENSE_FILE.match(path.name) and path.suffix.lower() not in CODE:
            text = path.read_text(encoding="utf-8", errors="replace").strip()
            if text:
                yield text


def main():
    print((ROOT / "THIRD_PARTY_NOTICES.md").read_text())
    texts = {}
    without = []
    packages = sorted([*crates(), *npm_packages()], key=lambda p: (p["name"].lower(), p["version"]))
    print("=" * 78 + "\nPackages\n" + "=" * 78)
    for package in packages:
        numbers = []
        for text in license_texts(package["folder"]):
            numbers.append(texts.setdefault(text, len(texts) + 1))
        if not numbers:
            without.append(package["name"])
        print(f"\n{package['name']} {package['version']}\n  License: {package['license']}")
        if package["authors"]:
            print(f"  Authors: {package['authors']}")
        print(f"  Source: {package['url']}")
        print("  Texts: " + (", ".join(map(str, dict.fromkeys(numbers))) or "the package has none; see its source"))
    for text, number in texts.items():
        print("\n" + "=" * 78 + f"\nText {number}\n" + "=" * 78 + f"\n{text}")
    print(f"{len(packages)} packages, {len(texts)} texts, {len(without)} without a text", file=sys.stderr)


if __name__ == "__main__":
    main()
