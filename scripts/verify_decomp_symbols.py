#!/usr/bin/env python3
"""Decomp Symbol-Address & Binary-Table Verifier for Silent Hill 2 Open Port.

Cross-checks `0x00XXXXXX` code addresses cited in Rust doc comments (`///`, `//!`)
and WGSL comments (`//`) across `crates/` against either:
  - The committed address-only binary range map (`scripts/data/code_ranges.bin`,
    containing sorted `(u32 addr, u32 size)` pairs for `SLUS_202.28`, `SLPM_123.45`,
    `sh2pc.exe` function entries, and validated `sh2pc.exe` non-padding `.text` code runs
    with zero symbol names or executable bytes), OR
  - Full Ghidra-exported `INDEX.tsv` tables (`--decomp-dir` / `SH2_DECOMP_DIR`, paired with
    `--sh2pc-exe` for byte-level `.text` validation under `--strict`).

Also verifies all `include_bytes!` embedded binary data tables are present and non-empty.

Usage:
    # Full repo audit using committed address-only range map:
    python3 scripts/verify_decomp_symbols.py --strict

    # PR diff audit (checks only newly added doc-comment lines, emits GH annotations):
    python3 scripts/verify_decomp_symbols.py --diff-base origin/main --strict

    # Regenerate scripts/data/code_ranges.bin from local docs/decomp/ and sh2pc.exe:
    python3 scripts/verify_decomp_symbols.py \\
        --decomp-dir /path/to/docs/decomp \\
        --sh2pc-exe /path/to/sh2pc.exe \\
        --generate-ranges scripts/data/code_ranges.bin
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field
import hashlib
import os
import re
import subprocess
import sys
from pathlib import Path

_SCRIPT_DIR = str(Path(__file__).resolve().parent)
if _SCRIPT_DIR not in sys.path:
    sys.path.insert(0, _SCRIPT_DIR)

from decomp_range_map import (  # noqa: E402
    DEFAULT_RANGES_REL,
    PC_STAGE_INDIRECT_MAX,
    PC_STAGE_INDIRECT_MIN,
    PC_TEXT_MAX,
    PC_TEXT_MIN,
    PS2_RODATA_MAX,
    PS2_TEXT_MAX,
    PS2_TEXT_MIN,
    SymbolIndex,
    extract_pc_code_runs,
    load_range_map,
    write_range_map,
)


@dataclass(frozen=True)
class NonCodeLiteralRule:
    """Context-scoped allowlist rule for a non-code `0x00XXXXXX` magic/tint literal."""

    description: str
    allowed_files: frozenset[str]
    context_re: re.Pattern[str]


# Verified non-code `0x00XXXXXX` hex literals that fall inside `PC_TEXT_MIN..PC_TEXT_MAX`.
# Each rule is strictly scoped by repository-relative file path and local literal context so
# fabricated code citations reusing the same numeric value are still rejected as `pc_unmapped`.
NON_CODE_HEX_LITERALS: dict[int, NonCodeLiteralRule] = {
    # Note: `0x004e4942` is also a real non-padding code byte (`0xeb`) in `sh2pc.exe`, so
    # scoping to the GLB chunk magic comment prevents masking any future code citation there.
    0x004E_4942: NonCodeLiteralRule(
        description='GLB chunk type magic "BIN\\0"',
        allowed_files=frozenset({"crates/sh2-assets/src/formats/glb/mod.rs"}),
        context_re=re.compile(r'GLB\s+BIN\s+chunk.*?"BIN\\0"`?\s*=\s*`?0x004E4942`?', re.IGNORECASE),
    ),
    0x0060_6080: NonCodeLiteralRule(
        description="PS2 GS RGBAQ tint Blue (verified 0xCC padding in sh2pc.exe .text)",
        allowed_files=frozenset(
            {
                "crates/sh2-core/src/world/elevator_panel.rs",
                "crates/sh2-ui/src/puzzle_hud/cursor.rs",
            }
        ),
        context_re=re.compile(r"(?:Blue\s*\(`?0x00606080`?|`?0x00606080`?\s+Blue)", re.IGNORECASE),
    ),
    0x0060_8060: NonCodeLiteralRule(
        description="PS2 GS RGBAQ tint Green (verified 0xCC padding in sh2pc.exe .text)",
        allowed_files=frozenset(
            {
                "crates/sh2-core/src/world/elevator_panel.rs",
                "crates/sh2-ui/src/puzzle_hud/cursor.rs",
                "crates/sh2-ui/src/puzzle_hud/overlays.rs",
            }
        ),
        context_re=re.compile(
            r"(?:Green\s*\(`?0x00608060`?|Green\s+tint\s+`?0x00608060`?|`?0x00608060`?\s+Green)",
            re.IGNORECASE,
        ),
    ),
}

DOC_ADDR_RE = re.compile(r"\b0x00([0-9a-fA-F]{6})\b")
RANGE_END_PREFIX_RE = re.compile(r"(?:0x00|FUN_00|DAT_00)[0-9a-fA-F]{6}\.\.$")
INCLUDE_BYTES_RE = re.compile(r'include_bytes!\(\s*"([^"]+)"\s*\)')
HUNK_RE = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@")


def is_non_code_literal(addr: int, rel: str, line: str, match_start: int) -> bool:
    """Return True only when `addr` matches a verified file- and context-scoped non-code rule."""
    rule = NON_CODE_HEX_LITERALS.get(addr)
    if rule is None or rel not in rule.allowed_files:
        return False
    addr_hex = f"{addr:08x}"
    # Reject lines that label this exact value as a decomp symbol or direct `sh2pc` address.
    if re.search(rf"\b(?:FUN|DAT)_{addr_hex}\b", line, re.IGNORECASE):
        return False
    if re.search(r"\bsh2pc(?:\.exe)?`?\s+`?$", line[:match_start], re.IGNORECASE):
        return False
    if re.search(rf"`?0x{addr_hex}`?\s+in\s+sh2pc\b", line, re.IGNORECASE):
        return False
    return any(m.start() <= match_start < m.end() for m in rule.context_re.finditer(line))


@dataclass
class AuditStats:
    exact_hits: int = 0
    in_func_hits: int = 0
    ps2_rodata_hits: int = 0
    pc_text_indirect_hits: int = 0
    non_code_literal_hits: int = 0
    ps2_unmapped: list[tuple[str, int, str]] = field(default_factory=list)
    pc_unmapped: list[tuple[str, int, str]] = field(default_factory=list)

    @property
    def total_checked(self) -> int:
        return (
            self.exact_hits
            + self.in_func_hits
            + self.ps2_rodata_hits
            + self.pc_text_indirect_hits
            + self.non_code_literal_hits
            + len(self.ps2_unmapped)
            + len(self.pc_unmapped)
        )


def classify_address(
    addr: int,
    *,
    is_range_end: bool,
    is_non_code: bool,
    slus: SymbolIndex,
    slpm: SymbolIndex,
    sh2pc: SymbolIndex,
    pc_code_runs: SymbolIndex | None = None,
) -> str | None:
    """Classify a single `0x00XXXXXX` doc-comment citation, or return None if outside code ranges."""
    if is_non_code:
        return "non_code_literal"
    in_ps2_text = PS2_TEXT_MIN <= addr < PS2_TEXT_MAX
    in_ps2_rodata = PS2_TEXT_MAX <= addr < PS2_RODATA_MAX
    in_pc_text = PC_TEXT_MIN <= addr < PC_TEXT_MAX
    if in_ps2_rodata:
        return "ps2_rodata"
    if not (in_ps2_text or in_pc_text):
        return None
    if in_ps2_text:
        hit = slus.lookup(addr) or slpm.lookup(addr)
        return hit if hit is not None else "ps2_unmapped"
    hit = sh2pc.lookup(addr)
    if hit is not None:
        return hit
    if pc_code_runs is not None and pc_code_runs.ranges:
        # Accept half-open `start..end` where `end` is one past the last non-padding code byte.
        if pc_code_runs.lookup(addr) is not None or (
            is_range_end and pc_code_runs.lookup(addr - 1) is not None
        ):
            return "pc_text_indirect"
        return "pc_unmapped"
    # Without `pc_code_runs` (non-strict fallback only), restrict to the legacy indirect band
    # so padding/unverified addresses elsewhere in `.text` are never silently accepted.
    if PC_STAGE_INDIRECT_MIN <= addr < PC_STAGE_INDIRECT_MAX:
        return "pc_text_indirect"
    return "pc_unmapped"


def _is_auditable_comment(rel: str, stripped: str) -> bool:
    """Return True if a lstripped source line is an auditable comment (`///`/`//!` for `.rs`, `//` for `.wgsl`)."""
    if rel.endswith(".wgsl"):
        return stripped.startswith("//")
    return stripped.startswith("///") or stripped.startswith("//!")


def audit_doc_lines(
    rel: str,
    lines: list[str],
    *,
    slus: SymbolIndex,
    slpm: SymbolIndex,
    sh2pc: SymbolIndex,
    pc_code_runs: SymbolIndex | None = None,
    allowed_lines: set[int] | None = None,
    stats: AuditStats | None = None,
) -> AuditStats:
    """Scan doc-comment lines in a Rust file or `//` comments in a WGSL file and accumulate audit counts."""
    out = stats if stats is not None else AuditStats()
    for line_no, line in enumerate(lines, start=1):
        if allowed_lines is not None and line_no not in allowed_lines:
            continue
        stripped = line.lstrip()
        if not _is_auditable_comment(rel, stripped):
            continue
        for m in DOC_ADDR_RE.finditer(stripped):
            addr = int(m.group(1), 16)
            is_range_end = RANGE_END_PREFIX_RE.search(stripped[: m.start()]) is not None
            is_non_code = is_non_code_literal(addr, rel, stripped, m.start())
            kind = classify_address(
                addr,
                is_range_end=is_range_end,
                is_non_code=is_non_code,
                slus=slus,
                slpm=slpm,
                sh2pc=sh2pc,
                pc_code_runs=pc_code_runs,
            )
            if kind is None:
                continue
            if kind == "exact":
                out.exact_hits += 1
            elif kind == "in_func":
                out.in_func_hits += 1
            elif kind == "ps2_rodata":
                out.ps2_rodata_hits += 1
            elif kind == "pc_text_indirect":
                out.pc_text_indirect_hits += 1
            elif kind == "non_code_literal":
                out.non_code_literal_hits += 1
            elif kind == "ps2_unmapped":
                out.ps2_unmapped.append((rel, line_no, f"0x{addr:08x}"))
            elif kind == "pc_unmapped":
                out.pc_unmapped.append((rel, line_no, f"0x{addr:08x}"))
    return out


def verify_embedded_tables(repo_root: Path) -> tuple[int, int]:
    checked = 0
    missing = 0
    for rs_file in sorted((repo_root / "crates").rglob("*.rs")):
        txt = rs_file.read_text(encoding="utf-8", errors="ignore")
        for m in INCLUDE_BYTES_RE.finditer(txt):
            rel_target = m.group(1)
            target = (rs_file.parent / rel_target).resolve()
            checked += 1
            if not target.is_file() or target.stat().st_size == 0:
                missing += 1
                print(
                    f"[TABLE ERROR] {rs_file.relative_to(repo_root)}: "
                    f"missing or empty include_bytes! target `{rel_target}`"
                )
            else:
                digest = hashlib.sha256(target.read_bytes()).hexdigest()[:12]
                size = target.stat().st_size
                print(
                    f"[TABLE OK]    {target.relative_to(repo_root)} "
                    f"({size} bytes, sha256={digest})"
                )
    return checked, missing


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


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Verify cited SLUS_202.28 / SLPM_123.45 / sh2pc.exe hex addresses."
    )
    parser.add_argument(
        "--decomp-dir",
        default=os.environ.get("SH2_DECOMP_DIR", ""),
        help="Path to docs/decomp directory containing slus/, slpm/, sh2pc/ INDEX.tsv",
    )
    parser.add_argument(
        "--ranges-file",
        default=None,
        help="Path to committed address-only range map (default: scripts/data/code_ranges.bin)",
    )
    parser.add_argument(
        "--generate-ranges",
        default=None,
        help="Generate address-only binary range map from --decomp-dir and exit",
    )
    parser.add_argument(
        "--sh2pc-exe",
        default=None,
        help="Path to retail sh2pc.exe (required under --strict with --decomp-dir or for v2 maps)",
    )
    parser.add_argument(
        "--diff-base",
        default=None,
        help="Only audit newly added doc-comment lines in `git diff <base>...HEAD`",
    )
    parser.add_argument(
        "--max-report",
        type=int,
        default=25,
        help="Max number of unmapped addresses to print (default: 25)",
    )
    parser.add_argument(
        "--strict",
        action="store_true",
        help="Exit non-zero if any cited code address is unmapped, tables are missing, or pc_code_runs is absent",
    )
    return parser


def main() -> int:
    args = _build_parser().parse_args()
    repo_root = Path(__file__).resolve().parent.parent
    slus = SymbolIndex("SLUS_202.28")
    slpm = SymbolIndex("SLPM_123.45")
    sh2pc = SymbolIndex("sh2pc.exe")
    pc_code_runs = SymbolIndex("sh2pc_code_runs")

    if args.generate_ranges:
        if not args.decomp_dir:
            print("ERROR: --generate-ranges requires --decomp-dir or SH2_DECOMP_DIR")
            return 1
        decomp_dir = Path(args.decomp_dir)
        slus.load_tsv(decomp_dir / "slus" / "INDEX.tsv")
        slpm.load_tsv(decomp_dir / "slpm" / "INDEX.tsv")
        sh2pc.load_tsv(decomp_dir / "sh2pc" / "INDEX.tsv")
        if args.sh2pc_exe:
            pc_code_runs.load_pairs(
                extract_pc_code_runs(Path(args.sh2pc_exe)),
                require_non_empty_size=True,
                require_disjoint=True,
                bounds=(PC_TEXT_MIN, PC_TEXT_MAX),
            )
        out_path = Path(args.generate_ranges)
        if not out_path.is_absolute():
            out_path = repo_root / out_path
        write_range_map(out_path, slus, slpm, sh2pc, pc_code_runs if pc_code_runs.ranges else None)
        return 0

    tables_checked, tables_missing = verify_embedded_tables(repo_root)
    ranges_path = Path(args.ranges_file) if args.ranges_file else (repo_root / DEFAULT_RANGES_REL)
    if args.decomp_dir:
        decomp_dir = Path(args.decomp_dir)
        n_slus = slus.load_tsv(decomp_dir / "slus" / "INDEX.tsv")
        n_slpm = slpm.load_tsv(decomp_dir / "slpm" / "INDEX.tsv")
        n_pc = sh2pc.load_tsv(decomp_dir / "sh2pc" / "INDEX.tsv")
        if args.sh2pc_exe:
            pc_code_runs.load_pairs(
                extract_pc_code_runs(Path(args.sh2pc_exe)),
                require_non_empty_size=True,
                require_disjoint=True,
                bounds=(PC_TEXT_MIN, PC_TEXT_MAX),
            )
        source_label = f"INDEX.tsv ({decomp_dir})"
    elif ranges_path.is_file():
        n_slus, n_slpm, n_pc = load_range_map(ranges_path, slus, slpm, sh2pc, pc_code_runs)
        source_label = (
            str(ranges_path.relative_to(repo_root))
            if ranges_path.is_relative_to(repo_root)
            else str(ranges_path)
        )
    else:
        print(
            f"Embedded tables checked: {tables_checked} (missing={tables_missing}). "
            "No decomp dir or range map found; skipping code-address check."
        )
        return 1 if (tables_missing > 0 or args.strict) else 0

    runs_note = f", pc_code_runs={len(pc_code_runs.ranges)}" if pc_code_runs.ranges else ""
    print(
        f"Loaded code ranges from {source_label}: SLUS={n_slus}, SLPM={n_slpm}, sh2pc={n_pc}{runs_note} "
        f"(embedded tables={tables_checked}, missing={tables_missing})"
    )
    if not pc_code_runs.ranges:
        msg = (
            "sh2pc.exe non-padding .text code runs (pc_code_runs) are absent; "
            "regenerate code_ranges.bin with --sh2pc-exe or pass --sh2pc-exe with --decomp-dir."
        )
        if args.strict:
            print(f"ERROR: --strict requires pc_code_runs. {msg}")
            return 1
        print(
            f"[WARNING] {msg} Restricting indirect fallback to legacy "
            f"0x{PC_STAGE_INDIRECT_MIN:08x}..0x{PC_STAGE_INDIRECT_MAX:08x}."
        )

    added_by_file: dict[str, set[int]] | None = None
    if args.diff_base:
        added_by_file = parse_added_lines(repo_root, args.diff_base)
        files_to_scan = [
            repo_root / rel
            for rel in sorted(added_by_file)
            if rel.endswith((".rs", ".wgsl")) and (repo_root / rel).is_file()
        ]
    else:
        crates_dir = repo_root / "crates"
        files_to_scan = sorted(
            list(crates_dir.rglob("*.rs")) + list(crates_dir.rglob("*.wgsl"))
        )

    stats = AuditStats()
    github_actions = os.environ.get("GITHUB_ACTIONS") == "true"
    for src_file in files_to_scan:
        rel = str(src_file.relative_to(repo_root))
        audit_doc_lines(
            rel,
            src_file.read_text(encoding="utf-8", errors="ignore").splitlines(),
            slus=slus,
            slpm=slpm,
            sh2pc=sh2pc,
            pc_code_runs=pc_code_runs,
            allowed_lines=added_by_file.get(rel) if added_by_file is not None else None,
            stats=stats,
        )

    mode_label = f"PR diff ({args.diff_base}...HEAD)" if args.diff_base else "full workspace"
    print(
        f"Doc-comment code-address audit [{mode_label}]: {stats.total_checked} citations checked | "
        f"exact_entry={stats.exact_hits}, in_function={stats.in_func_hits}, "
        f"ps2_rodata={stats.ps2_rodata_hits}, pc_text_indirect={stats.pc_text_indirect_hits}, "
        f"non_code_literal={stats.non_code_literal_hits}, ps2_unmapped={len(stats.ps2_unmapped)}, "
        f"pc_unmapped={len(stats.pc_unmapped)}"
    )
    unmapped = stats.ps2_unmapped + stats.pc_unmapped
    for rel, line_no, addr_str in unmapped[: args.max_report]:
        if github_actions and args.diff_base:
            print(
                f"::warning file={rel},line={line_no}::"
                f"Cited code address {addr_str} not found in SLUS_202.28/SLPM_123.45 function "
                "ranges or sh2pc.exe non-padding .text code runs (verify against docs/decomp/)."
            )
        else:
            print(f"  [UNMAPPED] {rel}:{line_no}: {addr_str}")
    if len(unmapped) > args.max_report:
        print(f"  ... and {len(unmapped) - args.max_report} more")

    if tables_missing > 0:
        return 1
    if args.strict and unmapped:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
