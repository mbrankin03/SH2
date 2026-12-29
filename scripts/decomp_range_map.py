#!/usr/bin/env python3
"""Address-only binary range map I/O and `sh2pc.exe` PE `.text` code-run extraction.

Shared helper for `scripts/verify_decomp_symbols.py`. Stores strictly `(u32 addr, u32 size)`
ranges with zero symbol names or executable bytes.
"""

from __future__ import annotations

import bisect
import re
import struct
import zlib
from pathlib import Path

# Code-section virtual address ranges (verified from binary headers):
# - `SLUS_202.28` `.text` ends at `0x00299170` (`0x00299200..0x003c7d80` is `.rodata`/`.data`;
#   `0x003c7d80..0x00401000` is outside both `.text` ranges and contains cited PS2 BSS symbols
#   such as `0x003c7ed0..0x003c8204` and the `sh2pc.exe` PE image base `0x00400000`).
# - `sh2pc.exe` PE32 headers (`ImageBase=0x00400000`, `SizeOfImage=0x020e0000`):
#   - `.text`:  VA `0x00401000..0x00629000` (`vsize=0x228000`, `rsize=0x228000`, `rptr=0x1000`;
#               last non-padding byte `0xff` at `0x00627989`; tail padding layout:
#               `0x0062798a..0x00627990` (6 B `0x90`), `0x00627990..0x006289a4` (4,116 B `0xCC`),
#               `0x006289a4..0x00629000` (1,628 B `0x00`))
#   - `.rdata`: VA `0x00629000..0x00798494`
#   - `.data`:  VA `0x00799000..0x024a5554`
PS2_TEXT_MIN = 0x0010_0000
PS2_TEXT_MAX = 0x0029_9200
PS2_RODATA_MAX = 0x003C_7D80
PC_TEXT_MIN = 0x0040_1000
PC_TEXT_MAX = 0x0062_9000
# Legacy pre-SH2-481 fallback band used ONLY in non-strict mode when `pc_code_runs` is absent.
PC_STAGE_INDIRECT_MIN = 0x0057_0000
PC_STAGE_INDIRECT_MAX = 0x005A_5000

PE32_MAGIC = 0x010B
# Alignment/tail padding runs excluded from `sh2pc.exe` `.text` non-padding code runs.
# `>=16` consecutive `0x00` bytes avoids false positives on immediate operands like `0x00000000`.
PC_TEXT_PAD_RE = re.compile(rb"\x90{2,}|\xcc{2,}|\x00{16,}")

RANGE_MAGIC = b"SH2R"
DEFAULT_RANGES_REL = Path("scripts/data/code_ranges.bin")


class SymbolIndex:
    """Sorted virtual-address range index for exact entry and interior-byte lookups."""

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

    def load_pairs(
        self,
        pairs: list[tuple[int, int]],
        *,
        require_non_empty_size: bool = False,
        require_disjoint: bool = False,
        bounds: tuple[int, int] | None = None,
    ) -> int:
        if require_non_empty_size or require_disjoint or bounds is not None:
            prev_end: int | None = None
            for addr, size in pairs:
                if require_non_empty_size and size <= 0:
                    raise ValueError(
                        f"Invalid zero-length range in {self.label}: 0x{addr:08x} size={size}"
                    )
                end = addr + (size if require_non_empty_size else max(size, 1))
                if bounds is not None and (addr < bounds[0] or end > bounds[1]):
                    raise ValueError(
                        f"Range out of bounds in {self.label}: 0x{addr:08x}..0x{end:08x} "
                        f"(expected 0x{bounds[0]:08x}..0x{bounds[1]:08x})"
                    )
                if require_disjoint:
                    if prev_end is not None and addr < prev_end:
                        raise ValueError(
                            f"Non-monotonic or overlapping range in {self.label}: "
                            f"0x{addr:08x} < previous end 0x{prev_end:08x}"
                        )
                    prev_end = end
        pairs_sorted = sorted(set(pairs), key=lambda r: r[0])
        self.exact = {addr for addr, _ in pairs_sorted}
        self.ranges = [(addr, addr + (size if require_non_empty_size else max(size, 1))) for addr, size in pairs_sorted]
        self.starts = [addr for addr, _ in pairs_sorted]
        return len(pairs_sorted)

    def raw_pairs(self) -> list[tuple[int, int]]:
        return [(start, end - start) for start, end in self.ranges]

    def lookup(self, addr: int) -> str | None:
        """Return `'exact'`, `'in_func'`, or `None`."""
        if addr in self.exact:
            return "exact"
        idx = bisect.bisect_right(self.starts, addr) - 1
        if idx >= 0:
            start, end = self.ranges[idx]
            if start <= addr < end:
                return "in_func"
        return None


def extract_pc_code_runs(pe_path: Path) -> list[tuple[int, int]]:
    """Parse `sh2pc.exe` PE32 headers and return sorted non-padding `.text` `(va, size)` runs."""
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
    opt_magic = struct.unpack_from("<H", data, opt_off)[0]
    if opt_magic != PE32_MAGIC:
        raise ValueError(
            f"Expected PE32 optional header magic 0x{PE32_MAGIC:04x} in {pe_path}, "
            f"got 0x{opt_magic:04x}"
        )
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
    """Serialize address-only `(addr, size)` ranges into zlib-compressed `SH2R` binary format."""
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
    """Load an `SH2R` range map (with optional trailing validated `pc_code_runs` table)."""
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
            pc_code_runs.load_pairs(
                pairs,
                require_non_empty_size=True,
                require_disjoint=True,
                bounds=(PC_TEXT_MIN, PC_TEXT_MAX),
            )
    if offset != len(raw):
        raise ValueError(f"Unexpected trailing bytes in {path}: {len(raw) - offset}")
    return (counts[0], counts[1], counts[2])
