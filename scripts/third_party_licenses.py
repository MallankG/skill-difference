#!/usr/bin/env python3
"""Prints the licence texts of everything that is part of the program.

These are the Rust crates, and the packages inside the page. Their licences ask us to include these texts when we share the program.
The release workflow puts the result into each archive.
"""

import json
import pathlib
import subprocess
import sys

PAGE = pathlib.Path(__file__).parent.parent / "ui/dist/LICENSES.txt"
NAMES = ("license", "licence", "copying", "notice", "unlicense")


def shipped(metadata):
    """The crates in the program, without those used only to build or test it."""
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    root = metadata["resolve"]["root"]
    found, waiting = set(), [root]
    while waiting:
        crate = waiting.pop()
        if crate in found:
            continue
        found.add(crate)
        for dependency in nodes[crate]["deps"]:
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                waiting.append(dependency["pkg"])
    return found - {root}


def main():
    command = ["cargo", "metadata", "--format-version", "1", "--locked"]
    metadata = json.loads(subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout)
    wanted = shipped(metadata)
    crates = [crate for crate in metadata["packages"] if crate["id"] in wanted]
    print("Skill Difference contains these Rust crates. Some are used only on some systems.")
    for crate in sorted(crates, key=lambda crate: (crate["name"], crate["version"])):
        print(f"\n{'=' * 80}\n{crate['name']} {crate['version']}")
        print(f"Licence: {crate['license'] or 'see the text below'}")
        print(f"Source: {crate['repository'] or 'https://crates.io/crates/' + crate['name']}")
        folder = pathlib.Path(crate["manifest_path"]).parent
        texts = [
            path
            for path in sorted(folder.iterdir())
            if path.is_file() and path.name.lower().startswith(NAMES)
        ]
        if not texts:
            print("The crate comes without a licence text. See its source.")
        for path in texts:
            print(f"\n--- {path.name} ---\n")
            print(path.read_text(encoding="utf-8", errors="replace").strip())
    print(f"\n{'=' * 80}\n{PAGE.read_text(encoding='utf-8').strip()}")
    print(f"{len(crates)} crates", file=sys.stderr)


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main()
