"""Writes the licence notices of everything built into Titan: licenses.py <output file>"""
import json, pathlib, subprocess, sys

meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "aarch64-apple-darwin"]))
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
root = meta["resolve"]["root"]
seen, todo = set(), [root]
while todo:
    at = todo.pop()
    if at in seen:
        continue
    seen.add(at)
    todo += [d["pkg"] for d in nodes[at]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
seen.discard(root)

texts = {}
for p in sorted((packages[i] for i in seen), key=lambda p: p["name"]):
    label = f'{p["name"]} {p["version"]} ({p["license"] or "see below"})'
    files = [f for f in sorted(pathlib.Path(p["manifest_path"]).parent.iterdir())
             if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE"))]
    for text in {f.read_text(errors="replace").strip() for f in files} or {"Licence named above. The package includes no separate text."}:
        texts.setdefault(text, []).append(label)
rule = "\n" + "=" * 78 + "\n"
out = ["Titan is built with the open-source software below. Thank you to its authors."]
out += ["\n".join(names) + "\n\n" + text for text, names in sorted(texts.items(), key=lambda t: t[1][0])]
pathlib.Path(sys.argv[1]).write_text(rule.join(out) + "\n")
print(f"{len(seen)} licences listed")
