#!/usr/bin/env python3
"""PR Diff Parity Linter for the Silent Hill 2 Open Port (AGENTS.md Layer 2).

Audits added lines in `git diff <base>...HEAD` across gameplay/presentation
crates (`sh2-core`, `sh2-audio`, `sh2-renderer`, `sh2-ui`) for:
  1. Uncited numeric `const` declarations missing a binary/design citation.
  2. References to `sh23ds` without a corresponding primary/secondary ground-truth
     citation (`SLUS_202.28`, `SLPM_123.45`, `sh2pc.exe`, or retail asset).
  3. Anti-monolith growth warnings when modified non-data `src/*.rs` files
     exceed 500 LOC.

By default, emits GitHub Actions `::warning::` annotations and exits 0 so
refactors do not false-positive block CI. Pass `--strict` to fail with exit 1
when uncited constants or unverified `sh23ds` references are detected.
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

AUDIT_CRATES = ("sh2-core", "sh2-audio", "sh2-renderer", "sh2-ui")
MAX_RECOMMENDED_LOC = 500

CONST_NUM_RE = re.compile(
    r"^\s*(?:pub(?:\([^)]*\))?\s+)?const\s+([A-Z0-9_]+)\s*:\s*"
    r"(?:f32|f64|i8|i16|i32|i64|isize|u8|u16|u32|u64|usize)\s*=\s*([^;]+);"
)
TRIVIAL_LITERAL_RE = re.compile(r"^-?(?:0|1|0\.0|1\.0)(?:_[a-z0-9]+)?$")
CITATION_RE = re.compile(
    r"(?:0x[0-9a-fA-F]{4,}|SLUS_202\.28|SLPM_123\.45|sh2pc|SH2:EE|"
    r"native-upgrade|derived|PS2|retail|SH2-\d+|Q12|include_bytes!|len\(\))",
    re.IGNORECASE,
)
GROUND_TRUTH_RE = re.compile(
    r"(?:SLUS_202\.28|SLPM_123\.45|sh2pc|0x00[0-9a-fA-F]{6}|retail)",
    re.IGNORECASE,
)
HUNK_RE = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@")


def is_audited_src(rel_path: str) -> bool:
    if not rel_path.endswith(".rs"):
        return False
    parts = rel_path.split("/")
    if len(parts) < 4 or parts[0] != "crates" or parts[1] not in AUDIT_CRATES:
        return False
    if parts[2] != "src":
        return False
    base = parts[-1]
    if "test" in base:
        return False
    return True


def is_data_table_file(rel_path: str) -> bool:
    base = os.path.basename(rel_path)
    return any(tok in base for tok in ("table", "data", "catalog", "lut", "anim_info"))


def resolve_base_ref(repo_root: Path, requested: str | None) -> str:
    if requested:
        return requested
    for candidate in ("origin/main", "main", "HEAD~1"):
        res = subprocess.run(
            ["git", "-C", str(repo_root), "rev-parse", "--verify", "--quiet", candidate],
            capture_output=True,
            text=True,
        )
        if res.returncode == 0:
            return candidate
    return "HEAD"


def parse_added_lines(repo_root: Path, base_ref: str) -> dict[str, set[int]]:
    res = subprocess.run(
        ["git", "-C", str(repo_root), "diff", "--unified=0", f"{base_ref}...HEAD", "--", "crates/"],
        capture_output=True,
        text=True,
        check=True,
    )
    added: dict[str, set[int]] = {}
    current_file: str | None = None
    line_no = 0
    for raw in res.stdout.splitlines():
        if raw.startswith("+++ b/"):
            current_file = raw[6:]
            added.setdefault(current_file, set())
        elif raw.startswith("@@ "):
            m = HUNK_RE.match(raw)
            if m:
                line_no = int(m.group(1))
        elif raw.startswith("+") and not raw.startswith("+++"):
            if current_file is not None:
                added[current_file].add(line_no)
            line_no += 1
    return added


def emit_warning(rel_path: str, line_no: int, message: str, github_actions: bool) -> None:
    if github_actions:
        print(f"::warning file={rel_path},line={line_no}::{message}")
    else:
        print(f"[PARITY WARN] {rel_path}:{line_no}: {message}")


def find_cfg_test_line(lines: list[str]) -> int:
    for idx, line in enumerate(lines, start=1):
        if "#[cfg(test)]" in line:
            return idx
    return len(lines) + 1


def main() -> int:
    parser = argparse.ArgumentParser(description="Audit PR diff for 1:1 parity guardrails.")
    parser.add_argument("--base", default=None, help="Git base ref (default: origin/main)")
    parser.add_argument(
        "--strict",
        action="store_true",
        help="Exit non-zero if uncited constants or unverified sh23ds refs are found",
    )
    args = parser.parse_args()

    repo_root = Path(__file__).resolve().parent.parent
    base_ref = resolve_base_ref(repo_root, args.base)
    github_actions = os.environ.get("GITHUB_ACTIONS") == "true"

    added_by_file = parse_added_lines(repo_root, base_ref)
    audited_files = sorted(f for f in added_by_file if is_audited_src(f) and added_by_file[f])

    uncited_consts = 0
    unverified_sh23ds = 0
    monolith_warnings = 0

    for rel_path in audited_files:
        full_path = repo_root / rel_path
        if not full_path.is_file():
            continue
        lines = full_path.read_text(encoding="utf-8", errors="ignore").splitlines()
        test_start = find_cfg_test_line(lines)

        if not is_data_table_file(rel_path) and len(lines) > MAX_RECOMMENDED_LOC:
            monolith_warnings += 1
            emit_warning(
                rel_path,
                1,
                f"Anti-monolith guardrail: {rel_path} has {len(lines)} LOC (> {MAX_RECOMMENDED_LOC}); "
                "consider splitting into submodules (AGENTS.md §2).",
                github_actions,
            )

        for line_no in sorted(added_by_file[rel_path]):
            if line_no >= test_start or line_no < 1 or line_no > len(lines):
                continue
            line = lines[line_no - 1]
            ctx_start = max(0, line_no - 9)
            ctx_end = min(len(lines), line_no + 2)
            window = "\n".join(lines[ctx_start:ctx_end])

            m = CONST_NUM_RE.match(line)
            if m:
                const_name, raw_val = m.group(1), m.group(2).strip()
                if not TRIVIAL_LITERAL_RE.match(raw_val) and not CITATION_RE.search(window):
                    uncited_consts += 1
                    emit_warning(
                        rel_path,
                        line_no,
                        f"Uncited numeric constant `{const_name}` — add a nearby `///` citation "
                        "(e.g. SLUS_202.28 / sh2pc.exe hex address, derived formula, or native-upgrade note).",
                        github_actions,
                    )

            if "sh23ds" in line.lower() and not GROUND_TRUTH_RE.search(window):
                unverified_sh23ds += 1
                emit_warning(
                    rel_path,
                    line_no,
                    "Reference to `sh23ds` without a nearby SLUS_202.28 / SLPM_123.45 / sh2pc.exe "
                    "ground-truth citation (AGENTS.md §3.3).",
                    github_actions,
                )

    print(
        f"Parity diff audit ({base_ref}...HEAD): checked {len(audited_files)} src file(s) | "
        f"uncited_consts={uncited_consts}, unverified_sh23ds={unverified_sh23ds}, "
        f"monolith_warnings={monolith_warnings}"
    )

    if args.strict and (uncited_consts > 0 or unverified_sh23ds > 0):
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
