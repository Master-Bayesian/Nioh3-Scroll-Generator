"""Check all local imports including helpers reached only by a late fixture."""

import ast
import hashlib
import importlib.metadata
import json
import os
import platform
from datetime import datetime
from pathlib import Path


def exports(tree):
    names = set()
    for node in tree.body:
        if isinstance(node, (ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
            names.add(node.name)
        elif isinstance(node, (ast.Import, ast.ImportFrom)):
            names.update(a.asname or a.name for a in node.names)
        elif isinstance(node, (ast.Assign, ast.AnnAssign)):
            names.update(
                n.id
                for n in ast.walk(node)
                if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store)
            )
    return names


def dependencies(modules):
    edges = {}
    for name, tree in modules.items():
        refs = set()
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                refs.update(a.name for a in node.names)
            if isinstance(node, ast.ImportFrom):
                refs.add(node.module)
            if isinstance(node, ast.Call) and isinstance(node.func, ast.Name):
                if node.func.id == "__import__":
                    refs.add(ast.literal_eval(node.args[0]))
        edges[name] = refs.intersection(modules)
    return edges


def reachable(edges, name):
    found, todo = set(), [name]
    while todo:
        current = todo.pop()
        if current not in found:
            todo.extend(edges[current])
            found.add(current)
    return sorted(found)


def audit(steps, tools, edges):
    latest = {}
    for line in steps.read_text(encoding="utf-8-sig").splitlines():
        entry = json.loads(line)
        if entry["exitCode"] == 0 and not entry["step"].startswith("rust-"):
            latest[entry["step"]] = entry
    receipts = {}
    paths = {name: tools / (name + ".py") for name in edges}
    stamps = {name: path.stat().st_mtime for name, path in paths.items()}
    digests = {name: hashlib.sha256(path.read_bytes()).hexdigest() for name, path in paths.items()}
    changed = []
    for step, entry in latest.items():
        start = datetime.fromisoformat(entry["utc"]).timestamp()
        refs = reachable(edges, step.split()[0])
        for ref in refs:
            if stamps[ref] > start:
                changed.append((step, ref))
        receipts[step] = refs
    if changed:
        raise ValueError(("later local source timestamp", changed))
    software = {
        "python": platform.python_version(),
        **{k: importlib.metadata.version(k) for k in ("capstone", "unicorn", "pefile")},
    }
    output = dict(
        scope="Closure of local imports and literal __import__ calls. Final source digests and modification times compared with each step start. Timestamps are supporting evidence only.",
        software=software,
        sha256=digests,
        entries=receipts,
    )
    (steps.parent / "records" / "local-dependencies.json").write_text(
        json.dumps(output, indent=2) + "\n", encoding="utf-8", newline="\n"
    )
    return len(receipts)


def main():
    tools = Path(__file__).resolve().parent
    modules = {p.stem: ast.parse(p.read_bytes(), str(p)) for p in tools.glob("*.py")}
    namespace = {name: exports(tree) for name, tree in modules.items()}
    missing = []
    checked = 0
    for name, tree in modules.items():
        for node in ast.walk(tree):
            if isinstance(node, ast.ImportFrom) and node.module in namespace:
                for item in node.names:
                    checked += 1
                    if item.name not in namespace[node.module]:
                        missing.append((name, node.lineno, node.module, item.name))
    if missing:
        raise ValueError(missing)
    steps = Path(os.environ["DLC2_RESEARCH"]) / "steps.jsonl"
    audited = audit(steps, tools, dependencies(modules)) if steps.exists() else 0
    print("PASS", len(modules), "modules", checked, "local names", audited, "closures")


if __name__ == "__main__":
    main()
