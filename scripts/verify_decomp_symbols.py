#!/usr/bin/env python3
"""Decomp Symbol-Address & Binary-Table Verifier for Silent Hill 2 Open Port.

Cross-checks `0x00XXXXXX` code addresses cited in Rust doc comments (`///`, `//!`)
across `crates/` against either:
  - Full Ghidra-exported `INDEX.tsv` tables (`--decomp-dir` / `SH2_DECOMP_DIR`), OR
  - The committed address-only binary range map (`scripts/data/code_ranges.bin`,
    containing sorted `(u32 addr, u32 size)` pairs for `SLUS_202.28`, `SLPM_123.45`,
    `sh2pc.exe` function entries, and optional `sh2pc.exe` non-padding `.text` code runs
    with zero symbol names or executable bytes).

Also verifies all `include_bytes!` embedded binary data tables are present and
non-empty.

Usage:
    # Full repo audit using committed address-only range map:
    python3 scripts/verify_decomp_symbols.py

    # PR diff audit (checks only newly added doc-comment lines, emits GH annotations):
    python3 scripts/verify_decomp_symbols.py --diff-base origin/main

    # Regenerate scripts/data/code_ranges.bin from local docs/decomp/ and sh2pc.exe:
    python3 scripts/verify_decomp_symbols.py \\
        --decomp-dir /path/to/docs/decomp \\
        --sh2pc-exe /path/to/sh2pc.exe \\
        --generate-ranges scripts/data/code_ranges.bin
"""

from __future__ import annotations

import argparse
import bisect
from dataclasses import dataclass, field
import hashlib
import os
import re
import struct
import subprocess
import sys
import zlib
from pathlib import Path

# Code-section virtual address ranges (verified from binary headers):
# - `SLUS_202.28` `.text` ends at `0x00299170` (`0x00299200..0x003c7d80` is `.rodata`/`.data`;
#   `0x003c7d80..0x00401000` is outside both `.text` ranges and contains cited PS2 BSS symbols
#   such as `0x003c7ed0..0x003c8204` and the `sh2pc.exe` PE image base `0x00400000`).
# - `sh2pc.exe` PE headers (image base `0x00400000`):
#   - `.text`:  VA `0x00401000..0x00629000` (`vsize=0x228000`, `rsize=0x228000`, `rptr=0x1000`;
#               last non-padding byte at `0x00627989`, tail `0x00` pad `0x0062798a..0x00629000`)
#   - `.rdata`: VA `0x00629000..0x00798494`
#   - `.data`:  VA `0x00799000..0x024a5554`
PS2_TEXT_MIN = 0x0010_0000
PS2_TEXT_MAX = 0x0029_9200
PS2_RODATA_MAX = 0x003C_7D80
PC_TEXT_MIN = 0x0040_1000
PC_TEXT_MAX = 0x0062_9000

# Verified non-code `0x00XXXXXX` hex literals that happen to fall inside `PC_TEXT_MIN..PC_TEXT_MAX`.
NON_CODE_HEX_LITERALS: dict[int, str] = {
    0x004E_4942: 'GLB chunk type magic "BIN\\0" (crates/sh2-assets/src/formats/glb/mod.rs)',
    0x0060_6080: "PS2 GS RGBAQ tint Blue (verified 0xCC padding in sh2pc.exe .text)",
    0x0060_8060: "PS2 GS RGBAQ tint Green (verified 0xCC padding in sh2pc.exe .text)",
}

# Alignment/tail padding runs excluded from `sh2pc.exe` `.text` non-padding code runs.
# `>=16` consecutive `0x00` bytes avoids false positives on immediate operands like `0x00000000`.
PC_TEXT_PAD_RE = re.compile(rb"\x90{2,}|\xcc{2,}|\x00{16,}")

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


def extract_pc_code_runs(pe_path: Path) -> list[tuple[int, int]]:
    """Parse `sh2pc.exe` PE headers and return sorted non-padding `.text` `(va, size)` runs."""
    data = pe_path.read_bytes()
    if len(data) < 0x40 or data[:2] != b"MZ":
        raise ValueError(f"Not a PE executable: {pe_path}")
    e_lfanew = struct.unpack_from("<I", data, 0x3C)[0]
    if e_lfanew + 24 > len(data) or data[e_lfanew : e_lfanew + 4] != b"PE\x00\x00":
        raise ValueError(f"Invalid PE signature in {pe_path}")
    num_sections = struct.unpack_from("<H", data, e_lfanew + 6)[0]
    opt_size = struct.unpack_from("<H", data, e_lfanew + 20)[0]
    opt_off = e_lfanew + 24
    if opt_off + opt_size > len(data) or opt_size < 32:
        raise ValueError(f"Invalid PE optional header in {pe_path}")
    image_base = struct.unpack_from("<I", data, opt_off + 28)[0]
    sec_off = opt_off + opt_size
    for i in range(num_sections):
        entry = sec_off + i * 40
        if entry + 40 > len(data):
            raise ValueError(f"Truncated PE section table in {pe_path}")
        name = data[entry : entry + 8].rstrip(b"\x00")
        if name != b".text":
            continue
        vsize, va, rsize, rptr = struct.unpack_from("<IIII", data, entry + 8)
        sec_start = image_base + va
        sec_end = sec_start + vsize
        if sec_start != PC_TEXT_MIN or sec_end != PC_TEXT_MAX:
            raise ValueError(
                f"Unexpected .text VA bounds in {pe_path}: 0x{sec_start:08x}..0x{sec_end:08x} "
                f"(expected 0x{PC_TEXT_MIN:08x}..0x{PC_TEXT_MAX:08x})"
            )
        raw_len = min(vsize, rsize)
        if rptr + raw_len > len(data):
            raise ValueError(f"Truncated .text section data in {pe_path}")
        text = data[rptr : rptr + raw_len]
        runs: list[tuple[int, int]] = []
        cursor = 0
        for m in PC_TEXT_PAD_RE.finditer(text):
            if m.start() > cursor:
                runs.append((sec_start + cursor, m.start() - cursor))
            cursor = m.end()
        if cursor < len(text):
            runs.append((sec_start + cursor, len(text) - cursor))
        return runs
    raise ValueError(f"No .text section found in {pe_path}")


def write_range_map(
    out_path: Path,
    slus: SymbolIndex,
    slpm: SymbolIndex,
    sh2pc: SymbolIndex,
    pc_code_runs: SymbolIndex | None = None,
) -> None:
    p_slus = slus.raw_pairs()
    p_slpm = slpm.raw_pairs()
    p_pc = sh2pc.raw_pairs()
    p_runs = pc_code_runs.raw_pairs() if pc_code_runs is not None else []
    buf = bytearray()
    buf.extend(RANGE_MAGIC)
    buf.extend(struct.pack("<III", len(p_slus), len(p_slpm), len(p_pc)))
    for group in (p_slus, p_slpm, p_pc):
        for addr, size in group:
            buf.extend(struct.pack("<II", addr & 0xFFFF_FFFF, size & 0xFFFF_FFFF))
    if p_runs:
        buf.extend(struct.pack("<I", len(p_runs)))
        for addr, size in p_runs:
            buf.extend(struct.pack("<II", addr & 0xFFFF_FFFF, size & 0xFFFF_FFFF))
    out_path.parent.mkdir(parents=True, exist_ok=True)
    compressed = zlib.compress(bytes(buf), level=9)
    out_path.write_bytes(compressed)
    runs_note = f", pc_code_runs={len(p_runs)}" if p_runs else ""
    print(
        f"Wrote address-only range map {out_path} ({len(compressed)} bytes compressed; "
        f"SLUS={len(p_slus)}, SLPM={len(p_slpm)}, sh2pc={len(p_pc)}{runs_note})"
    )


def _read_pairs(raw: bytes, offset: int, count: int, path: Path) -> tuple[list[tuple[int, int]], int]:
    end = offset + count * 8
    if end > len(raw):
        raise ValueError(f"Truncated range table in {path} (need {end} bytes, have {len(raw)})")
    pairs = [struct.unpack_from("<II", raw, offset + i * 8) for i in range(count)]
    return pairs, end


def load_range_map(
    path: Path,
    slus: SymbolIndex,
    slpm: SymbolIndex,
    sh2pc: SymbolIndex,
    pc_code_runs: SymbolIndex | None = None,
) -> tuple[int, int, int]:
    raw = zlib.decompress(path.read_bytes())
    if len(raw) < 16 or raw[:4] != RANGE_MAGIC:
        raise ValueError(f"Invalid range map header in {path}")
    n_slus, n_slpm, n_pc = struct.unpack_from("<III", raw, 4)
    offset = 16
    counts = []
    for idx, count in ((slus, n_slus), (slpm, n_slpm), (sh2pc, n_pc)):
        pairs, offset = _read_pairs(raw, offset, count, path)
        counts.append(idx.load_pairs(pairs))
    if offset < len(raw):
        if offset + 4 > len(raw):
            raise ValueError(f"Truncated optional pc_code_runs header in {path}")
        (n_runs,) = struct.unpack_from("<I", raw, offset)
        offset += 4
        pairs, offset = _read_pairs(raw, offset, n_runs, path)
        if pc_code_runs is not None:
            pc_code_runs.load_pairs(pairs)
    if offset != len(raw):
        raise ValueError(f"Unexpected trailing bytes in {path}: {len(raw) - offset}")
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
    slus: SymbolIndex,
    slpm: SymbolIndex,
    sh2pc: SymbolIndex,
    pc_code_runs: SymbolIndex | None = None,
) -> str | None:
    """Classify a single `0x00XXXXXX` doc-comment citation, or return None if outside code ranges."""
    if addr in NON_CODE_HEX_LITERALS:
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
        # Accept half-open `start..end` where `end` is one past the last code byte.
        if pc_code_runs.lookup(addr) is not None or (
            is_range_end and pc_code_runs.lookup(addr - 1) is not None
        ):
            return "pc_text_indirect"
        return "pc_unmapped"
    return "pc_text_indirect"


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
    """Scan doc-comment lines in a single Rust source file and accumulate audit counts."""
    out = stats if stats is not None else AuditStats()
    for line_no, line in enumerate(lines, start=1):
        if allowed_lines is not None and line_no not in allowed_lines:
            continue
        stripped = line.lstrip()
        if not (stripped.startswith("///") or stripped.startswith("//!")):
            continue
        for m in DOC_ADDR_RE.finditer(stripped):
            addr = int(m.group(1), 16)
            is_range_end = stripped[: m.start()].endswith("..")
            kind = classify_address(
                addr,
                is_range_end=is_range_end,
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
        "--sh2pc-exe",
        default=None,
        help="Optional path to retail sh2pc.exe (with --generate-ranges) to embed non-padding .text runs",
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
            pc_code_runs.load_pairs(extract_pc_code_runs(Path(args.sh2pc_exe)))
        out_path = Path(args.generate_ranges)
        if not out_path.is_absolute():
            out_path = repo_root / out_path
        write_range_map(
            out_path,
            slus,
            slpm,
            sh2pc,
            pc_code_runs if pc_code_runs.ranges else None,
        )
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
        if args.sh2pc_exe:
            pc_code_runs.load_pairs(extract_pc_code_runs(Path(args.sh2pc_exe)))
        source_label = f"INDEX.tsv ({decomp_dir})"
    elif ranges_path.is_file():
        n_slus, n_slpm, n_pc = load_range_map(ranges_path, slus, slpm, sh2pc, pc_code_runs)
        source_label = str(ranges_path.relative_to(repo_root)) if ranges_path.is_relative_to(repo_root) else str(ranges_path)
    else:
        print(
            f"Embedded tables checked: {tables_checked} (missing={tables_missing}). "
            "No decomp dir or range map found; skipping code-address check."
        )
        return 1 if tables_missing > 0 else 0

    runs_note = f", pc_code_runs={len(pc_code_runs.ranges)}" if pc_code_runs.ranges else ""
    print(
        f"Loaded code ranges from {source_label}: SLUS={n_slus}, SLPM={n_slpm}, sh2pc={n_pc}{runs_note} "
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

    stats = AuditStats()
    github_actions = os.environ.get("GITHUB_ACTIONS") == "true"

    for rs_file in files_to_scan:
        rel = str(rs_file.relative_to(repo_root))
        allowed_lines = added_by_file.get(rel) if added_by_file is not None else None
        audit_doc_lines(
            rel,
            rs_file.read_text(encoding="utf-8", errors="ignore").splitlines(),
            slus=slus,
            slpm=slpm,
            sh2pc=sh2pc,
            pc_code_runs=pc_code_runs,
            allowed_lines=allowed_lines,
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
