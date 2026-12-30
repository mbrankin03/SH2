#!/usr/bin/env python3
"""PR Diff Parity Linter for the Silent Hill 2 Open Port (AGENTS.md Layer 2).

Audits added lines in `git diff <base>...HEAD` across production crates
(`sh2-assets`, `sh2-core`, `sh2-audio`, `sh2-renderer`, `sh2-ui`, `sh2-app`) for:
  1. Uncited numeric Rust `const` / `static` and WGSL `const` / `override` declarations
     missing a binary/decomp citation (or explicit `native-upgrade` / `math-derived` /
     `non-binary` tag). Bare Jira ticket keys (e.g. `SH2-123`) are NOT accepted as citations.
  2. References to `sh23ds` without a corresponding primary/secondary ground-truth
     citation (`SLUS_202.28`, `SLPM_123.45`, `sh2pc.exe`, or retail asset).
  3. SH2:EE enhancement patch leaks (`SH2EE_*`, `ChainsawSoundFix`) inside pure
     `sh2-assets` binary parsers (enhancements must live behind an Options toggle
     in `sh2-core`/`sh2-audio`/`sh2-renderer`, never mutate parsed binary data).
  4. Anti-monolith growth warnings when modified non-data `src/*.rs` or `src/*.wgsl`
     files exceed 500 LOC.

Pass `--strict` (enabled in CI for PRs) to fail with exit 1 when uncited
constants, unverified `sh23ds` references, or `sh2-assets` SH2:EE leaks are found.
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

AUDIT_CRATES = (
    "sh2-assets",
    "sh2-core",
    "sh2-audio",
    "sh2-renderer",
    "sh2-ui",
    "sh2-app",
)
MAX_RECOMMENDED_LOC = 500

# Developer/QA/debug-only subtrees exempt from strict retail binary citation checks.
EXEMPT_PREFIXES = (
    "crates/sh2-app/src/synthetic_geometry/",
    "crates/sh2-app/src/stage_sweep/",
    "crates/sh2-app/src/rooms/audio_room.rs",
    "crates/sh2-app/src/rooms/horror_triggers_room/",
    "crates/sh2-app/src/bug_reporter_hud/",
    "crates/sh2-app/src/playtest_hud.rs",
    "crates/sh2-ui/src/dev_console.rs",
    "crates/sh2-ui/src/playtest_overlay.rs",
    "crates/sh2-ui/src/photo_mode/",
    "crates/sh2-ui/src/menu/test_rooms.rs",
)

CONST_NUM_RE = re.compile(
    r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:const|static)\s+([A-Z0-9_]+)\s*:\s*"
    r"(?:f32|f64|i8|i16|i32|i64|isize|u8|u16|u32|u64|usize)\s*=\s*([^;]+);"
)
# Optional `@id(N)` attribute on WGSL `override`, typed scalar or type-inferred numeric literal.
# Conservative trivial literals (`0.0e0`, `1.`, `.5`, `0x0u` flagged; uppercase `U`/`I`/`F`/`H`
# rejected per WGSL 1.0) are intentional.
WGSL_CONST_NUM_RE = re.compile(
    r"^\s*(?:@id\(\s*(?:0[xX][0-9a-fA-F]+|\d+)[ui]?\s*\)\s*)?(?:const|override)\s+"
    r"([A-Za-z_][A-Za-z0-9_]*)"
    r"(?:\s*:\s*(?:f32|f16|i32|u32)\s*=\s*([^;]+)"
    r"|\s*=\s*((?:[-~(]\s*)*(?:0[xX][0-9a-fA-F]+|\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?[uifh]?"
    r"(?:\s*(?:[-+*/%&|^)]|<<|>>)[^;]*)?)\s*);"
)
TRIVIAL_LITERAL_RE = re.compile(r"^-?(?:0|1|2|0\.0|0\.5|1\.0|2\.0)(?:_[a-z0-9]+)?$")
WGSL_TRIVIAL_LITERAL_RE = re.compile(r"^-?(?:0|1|2|0\.0|0\.5|1\.0|2\.0)[uifh]?$")
CITATION_RE = re.compile(
    r"(?:0x[0-9a-fA-F]{4,}|SLUS_202\.28|SLPM_123\.45|sh2pc|SH2:EE|DWARF|"
    r"docs/decomp|native-upgrade|math-derived|non-binary|derived|retail|"
    r"\.(?:cld|cam|map|mdl|anm|fcl|tex|mes|cls|dds|sdm|aix|kg1|bik)\b|sddata|"
    r"Q12|wgpu|alignment|std::f(?:32|64)::consts|include_bytes!|len\(\))",
    re.IGNORECASE,
)
GROUND_TRUTH_RE = re.compile(
    r"(?:SLUS_202\.28|SLPM_123\.45|sh2pc|0x00[0-9a-fA-F]{6}|retail)",
    re.IGNORECASE,
)
ASSETS_SH2EE_LEAK_RE = re.compile(
    r"(?:\bSH2EE_[A-Z0-9_]+|\bChainsawSoundFix\b|\bsh2ee_fix\b)",
)
HUNK_RE = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@")


@dataclass
class Finding:
    kind: str  # "uncited_const" | "unverified_sh23ds" | "assets_sh2ee_leak" | "monolith"
    rel_path: str
    line_no: int
    message: str


def is_audited_src(rel_path: str) -> bool:
    if not rel_path.endswith((".rs", ".wgsl")):
        return False
    parts = rel_path.split("/")
    if len(parts) < 4 or parts[0] != "crates" or parts[1] not in AUDIT_CRATES:
        return False
    if parts[2] != "src":
        return False
    if any(rel_path.startswith(prefix) for prefix in EXEMPT_PREFIXES):
        return False
    base = parts[-1]
    if (
        base == "tests.rs"
        or base.startswith("tests_")
        or base.endswith("_tests.rs")
        or base.endswith("_test.rs")
        or "/tests/" in rel_path
    ):
        return False
    return True


def is_data_table_file(rel_path: str) -> bool:
    if not rel_path.endswith(".rs"):
        return False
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


def emit_diagnostic(
    rel_path: str,
    line_no: int,
    message: str,
    *,
    github_actions: bool,
    is_error: bool,
) -> None:
    if github_actions:
        level = "error" if is_error else "warning"
        print(f"::{level} file={rel_path},line={line_no}::{message}")
    else:
        tag = "PARITY ERROR" if is_error else "PARITY WARN"
        print(f"[{tag}] {rel_path}:{line_no}: {message}")


INLINE_MOD_RE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+[a-zA-Z_][a-zA-Z0-9_]*\s*\{")


def find_cfg_test_line(lines: list[str]) -> int:
    """Return 1-based line of the first inline `#[cfg(test)] mod <name> {` block, or len+1."""
    n = len(lines)
    for idx, line in enumerate(lines, start=1):
        if "#[cfg(test)]" not in line:
            continue
        # Only treat `#[cfg(test)]` as the start of an inline test section when
        # followed (within 3 lines, skipping attributes/blank lines) by `mod <ident> {`.
        # This avoids blinding the linter on files that put `#[cfg(test)] mod tests;`
        # or `#[cfg(test)] pub(crate) use ...;` near the top of the file.
        for probe in range(idx, min(n, idx + 4)):
            stripped = lines[probe].strip()
            if not stripped or stripped.startswith("#[") or stripped.startswith("//"):
                continue
            if INLINE_MOD_RE.match(stripped):
                return idx
            break
    return n + 1


def scan_wgsl_lines(lines: list[str]) -> list[tuple[str, str]]:
    """Scan WGSL lines honoring WGSL §2.3 nested/multiline `/* ... */` and `//` comments.

    Returns `(code_only_line, comment_text)` per input line.
    """
    result: list[tuple[str, str]] = []
    block_depth = 0
    for line in lines:
        code: list[str] = []
        comments: list[str] = []
        i = 0
        n = len(line)
        while i < n:
            two = line[i : i + 2]
            if block_depth == 0:
                if two == "//":
                    if comments:
                        comments.append(" ")
                    comments.append(line[i:])
                    break
                if two == "/*":
                    block_depth += 1
                    code.append(" ")
                    if comments:
                        comments.append(" ")
                    comments.append("/*")
                    i += 2
                    continue
                code.append(line[i])
                i += 1
            else:
                if two == "/*":
                    block_depth += 1
                    comments.append("/*")
                    i += 2
                elif two == "*/":
                    block_depth -= 1
                    comments.append("*/")
                    i += 2
                else:
                    comments.append(line[i])
                    i += 1
        result.append(("".join(code), "".join(comments)))
    return result


def audit_file_lines(
    rel_path: str,
    lines: list[str],
    added_line_nos: set[int],
) -> list[Finding]:
    """Audit added lines in a single Rust or WGSL source file and return structured findings."""
    findings: list[Finding] = []
    is_wgsl = rel_path.endswith(".wgsl")
    wgsl_scanned = scan_wgsl_lines(lines) if is_wgsl else None
    test_start = len(lines) + 1 if is_wgsl else find_cfg_test_line(lines)
    const_re = WGSL_CONST_NUM_RE if is_wgsl else CONST_NUM_RE
    trivial_re = WGSL_TRIVIAL_LITERAL_RE if is_wgsl else TRIVIAL_LITERAL_RE
    comment_prefix = "//" if is_wgsl else "///"
    header_window = "\n".join(lines[:25])
    data_table_cited = is_data_table_file(rel_path) and bool(CITATION_RE.search(header_window))
    is_assets_format = rel_path.startswith("crates/sh2-assets/src/formats/")

    if not is_data_table_file(rel_path) and len(lines) > MAX_RECOMMENDED_LOC:
        findings.append(
            Finding(
                kind="monolith",
                rel_path=rel_path,
                line_no=1,
                message=(
                    f"Anti-monolith guardrail: {rel_path} has {len(lines)} LOC "
                    f"(> {MAX_RECOMMENDED_LOC}); consider splitting into submodules (AGENTS.md §2)."
                ),
            )
        )

    for line_no in sorted(added_line_nos):
        if line_no >= test_start or line_no < 1 or line_no > len(lines):
            continue
        line = lines[line_no - 1]
        ctx_start = max(0, line_no - 9)
        ctx_end = min(len(lines), line_no + 2)
        window = "\n".join(lines[ctx_start:ctx_end])

        # Exclude the constant declaration's own code RHS from citation matching so a hex
        # literal like `const FOO: u32 = 0x12345;` cannot self-cite; keep inline comments.
        # For WGSL, `const_window` reads comment text only across context lines so prior-line
        # RHS hex literals cannot leak as citations either.
        if wgsl_scanned is not None:
            const_code = wgsl_scanned[line_no - 1][0]
            const_window = "\n".join(c for _, c in wgsl_scanned[ctx_start:line_no])
        else:
            const_code = line
            inline_comment = line.split("//", 1)[1] if "//" in line else ""
            const_window = "\n".join(lines[ctx_start : line_no - 1]) + "\n" + inline_comment

        m = const_re.match(const_code)
        if m:
            const_name = m.group(1)
            raw_val = (m.group(2) if is_wgsl and m.group(2) is not None else m.group(3 if is_wgsl else 2)).strip()
            if (
                not trivial_re.match(raw_val)
                and not data_table_cited
                and not CITATION_RE.search(const_window)
            ):
                findings.append(
                    Finding(
                        kind="uncited_const",
                        rel_path=rel_path,
                        line_no=line_no,
                        message=(
                            f"Uncited numeric constant `{const_name}` — add a nearby `{comment_prefix}` citation "
                            "(e.g. SLUS_202.28 / sh2pc.exe hex address, `math-derived`, or `native-upgrade` note). "
                            "Bare Jira keys do not satisfy AGENTS.md §3."
                        ),
                    )
                )

        if "sh23ds" in line.lower() and not GROUND_TRUTH_RE.search(window):
            findings.append(
                Finding(
                    kind="unverified_sh23ds",
                    rel_path=rel_path,
                    line_no=line_no,
                    message=(
                        "Reference to `sh23ds` without a nearby SLUS_202.28 / SLPM_123.45 / sh2pc.exe "
                        "ground-truth citation (AGENTS.md §3.3)."
                    ),
                )
            )

        if is_assets_format and ASSETS_SH2EE_LEAK_RE.search(line):
            findings.append(
                Finding(
                    kind="assets_sh2ee_leak",
                    rel_path=rel_path,
                    line_no=line_no,
                    message=(
                        "SH2:EE patch symbol/constant inside pure `sh2-assets` parser — "
                        "gate enhancements in `sh2-core`/`sh2-audio`/`sh2-renderer` behind an Options toggle "
                        "so strict Vanilla PS2/PC mode is unaffected (AGENTS.md §3.4)."
                    ),
                )
            )

    return findings


def main() -> int:
    parser = argparse.ArgumentParser(description="Audit PR diff for 1:1 parity guardrails.")
    parser.add_argument("--base", default=None, help="Git base ref (default: origin/main)")
    parser.add_argument(
        "--strict",
        action="store_true",
        help="Exit non-zero if uncited constants, unverified sh23ds refs, or sh2-assets SH2:EE leaks are found",
    )
    args = parser.parse_args()

    repo_root = Path(__file__).resolve().parent.parent
    base_ref = resolve_base_ref(repo_root, args.base)
    github_actions = os.environ.get("GITHUB_ACTIONS") == "true"

    added_by_file = parse_added_lines(repo_root, base_ref)
    audited_files = sorted(f for f in added_by_file if is_audited_src(f) and added_by_file[f])

    all_findings: list[Finding] = []
    for rel_path in audited_files:
        full_path = repo_root / rel_path
        if not full_path.is_file():
            continue
        lines = full_path.read_text(encoding="utf-8", errors="ignore").splitlines()
        all_findings.extend(audit_file_lines(rel_path, lines, added_by_file[rel_path]))

    for f in all_findings:
        is_blocking = args.strict and f.kind != "monolith"
        emit_diagnostic(
            f.rel_path,
            f.line_no,
            f.message,
            github_actions=github_actions,
            is_error=is_blocking,
        )

    uncited_consts = sum(1 for f in all_findings if f.kind == "uncited_const")
    unverified_sh23ds = sum(1 for f in all_findings if f.kind == "unverified_sh23ds")
    assets_sh2ee_leaks = sum(1 for f in all_findings if f.kind == "assets_sh2ee_leak")
    monolith_warnings = sum(1 for f in all_findings if f.kind == "monolith")

    print(
        f"Parity diff audit ({base_ref}...HEAD): checked {len(audited_files)} src file(s) | "
        f"uncited_consts={uncited_consts}, unverified_sh23ds={unverified_sh23ds}, "
        f"assets_sh2ee_leaks={assets_sh2ee_leaks}, monolith_warnings={monolith_warnings}"
    )

    if args.strict and (uncited_consts > 0 or unverified_sh23ds > 0 or assets_sh2ee_leaks > 0):
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
