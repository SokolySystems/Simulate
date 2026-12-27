#!/usr/bin/env python3
"""Determine the minimal safe CI scope from changed files and Cargo reverse dependencies."""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

EFB_DIR_PREFIX = "flightdeck/"
EFB_BRIDGE_PATHS = (
    "adapters/sim-maplibre/src/efb_map.rs",
    "adapters/sim-maplibre/src/efb_map/",
    "adapters/sim-maplibre/src/tests/gpu/efb_map.rs",
)
ALWAYS_ALL_PREFIXES = (".github/workflows/", "scripts/")
DOC_PREFIXES = ("book/",)
NON_CARGO_TOML_SECTIONS = {"[workspace.lints]", "[profile.", "[workspace.package]"}


def git_lines(args: list[str]) -> list[str]:
    proc = subprocess.run(["git", *args], capture_output=True, encoding="utf-8", check=False)
    if proc.returncode != 0:
        return []
    return [line.strip() for line in proc.stdout.splitlines() if line.strip()]


def resolve_default_base() -> str | None:
    for ref in ("origin/main", "main"):
        proc = subprocess.run(
            ["git", "rev-parse", "--verify", "--quiet", ref],
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode == 0:
            return ref
    return None


def collect_changed_files(base: str | None) -> list[str]:
    files: set[str] = set()
    ref = base or resolve_default_base()
    if ref:
        files.update(git_lines(["diff", "--name-only", f"{ref}...HEAD"]))
    files.update(git_lines(["diff", "--name-only"]))
    files.update(git_lines(["diff", "--cached", "--name-only"]))
    files.update(git_lines(["ls-files", "--others", "--exclude-standard"]))
    return sorted(files)


def load_workspace_graph(repo_root: Path) -> tuple[dict[str, str], dict[str, set[str]], dict[str, set[str]], set[str]]:
    meta = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--no-deps"],
            cwd=repo_root,
            encoding="utf-8",
        )
    )
    ws_ids = set(meta["workspace_members"])
    pkg_dirs: dict[str, str] = {}
    rev_deps: dict[str, set[str]] = {}
    ext_rev_deps: dict[str, set[str]] = {}
    efb_crates: set[str] = set()

    for pkg in meta["packages"]:
        if pkg["id"] not in ws_ids:
            continue
        name = pkg["name"]
        rel_dir = Path(pkg["manifest_path"]).resolve().parent.relative_to(repo_root.resolve()).as_posix()
        pkg_dirs[name] = rel_dir
        rev_deps.setdefault(name, set())
        if rel_dir.startswith("flightdeck/crates/"):
            efb_crates.add(name)

    ws_names = set(pkg_dirs.keys())
    for pkg in meta["packages"]:
        if pkg["id"] not in ws_ids:
            continue
        name = pkg["name"]
        for dep in pkg.get("dependencies", []):
            dep_name = dep["name"]
            if dep_name in ws_names:
                rev_deps.setdefault(dep_name, set()).add(name)
            else:
                ext_rev_deps.setdefault(dep_name, set()).add(name)

    return pkg_dirs, rev_deps, ext_rev_deps, efb_crates


def transitive_closure(seeds: set[str], rev_deps: dict[str, set[str]]) -> set[str]:
    visited = set(seeds)
    stack = list(seeds)
    while stack:
        cur = stack.pop()
        for nxt in rev_deps.get(cur, ()):
            if nxt not in visited:
                visited.add(nxt)
                stack.append(nxt)
    return visited


def collect_cargo_toml_diff(base: str | None, toml_diff_file: str | None) -> str:
    if toml_diff_file:
        return Path(toml_diff_file).read_text(encoding="utf-8")
    chunks: list[str] = []
    ref = base or resolve_default_base()
    if ref:
        proc = subprocess.run(
            ["git", "diff", "-U0", f"{ref}...HEAD", "--", "Cargo.toml"],
            capture_output=True,
            encoding="utf-8",
            check=False,
        )
        if proc.returncode == 0 and proc.stdout:
            chunks.append(proc.stdout)
    for extra in (["diff", "-U0", "--", "Cargo.toml"], ["diff", "-U0", "--cached", "--", "Cargo.toml"]):
        proc = subprocess.run(["git", *extra], capture_output=True, encoding="utf-8", check=False)
        if proc.returncode == 0 and proc.stdout:
            chunks.append(proc.stdout)
    return "\n".join(chunks)


def classify_cargo_toml_diff(
    diff_text: str,
    ws_names: set[str],
    ext_rev_deps: dict[str, set[str]],
) -> tuple[bool, set[str], bool]:
    """Return (force_all, touched_crates, touched_efb_pin)."""
    if not diff_text.strip():
        return True, set(), False

    touched_crates: set[str] = set()
    touched_efb_pin = False
    key_re = re.compile(r"^([A-Za-z0-9_-]+)\s*=")

    for raw in diff_text.splitlines():
        if raw.startswith(("+++", "---", "@@", "diff ", "index ")):
            continue
        if not raw.startswith(("+", "-")):
            continue
        body = raw[1:].strip()
        if not body or body.startswith("#"):
            continue
        if any(sec in body for sec in NON_CARGO_TOML_SECTIONS):
            return True, set(), False
        m = key_re.match(body)
        if not m:
            return True, set(), False
        key = m.group(1)
        if key == "maplibre":
            touched_efb_pin = True
            touched_crates.update(ext_rev_deps.get("maplibre", set()))
        elif key.startswith("flightdeck") or key in {"aircraft-registry", "icao-fpl"}:
            touched_efb_pin = True
            if key in ws_names:
                touched_crates.add(key)
        elif key.startswith(("flightbag", "airmass", "indicate")):
            touched_efb_pin = True
            dependents = ext_rev_deps.get(key, set())
            if not dependents:
                return True, set(), False
            touched_crates.update(dependents)
        else:
            return True, set(), False

    return False, touched_crates, touched_efb_pin


def is_doc_file(path: str) -> bool:
    return path.startswith(DOC_PREFIXES) or path.endswith(".md")


def is_efb_bridge_file(path: str) -> bool:
    return path == EFB_BRIDGE_PATHS[0] or path.startswith(EFB_BRIDGE_PATHS[1]) or path == EFB_BRIDGE_PATHS[2]


def find_member_for_path(path: str, pkg_dirs: dict[str, str]) -> str | None:
    best_name: str | None = None
    best_len = -1
    for name, rel_dir in pkg_dirs.items():
        if path == rel_dir or path.startswith(rel_dir + "/"):
            if len(rel_dir) > best_len:
                best_name = name
                best_len = len(rel_dir)
    return best_name


def compute_scope(
    repo_root: Path,
    files: list[str],
    base: str | None,
    toml_diff_file: str | None,
) -> dict[str, object]:
    if not files:
        return {
            "mode": "docs",
            "packages": [],
            "efb_bridge": False,
            "sim_maplibre_efb_only": False,
            "reason": "no changed files",
        }

    if all(is_doc_file(f) for f in files):
        return {
            "mode": "docs",
            "packages": [],
            "efb_bridge": False,
            "sim_maplibre_efb_only": False,
            "reason": "documentation-only changes",
        }

    for f in files:
        if f.startswith(ALWAYS_ALL_PREFIXES):
            return {
                "mode": "all",
                "packages": [],
                "efb_bridge": False,
                "sim_maplibre_efb_only": False,
                "reason": f"CI/script file changed: {f}",
            }

    pkg_dirs, rev_deps, ext_rev_deps, efb_crates = load_workspace_graph(repo_root)
    ws_names = set(pkg_dirs.keys())

    has_efb = False
    efb_bridge = False
    touched_non_efb = False
    force_full_sim_maplibre = False
    seed_packages: set[str] = set()
    has_cargo_toml = "Cargo.toml" in files
    has_cargo_lock = "Cargo.lock" in files

    if has_cargo_toml:
        diff_text = collect_cargo_toml_diff(base, toml_diff_file)
        force_all, toml_pkgs, toml_efb = classify_cargo_toml_diff(diff_text, ws_names, ext_rev_deps)
        if force_all:
            return {
                "mode": "all",
                "packages": [],
                "efb_bridge": False,
                "sim_maplibre_efb_only": False,
                "reason": "workspace Cargo.toml change outside scoped sibling/EFB pins",
            }
        has_efb = has_efb or toml_efb
        if "sim-maplibre" in toml_pkgs:
            efb_bridge = True
            # The map engine also draws the ground of the simulator.
            force_full_sim_maplibre = re.search(r"^[+-]maplibre\s*=", diff_text, re.MULTILINE) is not None
        non_efb_toml = {p for p in toml_pkgs if p not in efb_crates and p not in {"sim-maplibre", "simulate", "simulate-app"}}
        if non_efb_toml:
            touched_non_efb = True
        seed_packages.update(toml_pkgs)
    elif has_cargo_lock:
        return {
            "mode": "all",
            "packages": [],
            "efb_bridge": False,
            "sim_maplibre_efb_only": False,
            "reason": "Cargo.lock changed without Cargo.toml diff context",
        }

    for f in files:
        if f in {"Cargo.toml", "Cargo.lock"} or is_doc_file(f):
            continue
        if f.startswith(EFB_DIR_PREFIX):
            has_efb = True
            member = find_member_for_path(f, pkg_dirs)
            if member:
                if member in {"flightdeck-map", "flightdeck-link", "flightdeck-ownship"}:
                    efb_bridge = True
                rev = transitive_closure({member}, rev_deps) - {member}
                for dep in rev:
                    if dep not in efb_crates:
                        seed_packages.add(dep)
            continue
        if is_efb_bridge_file(f):
            has_efb = True
            efb_bridge = True
            seed_packages.add("sim-maplibre")
            continue
        member = find_member_for_path(f, pkg_dirs)
        if member:
            touched_non_efb = True
            seed_packages.add(member)
            closure = transitive_closure({member}, rev_deps)
            if member == "sim-maplibre" or "sim-maplibre" in closure:
                force_full_sim_maplibre = True
            continue
        return {
            "mode": "all",
            "packages": [],
            "efb_bridge": False,
            "sim_maplibre_efb_only": False,
            "reason": f"root/unclassified file changed: {f}",
        }

    all_affected = transitive_closure(seed_packages, rev_deps)
    if has_efb and not touched_non_efb:
        covered = efb_crates if force_full_sim_maplibre else efb_crates | {"sim-maplibre", "simulate", "simulate-app"}
        extra_non_efb = sorted(all_affected - covered)
        return {
            "mode": "efb",
            "packages": extra_non_efb,
            "efb_bridge": efb_bridge,
            "sim_maplibre_efb_only": efb_bridge and not force_full_sim_maplibre,
            "reason": "map engine pin" if force_full_sim_maplibre else "EFB and/or EFB map bridge changes only",
        }

    if not all_affected:
        return {
            "mode": "docs",
            "packages": [],
            "efb_bridge": False,
            "sim_maplibre_efb_only": False,
            "reason": "no Rust packages affected",
        }

    sim_maplibre_efb_only = ("sim-maplibre" in all_affected) and (not force_full_sim_maplibre)
    return {
        "mode": "packages",
        "packages": sorted(all_affected),
        "efb_bridge": efb_bridge,
        "sim_maplibre_efb_only": sim_maplibre_efb_only,
        "reason": "scoped workspace package dependency closure",
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Compute affected CI scope from changed files.")
    parser.add_argument("--base", default=None, help="Git base ref (defaults to origin/main or main)")
    parser.add_argument("--files", nargs="*", default=None, help="Explicit changed file list (for tests)")
    parser.add_argument("--toml-diff-file", default=None, help="Explicit Cargo.toml unified diff file")
    args = parser.parse_args()

    repo_root = Path(__file__).resolve().parent.parent
    files = args.files if args.files is not None else collect_changed_files(args.base)
    result = compute_scope(repo_root, files, args.base, args.toml_diff_file)
    print(json.dumps(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
