#!/usr/bin/env python3
"""Unit tests for scripts/verify_decomp_symbols.py (SH2-481)."""

from __future__ import annotations

import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

import verify_decomp_symbols as vds

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent


def _make_index(label: str, pairs: list[tuple[int, int]]) -> vds.SymbolIndex:
    idx = vds.SymbolIndex(label)
    idx.load_pairs(pairs)
    return idx


def _write_synthetic_pe(path: Path, text_bytes: bytes) -> None:
    """Write a minimal valid 32-bit PE with a single `.text` section matching `sh2pc.exe` bounds."""
    assert len(text_bytes) == vds.PC_TEXT_MAX - vds.PC_TEXT_MIN
    e_lfanew = 0x80
    opt_size = 0xE0
    sec_off = e_lfanew + 24 + opt_size
    rptr = 0x400
    buf = bytearray(rptr + len(text_bytes))
    buf[0:2] = b"MZ"
    struct.pack_into("<I", buf, 0x3C, e_lfanew)
    buf[e_lfanew : e_lfanew + 4] = b"PE\x00\x00"
    struct.pack_into("<H", buf, e_lfanew + 6, 1)  # num_sections
    struct.pack_into("<H", buf, e_lfanew + 20, opt_size)
    struct.pack_into("<I", buf, e_lfanew + 24 + 28, 0x0040_0000)  # ImageBase
    buf[sec_off : sec_off + 8] = b".text\x00\x00\x00"
    struct.pack_into(
        "<IIII",
        buf,
        sec_off + 8,
        len(text_bytes),
        vds.PC_TEXT_MIN - 0x0040_0000,
        len(text_bytes),
        rptr,
    )
    buf[rptr : rptr + len(text_bytes)] = text_bytes
    path.write_bytes(bytes(buf))


class VerifyDecompSymbolsTests(unittest.TestCase):
    def test_symbol_index_lookup(self) -> None:
        idx = _make_index("SLUS", [(0x0010_0100, 0x20), (0x0010_0200, 0x10)])
        self.assertEqual(idx.lookup(0x0010_0100), "exact")
        self.assertEqual(idx.lookup(0x0010_011F), "in_func")
        self.assertIsNone(idx.lookup(0x0010_0120))
        self.assertIsNone(idx.lookup(0x0010_00FF))

    def test_range_map_round_trip_with_code_runs(self) -> None:
        slus = _make_index("SLUS", [(0x0010_0000, 0x10)])
        slpm = _make_index("SLPM", [(0x0010_0040, 0x08)])
        sh2pc = _make_index("sh2pc", [(0x004A_2A50, 0x4B2)])
        runs = _make_index("runs", [(0x0040_1000, 0x200), (0x004A_2A50, 0x4B2)])
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "code_ranges.bin"
            vds.write_range_map(path, slus, slpm, sh2pc, runs)
            out_s, out_p, out_c, out_r = (
                vds.SymbolIndex("s"),
                vds.SymbolIndex("p"),
                vds.SymbolIndex("c"),
                vds.SymbolIndex("r"),
            )
            counts = vds.load_range_map(path, out_s, out_p, out_c, out_r)
            self.assertEqual(counts, (1, 1, 1))
            self.assertEqual(out_s.raw_pairs(), slus.raw_pairs())
            self.assertEqual(out_p.raw_pairs(), slpm.raw_pairs())
            self.assertEqual(out_c.raw_pairs(), sh2pc.raw_pairs())
            self.assertEqual(out_r.raw_pairs(), runs.raw_pairs())

    def test_range_map_backwards_compat_without_code_runs(self) -> None:
        slus = _make_index("SLUS", [(0x0010_0000, 0x10)])
        slpm = _make_index("SLPM", [])
        sh2pc = _make_index("sh2pc", [(0x004B_1050, 0x55)])
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "v1.bin"
            vds.write_range_map(path, slus, slpm, sh2pc)
            out_s, out_p, out_c, out_r = (
                vds.SymbolIndex("s"),
                vds.SymbolIndex("p"),
                vds.SymbolIndex("c"),
                vds.SymbolIndex("r"),
            )
            counts = vds.load_range_map(path, out_s, out_p, out_c, out_r)
            self.assertEqual(counts, (1, 0, 1))
            self.assertEqual(out_r.ranges, [])

    def test_range_map_rejects_corrupt_and_truncated_files(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            bad_magic = Path(tmp) / "bad.bin"
            bad_magic.write_bytes(zlib.compress(b"NOPE" + b"\x00" * 12))
            with self.assertRaises(ValueError):
                vds.load_range_map(
                    bad_magic,
                    vds.SymbolIndex("s"),
                    vds.SymbolIndex("p"),
                    vds.SymbolIndex("c"),
                )
            truncated = Path(tmp) / "trunc.bin"
            truncated.write_bytes(zlib.compress(b"SH2R" + struct.pack("<III", 1, 0, 0)))
            with self.assertRaises(ValueError):
                vds.load_range_map(
                    truncated,
                    vds.SymbolIndex("s"),
                    vds.SymbolIndex("p"),
                    vds.SymbolIndex("c"),
                )

    def test_unmapped_ps2_address_flagged(self) -> None:
        stats = vds.audit_doc_lines(
            "crates/sh2-core/src/example.rs",
            ["/// Unmapped PS2 symbol (`0x00100001`)."],
            slus=_make_index("SLUS", [(0x0010_0100, 0x20)]),
            slpm=_make_index("SLPM", []),
            sh2pc=_make_index("sh2pc", []),
        )
        self.assertEqual(stats.ps2_unmapped, [("crates/sh2-core/src/example.rs", 1, "0x00100001")])
        self.assertEqual(stats.pc_unmapped, [])

    def test_pc_text_indirect_and_padding_rejection(self) -> None:
        runs = _make_index(
            "runs",
            [
                (0x004A_2A50, 0x004A_2F02 - 0x004A_2A50),  # 0x004a2f02 is first pad byte
                (0x004B_1500, 0x40),  # contains 0x004b151b
                (0x0057_1200, 0x80),  # contains 0x00571234
            ],
        )
        lines = [
            "/// Eddie indirect (`0x004b151b`) and stage indirect (`0x00571234`).",
            "/// Half-open range end (`0x004a2760..0x004a2f02`).",
            "/// Standalone padding address (`0x004a2f02`).",
            "/// Padding inside align gap (`0x004999af`).",
            "/// Tail zero-pad beyond real code (`0x00628000`).",
            "/// Non-code literals: `0x004e4942`, `0x00606080`, `0x00608060`, `0x004E4942`.",
            "/// Outside code gap (PS2 BSS `0x003c7ed0`, PE base `0x00400000`).",
        ]
        stats = vds.audit_doc_lines(
            "crates/sh2-core/src/example.rs",
            lines,
            slus=_make_index("SLUS", []),
            slpm=_make_index("SLPM", []),
            sh2pc=_make_index("sh2pc", [(0x004A_2760, 0x20)]),
            pc_code_runs=runs,
        )
        self.assertEqual(stats.exact_hits, 1)  # 0x004a2760
        self.assertEqual(stats.pc_text_indirect_hits, 3)  # 0x004b151b, 0x00571234, ..0x004a2f02
        self.assertEqual(stats.non_code_literal_hits, 4)  # 0x004e4942, 0x00606080, 0x00608060, 0x004E4942
        self.assertEqual(stats.ps2_unmapped, [])
        self.assertEqual(
            stats.pc_unmapped,
            [
                ("crates/sh2-core/src/example.rs", 3, "0x004a2f02"),
                ("crates/sh2-core/src/example.rs", 4, "0x004999af"),
                ("crates/sh2-core/src/example.rs", 5, "0x00628000"),
            ],
        )

    def test_extract_pc_code_runs_filters_padding(self) -> None:
        text = bytearray(b"\x55" * (vds.PC_TEXT_MAX - vds.PC_TEXT_MIN))
        # Insert 8-byte 0x90 pad, 4-byte 0xCC pad, 4-byte 0x00 immediate (must stay code!), and 32-byte 0x00 tail.
        text[0x10:0x18] = b"\x90" * 8
        text[0x20:0x24] = b"\xcc" * 4
        text[0x30:0x34] = b"\x00" * 4
        text[-32:] = b"\x00" * 32
        with tempfile.TemporaryDirectory() as tmp:
            pe_path = Path(tmp) / "sh2pc.exe"
            _write_synthetic_pe(pe_path, bytes(text))
            runs = vds.extract_pc_code_runs(pe_path)
        self.assertEqual(
            runs,
            [
                (vds.PC_TEXT_MIN, 0x10),
                (vds.PC_TEXT_MIN + 0x18, 0x08),
                (vds.PC_TEXT_MIN + 0x24, len(text) - 32 - 0x24),
            ],
        )

    def test_strict_cli_fails_on_unmapped_ps2_and_pc_padding(self) -> None:
        slus = _make_index("SLUS", [(0x0010_0100, 0x20)])
        slpm = _make_index("SLPM", [])
        sh2pc = _make_index("sh2pc", [(0x004A_2760, 0x20)])
        runs = _make_index("runs", [(0x004A_2A50, 0x10)])
        for label, comment, expected in (
            ("ps2", "/// Bad PS2 addr (`0x00100001`).\n", "ps2_unmapped=1"),
            ("pc_pad", "/// Bad PC pad addr (`0x004999af`).\n", "pc_unmapped=1"),
        ):
            with self.subTest(label=label), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                (root / "scripts" / "data").mkdir(parents=True)
                (root / "crates" / "demo").mkdir(parents=True)
                script_copy = root / "scripts" / "verify_decomp_symbols.py"
                shutil.copy2(SCRIPTS_DIR / "verify_decomp_symbols.py", script_copy)
                vds.write_range_map(
                    root / "scripts" / "data" / "code_ranges.bin",
                    slus,
                    slpm,
                    sh2pc,
                    runs,
                )
                (root / "crates" / "demo" / "lib.rs").write_text(comment, encoding="utf-8")
                res = subprocess.run(
                    [sys.executable, str(script_copy), "--strict"],
                    cwd=root,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(res.returncode, 1, msg=res.stdout + res.stderr)
                self.assertIn(expected, res.stdout)

    def test_strict_cli_passes_on_workspace(self) -> None:
        res = subprocess.run(
            [sys.executable, str(SCRIPTS_DIR / "verify_decomp_symbols.py"), "--strict"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(res.returncode, 0, msg=res.stdout + res.stderr)
        self.assertIn("pc_code_runs=", res.stdout)
        self.assertIn("non_code_literal=6", res.stdout)
        self.assertIn("ps2_unmapped=0", res.stdout)
        self.assertIn("pc_unmapped=0", res.stdout)


if __name__ == "__main__":
    unittest.main()
