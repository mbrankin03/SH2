#!/usr/bin/env python3
"""Static CI gate: detect orphaned `sh2-core` parity helpers with zero runtime callers (`SH2-293`).

Scans `crates/sh2-core/src/{lighting/fixes,cutscene/stage_fixes,effects}` plus any paths/items
configured in `scripts/data/parity_wiring_manifest.toml` or tagged with `// @parity_wired`.

Performs transitive call-graph reachability from consumer crates (`sh2-app`, `sh2-renderer`,
`sh2-audio`, `sh2-ui`, `sh2-debug`) into `sh2-core`, stripping `#[cfg(test)]` blocks,
`tests.rs` files, comments, string/char literals, and `use`/`pub use` re-exports so test-only
or re-export-only symbols cannot falsely pass. Methods inside `impl TypeName` are owned strictly
by `TypeName` (never by bare method names like `new`/`update`/`step`) so unrelated consumer
calls cannot mask orphaned controllers.
"""

from __future__ import annotations

import argparse
import os
import re
import sys
from collections import deque
from dataclasses import dataclass
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:  # Python 3.10 fallback (e.g. Ubuntu 22.04 self-hosted runners)
    import tomli as tomllib  # type: ignore[no-redef]

from _parity_lexer import (
    is_test_rs_file,
    sanitize_non_test_code,
    strip_cfg_test_items,
    strip_comments_and_strings,
)

DEFAULT_MANIFEST_REL = Path("scripts/data/parity_wiring_manifest.toml")
DEFAULT_SCAN_PATHS = (
    "crates/sh2-core/src/lighting/fixes",
    "crates/sh2-core/src/cutscene/stage_fixes",
    "crates/sh2-core/src/effects",
)
DEFAULT_CONSUMER_CRATES = (
    "sh2-app",
    "sh2-renderer",
    "sh2-audio",
    "sh2-ui",
    "sh2-debug",
)

IDENT_RE = re.compile(r"\b([A-Za-z_][A-Za-z0-9_]*)\b")
PARITY_TAG_RE = re.compile(r"@parity_wired\b")
PUB_FN_RE = re.compile(
    r"^\s*pub(?:\([^)]*\))?\s+(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)\b"
)
PUB_ITEM_RE = re.compile(
    r"^\s*pub(?:\([^)]*\))?\s+(?:(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?fn|struct|enum)\s+([A-Za-z_][A-Za-z0-9_]*)\b"
)
IMPL_RE = re.compile(
    r"\bimpl(?:<[^>]*>)?\s+(?:[A-Za-z0-9_:]+\s+for\s+)?([A-Za-z_][A-Za-z0-9_]*)"
)


@dataclass(frozen=True)
class AuditedSymbol:
    name: str
    rel_file: str
    line: int
    source: str  # "scan_path" | "tag" | "manifest"


@dataclass(frozen=True)
class AllowlistEntry:
    symbol: str
    file: str
    jira: str
    reason: str


def collect_audited_symbols(
    repo_root: Path,
    scan_paths: list[str],
    required_items: list[tuple[str, str]],
) -> list[AuditedSymbol]:
    """Collects top-level `pub fn` items in scan paths, `@parity_wired` items, and manifest items."""
    found: dict[tuple[str, str], AuditedSymbol] = {}
    core_src = repo_root / "crates" / "sh2-core" / "src"
    scan_abs = [(repo_root / p).resolve() for p in scan_paths]

    def in_scan_paths(path: Path) -> bool:
        rp = path.resolve()
        return any(rp == sp or sp in rp.parents for sp in scan_abs)

    for rs_file in sorted(core_src.rglob("*.rs")):
        if is_test_rs_file(rs_file):
            continue
        raw = rs_file.read_text(encoding="utf-8", errors="ignore")
        rel = rs_file.relative_to(repo_root).as_posix()
        no_tests = strip_cfg_test_items(strip_comments_and_strings(raw))
        raw_lines = raw.splitlines()
        code_lines = no_tests.splitlines()

        in_scan = in_scan_paths(rs_file)
        brace_depth = 0
        tag_window = 0

        for idx, code_line in enumerate(code_lines, start=1):
            raw_line = raw_lines[idx - 1] if idx - 1 < len(raw_lines) else ""
            if PARITY_TAG_RE.search(raw_line):
                tag_window = 6

            if tag_window > 0:
                m_item = PUB_ITEM_RE.match(code_line)
                if m_item:
                    sym = m_item.group(1)
                    found.setdefault((rel, sym), AuditedSymbol(sym, rel, idx, "tag"))
                    tag_window = 0
                elif code_line.strip() and not code_line.lstrip().startswith("#["):
                    tag_window -= 1

            if in_scan and brace_depth == 0:
                m_fn = PUB_FN_RE.match(code_line)
                if m_fn:
                    sym = m_fn.group(1)
                    found.setdefault((rel, sym), AuditedSymbol(sym, rel, idx, "scan_path"))

            brace_depth = max(0, brace_depth + code_line.count("{") - code_line.count("}"))

    for rel_file, sym_name in required_items:
        p = repo_root / rel_file
        line_no = 1
        if p.is_file():
            for idx, line in enumerate(
                p.read_text(encoding="utf-8", errors="ignore").splitlines(), 1
            ):
                if re.search(rf"\b(?:fn|struct|enum)\s+{re.escape(sym_name)}\b", line):
                    line_no = idx
                    break
        found.setdefault(
            (rel_file, sym_name), AuditedSymbol(sym_name, rel_file, line_no, "manifest")
        )

    return sorted(found.values(), key=lambda s: (s.rel_file, s.line, s.name))


def build_core_call_graph(repo_root: Path) -> dict[str, set[str]]:
    """Builds `caller_symbol -> {referenced_identifiers}` across non-test `sh2-core/src/`.

    Free functions are keyed by `fn_name`. Methods inside `impl TypeName` are keyed strictly by
    `TypeName` (never bare `fn_name`) so generic method names like `new`/`update`/`step` called
    on unrelated types in consumer crates cannot falsely satisfy reachability.
    """
    graph: dict[str, set[str]] = {}
    core_src = repo_root / "crates" / "sh2-core" / "src"

    for rs_file in sorted(core_src.rglob("*.rs")):
        if is_test_rs_file(rs_file):
            continue
        code = sanitize_non_test_code(rs_file.read_text(encoding="utf-8", errors="ignore"))
        n = len(code)
        i = 0
        brace_depth = 0
        impl_stack: list[tuple[int, str]] = []

        while i < n:
            if code[i] == "{":
                brace_depth += 1
                i += 1
                continue
            if code[i] == "}":
                brace_depth = max(0, brace_depth - 1)
                while impl_stack and impl_stack[-1][0] > brace_depth:
                    impl_stack.pop()
                i += 1
                continue

            # Detect `impl ... TypeName {`
            if code.startswith("impl", i) and (
                i == 0 or not (code[i - 1].isalnum() or code[i - 1] == "_")
            ):
                brace_pos = code.find("{", i)
                semi_pos = code.find(";", i)
                if brace_pos != -1 and (semi_pos == -1 or brace_pos < semi_pos):
                    m_impl = IMPL_RE.match(code[i:brace_pos])
                    if m_impl:
                        impl_stack.append((brace_depth + 1, m_impl.group(1)))
                        brace_depth += 1
                        i = brace_pos + 1
                        continue

            # Detect `fn name(...) { body }`
            if code.startswith("fn", i) and (
                i == 0 or not (code[i - 1].isalnum() or code[i - 1] == "_")
            ):
                if i + 2 < n and code[i + 2].isspace():
                    m_fn = re.match(r"fn\s+([A-Za-z_][A-Za-z0-9_]*)\b", code[i:])
                    if m_fn:
                        fn_name = m_fn.group(1)
                        k = i + m_fn.end()
                        p_depth = 0
                        b_depth = 0
                        brace_pos = -1
                        while k < n:
                            ch = code[k]
                            if ch == "(":
                                p_depth += 1
                            elif ch == ")":
                                p_depth = max(0, p_depth - 1)
                            elif ch == "[":
                                b_depth += 1
                            elif ch == "]":
                                b_depth = max(0, b_depth - 1)
                            elif p_depth == 0 and b_depth == 0:
                                if ch == "{":
                                    brace_pos = k
                                    break
                                if ch == ";":
                                    break
                            k += 1
                        if brace_pos != -1:
                            depth = 1
                            j = brace_pos + 1
                            while j < n and depth > 0:
                                if code[j] == "{":
                                    depth += 1
                                elif code[j] == "}":
                                    depth -= 1
                                j += 1
                            body = code[brace_pos + 1 : max(brace_pos + 1, j - 1)]
                            idents = set(IDENT_RE.findall(body))
                            idents.discard(fn_name)
                            owner = impl_stack[-1][1] if impl_stack else fn_name
                            graph.setdefault(owner, set()).update(idents)
                            i = j
                            continue
            i += 1
    return graph


def collect_consumer_identifiers(repo_root: Path, consumer_crates: list[str]) -> set[str]:
    """Collects all identifiers referenced in non-test, non-`use` consumer crate `src/` files."""
    seeds: set[str] = set()
    for crate in consumer_crates:
        src_dir = repo_root / "crates" / crate / "src"
        if not src_dir.is_dir():
            continue
        for rs_file in src_dir.rglob("*.rs"):
            if is_test_rs_file(rs_file):
                continue
            code = sanitize_non_test_code(rs_file.read_text(encoding="utf-8", errors="ignore"))
            seeds.update(IDENT_RE.findall(code))
    return seeds


def compute_reachable(seeds: set[str], core_graph: dict[str, set[str]]) -> set[str]:
    """BFS transitive reachability from consumer-crate identifiers through `sh2-core`."""
    visited = set(seeds)
    queue: deque[str] = deque(seeds)
    while queue:
        cur = queue.popleft()
        for nxt in core_graph.get(cur, ()):
            if nxt not in visited:
                visited.add(nxt)
                queue.append(nxt)
    return visited


def load_manifest(
    manifest_path: Path,
) -> tuple[list[str], list[str], list[tuple[str, str]], list[AllowlistEntry]]:
    if not manifest_path.is_file():
        return list(DEFAULT_SCAN_PATHS), list(DEFAULT_CONSUMER_CRATES), [], []
    data = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
    scan_paths = list(data.get("scan_paths", DEFAULT_SCAN_PATHS))
    consumers = list(data.get("consumer_crates", DEFAULT_CONSUMER_CRATES))
    required_items = [
        (item["file"], item["symbol"]) for item in data.get("required_items", [])
    ]
    allowlist = [
        AllowlistEntry(
            symbol=e["symbol"],
            file=e["file"],
            jira=e.get("jira", ""),
            reason=e.get("reason", ""),
        )
        for e in data.get("allowlist", [])
    ]
    return scan_paths, consumers, required_items, allowlist


def run_check(
    repo_root: Path,
    manifest_path: Path,
    report_only: bool = False,
    github_actions: bool = False,
) -> int:
    scan_paths, consumers, required_items, allowlist = load_manifest(manifest_path)
    audited = collect_audited_symbols(repo_root, scan_paths, required_items)
    core_graph = build_core_call_graph(repo_root)
    seeds = collect_consumer_identifiers(repo_root, consumers)
    reachable = compute_reachable(seeds, core_graph)

    audited_by_key = {(s.rel_file, s.name): s for s in audited}
    allow_by_key = {(a.file, a.symbol): a for a in allowlist}

    orphaned_unallowed: list[AuditedSymbol] = []
    orphaned_allowed: list[tuple[AuditedSymbol, AllowlistEntry]] = []
    stale_wired: list[AllowlistEntry] = []
    stale_missing: list[AllowlistEntry] = []

    for sym in audited:
        key = (sym.rel_file, sym.name)
        if sym.name not in reachable:
            if key in allow_by_key:
                orphaned_allowed.append((sym, allow_by_key[key]))
            else:
                orphaned_unallowed.append(sym)

    for key, entry in allow_by_key.items():
        if key not in audited_by_key:
            stale_missing.append(entry)
        elif entry.symbol in reachable:
            stale_wired.append(entry)

    wired_count = len(audited) - len(orphaned_unallowed) - len(orphaned_allowed)
    print(
        f"Parity wiring check: {len(audited)} audited symbols "
        f"({wired_count} wired, {len(orphaned_allowed)} allowlisted, "
        f"{len(orphaned_unallowed)} orphaned, "
        f"{len(stale_wired) + len(stale_missing)} stale allowlist)"
    )

    if report_only:
        for sym in orphaned_unallowed:
            print(f"  ORPHANED: {sym.rel_file}:{sym.line} `{sym.name}`")
        for sym, entry in orphaned_allowed:
            print(f"  ALLOWLISTED ({entry.jira}): {sym.rel_file}:{sym.line} `{sym.name}`")
        return 0

    failed = False
    for sym in orphaned_unallowed:
        failed = True
        msg = (
            f"Orphaned parity helper `{sym.name}` has 0 non-test callers in consumer crates "
            f"({', '.join(consumers)}). Wire it at runtime or document a Jira-tracked allowlist "
            f"entry in {DEFAULT_MANIFEST_REL.as_posix()}."
        )
        if github_actions:
            print(f"::error file={sym.rel_file},line={sym.line}::{msg}")
        else:
            print(f"[ERROR] {sym.rel_file}:{sym.line}: {msg}")

    for entry in stale_wired:
        failed = True
        msg = (
            f"Stale allowlist entry `{entry.symbol}` ({entry.file}, {entry.jira}) is now wired! "
            f"Remove it from {DEFAULT_MANIFEST_REL.as_posix()}."
        )
        if github_actions:
            print(f"::error file={DEFAULT_MANIFEST_REL.as_posix()}::{msg}")
        else:
            print(f"[ERROR] {msg}")

    for entry in stale_missing:
        failed = True
        msg = (
            f"Stale allowlist entry `{entry.symbol}` ({entry.file}, {entry.jira}) no longer exists. "
            f"Remove or update it in {DEFAULT_MANIFEST_REL.as_posix()}."
        )
        if github_actions:
            print(f"::error file={DEFAULT_MANIFEST_REL.as_posix()}::{msg}")
        else:
            print(f"[ERROR] {msg}")

    return 1 if failed else 0


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Verify sh2-core parity helpers are wired into runtime consumer crates."
    )
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Repository root path",
    )
    parser.add_argument(
        "--manifest",
        type=Path,
        default=None,
        help=f"Path to manifest TOML (default: <repo>/{DEFAULT_MANIFEST_REL.as_posix()})",
    )
    parser.add_argument(
        "--report",
        action="store_true",
        help="Print discovered orphaned/allowlisted symbols and exit 0",
    )
    args = parser.parse_args()
    repo_root = args.repo_root.resolve()
    manifest_path = (
        args.manifest.resolve() if args.manifest else (repo_root / DEFAULT_MANIFEST_REL)
    )
    gh = os.environ.get("GITHUB_ACTIONS", "").lower() == "true"
    return run_check(repo_root, manifest_path, report_only=args.report, github_actions=gh)


if __name__ == "__main__":
    sys.exit(main())
