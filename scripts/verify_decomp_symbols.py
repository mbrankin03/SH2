#!/usr/bin/env python3
"""Decomp Symbol-Address & Binary-Table Verifier for Silent Hill 2 Open Port.

Cross-checks `0x00XXXXXX` code addresses cited in Rust doc comments (`///`, `//!`)
across `crates/` against Ghidra-exported `INDEX.tsv` symbol tables from
`SLUS_202.28`, `SLPM_123.45`, and `sh2pc.exe`, and verifies embedded binary
data tables (`include_bytes!`) are present and non-empty.

Usage:
    python3 scripts/verify_decomp_symbols.py --decomp-dir /path/to/docs/decomp
    SH2_DECOMP_DIR=/path/to/docs/decomp python3 scripts/verify_decomp_symbols.py
"""

from __future__ import annotations

import argparse
import bisect
import hashlib
import os
import re
import sys
from pathlib import Path

# Code-section virtual address ranges (data/rodata tables live above these).
PS2_TEXT_MIN = 0x0010_0000
PS2_TEXT_MAX = 0x002B_0000
PC_TEXT_MIN = 0x0040_1000
PC_TEXT_MAX = 0x0060_0000

DOC_ADDR_RE = re.compile(r"\b0x00([0-9a-fA-F]{6})\b")
INCLUDE_BYTES_RE = re.compile(r'include_bytes!\(\s*"([^"]+)"\s*\)')


class SymbolIndex:
    def __init__(self, label: str) -> None:
        self.label = label
        self.exact: dict[int, tuple[str, str]] = {}
        self.starts: list[int] = []
        self.ranges: list[tuple[int, int, str, str]] = []

    def load_tsv(self, path: Path) -> int:
        if not path.is_file():
            return 0
        rows: list[tuple[int, int, str, str]] = []
        with path.open("r", encoding="utf-8", errors="ignore") as fh:
            header = fh.readline()
            if not header:
                return 0
            for line in fh:
                parts = line.rstrip("\n").split("\t")
                if len(parts) < 4:
                    continue
                try:
                    addr = int(parts[0], 16)
                    size = int(parts[1])
                except ValueError:
                    continue
                name, src = parts[2], parts[3]
                self.exact[addr] = (name, src)
                rows.append((addr, addr + max(size, 1), name, src))
        rows.sort(key=lambda r: r[0])
        self.ranges = rows
        self.starts = [r[0] for r in rows]
        return len(rows)

    def lookup(self, addr: int) -> tuple[str, str, bool] | None:
        if addr in self.exact:
            name, src = self.exact[addr]
            return (name, src, True)
        idx = bisect.bisect_right(self.starts, addr) - 1
        if idx >= 0:
            start, end, name, src = self.ranges[idx]
            if start <= addr < end:
                return (name, src, False)
        return None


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


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Verify cited SLUS_202.28 / SLPM_123.45 / sh2pc.exe hex addresses against docs/decomp."
    )
    parser.add_argument(
        "--decomp-dir",
        default=os.environ.get("SH2_DECOMP_DIR", ""),
        help="Path to docs/decomp directory containing slus/, slpm/, sh2pc/ INDEX.tsv",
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

    # 1. Verify embedded binary tables (`include_bytes!`)
    tables_checked, tables_missing = verify_embedded_tables(repo_root)

    # 2. Load decomp symbol indexes if directory is provided
    if not args.decomp_dir:
        print(
            f"Embedded tables checked: {tables_checked} (missing={tables_missing}). "
            "Pass --decomp-dir or set SH2_DECOMP_DIR to cross-check symbol addresses."
        )
        return 1 if tables_missing > 0 else 0

    decomp_dir = Path(args.decomp_dir)
    slus = SymbolIndex("SLUS_202.28")
    slpm = SymbolIndex("SLPM_123.45")
    sh2pc = SymbolIndex("sh2pc.exe")

    n_slus = slus.load_tsv(decomp_dir / "slus" / "INDEX.tsv")
    n_slpm = slpm.load_tsv(decomp_dir / "slpm" / "INDEX.tsv")
    n_pc = sh2pc.load_tsv(decomp_dir / "sh2pc" / "INDEX.tsv")

    if n_slus == 0 and n_slpm == 0 and n_pc == 0:
        print(f"ERROR: No INDEX.tsv files found under {decomp_dir}")
        return 1

    print(
        f"Loaded symbol tables: SLUS={n_slus}, SLPM={n_slpm}, sh2pc={n_pc} "
        f"(embedded tables={tables_checked}, missing={tables_missing})"
    )

    exact_hits = 0
    in_func_hits = 0
    unmapped: list[tuple[str, int, str]] = []

    crates_dir = repo_root / "crates"
    for rs_file in sorted(crates_dir.rglob("*.rs")):
        rel = str(rs_file.relative_to(repo_root))
        for line_no, line in enumerate(
            rs_file.read_text(encoding="utf-8", errors="ignore").splitlines(), start=1
        ):
            stripped = line.lstrip()
            if not (stripped.startswith("///") or stripped.startswith("//!")):
                continue
            for m in DOC_ADDR_RE.finditer(stripped):
                addr = int(m.group(1), 16)
                in_ps2 = PS2_TEXT_MIN <= addr < PS2_TEXT_MAX
                in_pc = PC_TEXT_MIN <= addr < PC_TEXT_MAX
                if not (in_ps2 or in_pc):
                    continue

                hit = None
                if in_ps2:
                    hit = slus.lookup(addr) or slpm.lookup(addr)
                elif in_pc:
                    hit = sh2pc.lookup(addr)

                if hit is not None:
                    if hit[2]:
                        exact_hits += 1
                    else:
                        in_func_hits += 1
                else:
                    unmapped.append((rel, line_no, f"0x{addr:08x}"))

    total_checked = exact_hits + in_func_hits + len(unmapped)
    print(
        f"Doc-comment code-address audit: {total_checked} citations checked | "
        f"exact_entry={exact_hits}, in_function={in_func_hits}, unmapped={len(unmapped)}"
    )
    for rel, line_no, addr_str in unmapped[: args.max_report]:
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
