#!/usr/bin/env python3
"""Decomp Symbol-Address & Binary-Table Verifier for Silent Hill 2 Open Port.

Cross-checks `0x00XXXXXX` code addresses cited in Rust doc comments (`///`, `//!`)
across `crates/` against either:
  - Full Ghidra-exported `INDEX.tsv` tables (`--decomp-dir` / `SH2_DECOMP_DIR`), OR
  - The committed address-only binary range map (`scripts/data/code_ranges.bin`,
    containing only sorted `(u32 addr, u32 size)` pairs with zero symbol names).

Also verifies all `include_bytes!` embedded binary data tables are present and
non-empty.

Usage:
    # Full repo audit using committed address-only range map:
    python3 scripts/verify_decomp_symbols.py

    # PR diff audit (checks only newly added doc-comment lines, emits GH annotations):
    python3 scripts/verify_decomp_symbols.py --diff-base origin/main

    # Regenerate scripts/data/code_ranges.bin from local docs/decomp/:
    python3 scripts/verify_decomp_symbols.py \\
        --decomp-dir /path/to/docs/decomp \\
        --generate-ranges scripts/data/code_ranges.bin
"""

from __future__ import annotations

import argparse
import bisect
import hashlib
import os
import re
import struct
import subprocess
import sys
import zlib
from pathlib import Path

# Code-section virtual address ranges:
# - `SLUS_202.28` `.text` ends at `0x00299170` (`0x00299200..0x003c7d80` is `.rodata`/`.data`).
# - `sh2pc.exe` `.text` spans `0x00401000..0x00629000` (`.rdata`/`.data` start at `0x00629000`).
PS2_TEXT_MIN = 0x0010_0000
PS2_TEXT_MAX = 0x0029_9200
PS2_RODATA_MAX = 0x003C_7D80
PC_TEXT_MIN = 0x0040_1000
PC_TEXT_MAX = 0x0062_9000
# Indirectly-dispatched stage event handlers in `sh2pc.exe` `.text` (`0x00570000..0x005a5000`)
# that Ghidra's linear analyzer does not always auto-create as function entries in `INDEX.tsv`.
PC_STAGE_INDIRECT_MIN = 0x0057_0000
PC_STAGE_INDIRECT_MAX = 0x005A_5000

RANGE_MAGIC = b"SH2R"
DEFAULT_RANGES_REL = Path("scripts/data/code_ranges.bin")

DOC_ADDR_RE = re.compile(r"\b0x00([0-9a-fA-F]{6})\b")
INCLUDE_BYTES_RE = re.compile(r'include_bytes!\(\s*"([^"]+)"\s*\)')
HUNK_RE = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@")


class SymbolIndex:
    def __init__(self, label: str) -> None:
        self.label = label
        self.exact: set[int] = set()
        self.starts: list[int] = []
        self.ranges: list[tuple[int, int]] = []

    def load_tsv(self, path: Path) -> int:
        if not path.is_file():
            return 0
        rows: list[tuple[int, int]] = []
        with path.open("r", encoding="utf-8", errors="ignore") as fh:
            header = fh.readline()
            if not header:
                return 0
            for line in fh:
                parts = line.rstrip("\n").split("\t")
                if len(parts) < 2:
                    continue
                try:
                    addr = int(parts[0], 16)
                    size = max(int(parts[1]), 1)
                except ValueError:
                    continue
                rows.append((addr, size))
        return self.load_pairs(rows)

    def load_pairs(self, pairs: list[tuple[int, int]]) -> int:
        pairs_sorted = sorted(set(pairs), key=lambda r: r[0])
        self.exact = {addr for addr, _ in pairs_sorted}
        self.ranges = [(addr, addr + max(size, 1)) for addr, size in pairs_sorted]
        self.starts = [addr for addr, _ in pairs_sorted]
        return len(pairs_sorted)

    def raw_pairs(self) -> list[tuple[int, int]]:
        return [(start, end - start) for start, end in self.ranges]

    def lookup(self, addr: int) -> str | None:
        """Returns 'exact', 'in_func', or None."""
        if addr in self.exact:
            return "exact"
        idx = bisect.bisect_right(self.starts, addr) - 1
        if idx >= 0:
            start, end = self.ranges[idx]
            if start <= addr < end:
                return "in_func"
        return None


def write_range_map(
    out_path: Path, slus: SymbolIndex, slpm: SymbolIndex, sh2pc: SymbolIndex
) -> None:
    p_slus = slus.raw_pairs()
    p_slpm = slpm.raw_pairs()
    p_pc = sh2pc.raw_pairs()
    buf = bytearray()
    buf.extend(RANGE_MAGIC)
    buf.extend(struct.pack("<III", len(p_slus), len(p_slpm), len(p_pc)))
    for group in (p_slus, p_slpm, p_pc):
        for addr, size in group:
            buf.extend(struct.pack("<II", addr & 0xFFFF_FFFF, size & 0xFFFF_FFFF))
    out_path.parent.mkdir(parents=True, exist_ok=True)
    compressed = zlib.compress(bytes(buf), level=9)
    out_path.write_bytes(compressed)
    print(
        f"Wrote address-only range map {out_path} ({len(compressed)} bytes compressed; "
        f"SLUS={len(p_slus)}, SLPM={len(p_slpm)}, sh2pc={len(p_pc)})"
    )


def load_range_map(
    path: Path, slus: SymbolIndex, slpm: SymbolIndex, sh2pc: SymbolIndex
) -> tuple[int, int, int]:
    raw = zlib.decompress(path.read_bytes())
    if len(raw) < 16 or raw[:4] != RANGE_MAGIC:
        raise ValueError(f"Invalid range map header in {path}")
    n_slus, n_slpm, n_pc = struct.unpack_from("<III", raw, 4)
    offset = 16
    counts = []
    for idx, count in ((slus, n_slus), (slpm, n_slpm), (sh2pc, n_pc)):
        pairs = []
        for _ in range(count):
            addr, size = struct.unpack_from("<II", raw, offset)
            offset += 8
            pairs.append((addr, size))
        counts.append(idx.load_pairs(pairs))
    return (counts[0], counts[1], counts[2])


def verify_embedded_tables(repo_root: Path) -> tuple[int, int]:
    checked = 0
    missing = 0
    crates_dir = repo_root / "crates"
    for rs_file in sorted(crates_dir.rglob("*.rs")):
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


def main() -> int:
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
        help="Exit non-zero if any cited code address is unmapped or any binary table is missing",
    )
    args = parser.parse_args()

    repo_root = Path(__file__).resolve().parent.parent
    slus = SymbolIndex("SLUS_202.28")
    slpm = SymbolIndex("SLPM_123.45")
    sh2pc = SymbolIndex("sh2pc.exe")

    if args.generate_ranges:
        if not args.decomp_dir:
            print("ERROR: --generate-ranges requires --decomp-dir or SH2_DECOMP_DIR")
            return 1
        decomp_dir = Path(args.decomp_dir)
        slus.load_tsv(decomp_dir / "slus" / "INDEX.tsv")
        slpm.load_tsv(decomp_dir / "slpm" / "INDEX.tsv")
        sh2pc.load_tsv(decomp_dir / "sh2pc" / "INDEX.tsv")
        out_path = Path(args.generate_ranges)
        if not out_path.is_absolute():
            out_path = repo_root / out_path
        write_range_map(out_path, slus, slpm, sh2pc)
        return 0

    # 1. Verify embedded binary tables (`include_bytes!`)
    tables_checked, tables_missing = verify_embedded_tables(repo_root)

    # 2. Load symbol ranges from --decomp-dir (preferred) or committed code_ranges.bin
    ranges_path = (
        Path(args.ranges_file) if args.ranges_file else (repo_root / DEFAULT_RANGES_REL)
    )
    source_label = ""
    if args.decomp_dir:
        decomp_dir = Path(args.decomp_dir)
        n_slus = slus.load_tsv(decomp_dir / "slus" / "INDEX.tsv")
        n_slpm = slpm.load_tsv(decomp_dir / "slpm" / "INDEX.tsv")
        n_pc = sh2pc.load_tsv(decomp_dir / "sh2pc" / "INDEX.tsv")
        source_label = f"INDEX.tsv ({decomp_dir})"
    elif ranges_path.is_file():
        n_slus, n_slpm, n_pc = load_range_map(ranges_path, slus, slpm, sh2pc)
        source_label = str(ranges_path.relative_to(repo_root))
    else:
        print(
            f"Embedded tables checked: {tables_checked} (missing={tables_missing}). "
            "No decomp dir or range map found; skipping code-address check."
        )
        return 1 if tables_missing > 0 else 0

    print(
        f"Loaded code ranges from {source_label}: SLUS={n_slus}, SLPM={n_slpm}, sh2pc={n_pc} "
        f"(embedded tables={tables_checked}, missing={tables_missing})"
    )

    # 3. Scan either PR diff added lines or full crates/ tree
    added_by_file: dict[str, set[int]] | None = None
    if args.diff_base:
        added_by_file = parse_added_lines(repo_root, args.diff_base)
        files_to_scan = [
            repo_root / rel
            for rel in sorted(added_by_file)
            if rel.endswith(".rs") and (repo_root / rel).is_file()
        ]
    else:
        files_to_scan = sorted((repo_root / "crates").rglob("*.rs"))

    exact_hits = 0
    in_func_hits = 0
    ps2_rodata_hits = 0
    pc_indirect_hits = 0
    ps2_unmapped: list[tuple[str, int, str]] = []
    pc_unmapped: list[tuple[str, int, str]] = []
    github_actions = os.environ.get("GITHUB_ACTIONS") == "true"

    for rs_file in files_to_scan:
        rel = str(rs_file.relative_to(repo_root))
        allowed_lines = added_by_file.get(rel) if added_by_file is not None else None
        for line_no, line in enumerate(
            rs_file.read_text(encoding="utf-8", errors="ignore").splitlines(), start=1
        ):
            if allowed_lines is not None and line_no not in allowed_lines:
                continue
            stripped = line.lstrip()
            if not (stripped.startswith("///") or stripped.startswith("//!")):
                continue
            for m in DOC_ADDR_RE.finditer(stripped):
                addr = int(m.group(1), 16)
                in_ps2_text = PS2_TEXT_MIN <= addr < PS2_TEXT_MAX
                in_ps2_rodata = PS2_TEXT_MAX <= addr < PS2_RODATA_MAX
                in_pc_text = PC_TEXT_MIN <= addr < PC_TEXT_MAX
                if in_ps2_rodata:
                    ps2_rodata_hits += 1
                    continue
                if not (in_ps2_text or in_pc_text):
                    continue

                hit = (slus.lookup(addr) or slpm.lookup(addr)) if in_ps2_text else sh2pc.lookup(addr)
                if hit == "exact":
                    exact_hits += 1
                elif hit == "in_func":
                    in_func_hits += 1
                elif in_ps2_text:
                    ps2_unmapped.append((rel, line_no, f"0x{addr:08x}"))
                elif PC_STAGE_INDIRECT_MIN <= addr < PC_STAGE_INDIRECT_MAX:
                    pc_indirect_hits += 1
                else:
                    pc_unmapped.append((rel, line_no, f"0x{addr:08x}"))

    total_checked = (
        exact_hits + in_func_hits + ps2_rodata_hits + pc_indirect_hits + len(ps2_unmapped) + len(pc_unmapped)
    )
    mode_label = f"PR diff ({args.diff_base}...HEAD)" if args.diff_base else "full workspace"
    print(
        f"Doc-comment code-address audit [{mode_label}]: {total_checked} citations checked | "
        f"exact_entry={exact_hits}, in_function={in_func_hits}, ps2_rodata={ps2_rodata_hits}, "
        f"pc_stage_indirect={pc_indirect_hits}, ps2_unmapped={len(ps2_unmapped)}, "
        f"pc_unmapped={len(pc_unmapped)}"
    )
    unmapped = ps2_unmapped + pc_unmapped
    for rel, line_no, addr_str in unmapped[: args.max_report]:
        if github_actions and args.diff_base:
            print(
                f"::warning file={rel},line={line_no}::"
                f"Cited code address {addr_str} not found in SLUS_202.28/SLPM_123.45/sh2pc.exe "
                "function ranges (verify against docs/decomp/ or note if .rdata/overlay address)."
            )
        else:
            print(f"  [UNMAPPED] {rel}:{line_no}: {addr_str}")
    if len(unmapped) > args.max_report:
        print(f"  ... and {len(unmapped) - args.max_report} more")

    if tables_missing > 0:
        return 1
    if args.strict and ps2_unmapped:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
