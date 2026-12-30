#!/usr/bin/env python3
"""Unit tests for scripts/verify_decomp_symbols.py and scripts/decomp_range_map.py (SH2-481)."""

from __future__ import annotations

import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import decomp_range_map as drm  # noqa: E402
import verify_decomp_symbols as vds  # noqa: E402

REPO_ROOT = SCRIPTS_DIR.parent


def _make_index(
    label: str,
    pairs: list[tuple[int, int]],
    *,
    strict_runs: bool = False,
) -> drm.SymbolIndex:
    idx = drm.SymbolIndex(label)
    if strict_runs:
        idx.load_pairs(
            pairs,
            require_non_empty_size=True,
            require_disjoint=True,
            bounds=(drm.PC_TEXT_MIN, drm.PC_TEXT_MAX),
        )
    else:
        idx.load_pairs(pairs)
    return idx


def _write_synthetic_pe(path: Path, text_bytes: bytes, *, opt_magic: int = drm.PE32_MAGIC) -> None:
    """Write a minimal valid 32-bit PE with a single `.text` section matching `sh2pc.exe` bounds."""
    assert len(text_bytes) == drm.PC_TEXT_MAX - drm.PC_TEXT_MIN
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
    struct.pack_into("<H", buf, e_lfanew + 24, opt_magic)
    struct.pack_into("<I", buf, e_lfanew + 24 + 28, 0x0040_0000)  # ImageBase
    buf[sec_off : sec_off + 8] = b".text\x00\x00\x00"
    struct.pack_into(
        "<IIII",
        buf,
        sec_off + 8,
        len(text_bytes),
        drm.PC_TEXT_MIN - 0x0040_0000,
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

    def test_range_map_round_trip_and_v1_compat(self) -> None:
        slus = _make_index("SLUS", [(0x0010_0000, 0x10)])
        slpm = _make_index("SLPM", [(0x0010_0040, 0x08)])
        sh2pc = _make_index("sh2pc", [(0x004A_2A50, 0x4B2)])
        runs = _make_index("runs", [(0x0040_1000, 0x200), (0x004A_2A50, 0x4B2)], strict_runs=True)
        with tempfile.TemporaryDirectory() as tmp:
            v2_path = Path(tmp) / "v2.bin"
            drm.write_range_map(v2_path, slus, slpm, sh2pc, runs)
            out_s, out_p, out_c, out_r = (
                drm.SymbolIndex("s"),
                drm.SymbolIndex("p"),
                drm.SymbolIndex("c"),
                drm.SymbolIndex("r"),
            )
            self.assertEqual(drm.load_range_map(v2_path, out_s, out_p, out_c, out_r), (1, 1, 1))
            self.assertEqual(out_r.raw_pairs(), runs.raw_pairs())

            v1_path = Path(tmp) / "v1.bin"
            drm.write_range_map(v1_path, slus, slpm, sh2pc)
            out_r_v1 = drm.SymbolIndex("r_v1")
            self.assertEqual(drm.load_range_map(v1_path, out_s, out_p, out_c, out_r_v1), (1, 1, 1))
            self.assertEqual(out_r_v1.ranges, [])

    def test_range_map_validation_rejects_bad_runs_and_headers(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            bad_magic = Path(tmp) / "bad.bin"
            bad_magic.write_bytes(zlib.compress(b"NOPE" + b"\x00" * 12))
            with self.assertRaises(ValueError):
                drm.load_range_map(bad_magic, drm.SymbolIndex("s"), drm.SymbolIndex("p"), drm.SymbolIndex("c"))

            truncated = Path(tmp) / "trunc.bin"
            truncated.write_bytes(zlib.compress(b"SH2R" + struct.pack("<III", 1, 0, 0)))
            with self.assertRaises(ValueError):
                drm.load_range_map(truncated, drm.SymbolIndex("s"), drm.SymbolIndex("p"), drm.SymbolIndex("c"))

        # Zero-length, overlapping, and out-of-bounds pc_code_runs must raise ValueError.
        for bad_pairs in (
            [(0x0040_1000, 0)],
            [(0x0040_1000, 0x20), (0x0040_1010, 0x20)],
            [(0x0040_1020, 0x10), (0x0040_1000, 0x10)],
            [(0x0040_0FF0, 0x20)],
            [(0x0062_8FF0, 0x20)],
        ):
            with self.subTest(bad_pairs=bad_pairs), self.assertRaises(ValueError):
                _make_index("runs", bad_pairs, strict_runs=True)

    def test_unmapped_ps2_and_range_end_prefix_strictness(self) -> None:
        runs = _make_index(
            "runs",
            [
                (0x0049_9800, 0x0049_99A8 - 0x0049_9800),  # 0x004999a8 is first pad byte
                (0x004A_2A50, 0x004A_2F02 - 0x004A_2A50),  # 0x004a2f02 is first pad byte
                (0x004B_1500, 0x40),
                (0x0057_1200, 0x80),
            ],
            strict_runs=True,
        )
        lines = [
            "/// Unmapped PS2 symbol (`0x00100001`).",
            "/// Eddie indirect (`0x004b151b`) and stage indirect (`0x00571234`).",
            "/// Valid hex range end (`0x004a2760..0x004a2f02`).",
            "/// Valid FUN range end (`FUN_00499800..0x004999a8`).",
            "/// Invalid ellipsis (`...0x004a2f02`).",
            "/// Invalid bare dots (`..0x004a2f02`).",
            "/// Invalid word prefix (`foo..0x004a2f02`).",
            "/// Standalone padding (`0x004a2f02`), align gap (`0x004999af`), tail (`0x00628000`).",
            "/// Outside code gap (PS2 BSS `0x003c7ed0`, PE base `0x00400000`).",
        ]
        stats = vds.audit_doc_lines(
            "crates/sh2-core/src/example.rs",
            lines,
            slus=_make_index("SLUS", [(0x0010_0100, 0x20)]),
            slpm=_make_index("SLPM", []),
            sh2pc=_make_index("sh2pc", [(0x004A_2760, 0x20)]),
            pc_code_runs=runs,
        )
        self.assertEqual(stats.exact_hits, 1)  # 0x004a2760
        self.assertEqual(stats.pc_text_indirect_hits, 4)  # 0x004b151b, 0x00571234, ..0x004a2f02, ..0x004999a8
        self.assertEqual(stats.ps2_unmapped, [("crates/sh2-core/src/example.rs", 1, "0x00100001")])
        self.assertEqual(
            stats.pc_unmapped,
            [
                ("crates/sh2-core/src/example.rs", 5, "0x004a2f02"),
                ("crates/sh2-core/src/example.rs", 6, "0x004a2f02"),
                ("crates/sh2-core/src/example.rs", 7, "0x004a2f02"),
                ("crates/sh2-core/src/example.rs", 8, "0x004a2f02"),
                ("crates/sh2-core/src/example.rs", 8, "0x004999af"),
                ("crates/sh2-core/src/example.rs", 8, "0x00628000"),
            ],
        )

    def test_non_code_literals_require_file_and_context(self) -> None:
        slus, slpm = _make_index("s", []), _make_index("p", [])
        sh2pc = _make_index("c", [(0x004A_2A50, 0x4B2)])
        runs = _make_index("runs", [(0x004E_4942, 0x10)], strict_runs=True)

        # Positive cases matching verified repository files and literal phrasing.
        for rel, line in (
            ("crates/sh2-assets/src/formats/glb/mod.rs", '/// GLB BIN chunk type (`"BIN\\0"` = `0x004E4942`).'),
            ("crates/sh2-core/src/world/elevator_panel.rs", "/// `1` = Blue (`0x00606080`, `sh2pc.exe` `0x004a2e55`)."),
            ("crates/sh2-core/src/world/elevator_panel.rs", "/// `4` = Green (`0x00608060`, `sh2pc.exe` `0x004a2e71`)."),
            ("crates/sh2-ui/src/puzzle_hud/cursor.rs", "//! RGB tint (`0x00606080` Blue, `0x00608060` Green)."),
            ("crates/sh2-ui/src/puzzle_hud/overlays.rs", "/// calls `FUN_004a2a50(4)` -> Green tint `0x00608060`)."),
        ):
            with self.subTest(pos=(rel, line)):
                st = vds.audit_doc_lines(rel, [line], slus=slus, slpm=slpm, sh2pc=sh2pc, pc_code_runs=runs)
                self.assertGreaterEqual(st.non_code_literal_hits, 1)
                self.assertEqual(st.pc_unmapped, [])

        # Negative cases: fabricated code citations reusing the same hex values must be rejected.
        for rel, line in (
            ("crates/sh2-core/src/world/elevator_panel.rs", "/// Calls `FUN_00606080` (`0x00606080`) in `sh2pc.exe`."),
            ("crates/sh2-core/src/world/elevator_panel.rs", "/// Blue (`0x00606080`) calls `FUN_00606080`."),
            ("crates/sh2-ui/src/puzzle_hud/cursor.rs", "//! `FUN_00608060` (`0x00608060`) Green tint."),
            ("crates/sh2-assets/src/formats/glb/mod.rs", "/// `0x004e4942` in sh2pc.exe."),
            ("crates/sh2-core/src/ai/fake.rs", "/// Blue (`0x00606080`)."),
            ("crates/sh2-ui/src/puzzle_hud/cursor.rs", "/// `sh2pc.exe` `0x00606080` Blue."),
        ):
            with self.subTest(neg=(rel, line)):
                st = vds.audit_doc_lines(rel, [line], slus=slus, slpm=slpm, sh2pc=sh2pc, pc_code_runs=runs)
                self.assertEqual(st.non_code_literal_hits, 0)
                if "0x004e4942" not in line.lower():
                    self.assertEqual(len(st.pc_unmapped), 1)
                else:
                    # `0x004e4942` is classified as code (`pc_text_indirect`), never `non_code_literal`.
                    self.assertEqual(st.pc_text_indirect_hits, 1)

        # Mixed lines: a valid tint literal must not excuse a second code-like occurrence.
        for line in (
            "/// Blue (`0x00606080`), see `sh2pc.exe` `0x00606080`.",
            "/// Blue (`0x00606080`) and calls `0x00606080`!",
        ):
            with self.subTest(mixed=line):
                st = vds.audit_doc_lines(
                    "crates/sh2-core/src/world/elevator_panel.rs",
                    [line],
                    slus=slus,
                    slpm=slpm,
                    sh2pc=sh2pc,
                    pc_code_runs=runs,
                )
                self.assertEqual(st.non_code_literal_hits, 1)
                self.assertEqual(
                    st.pc_unmapped,
                    [("crates/sh2-core/src/world/elevator_panel.rs", 1, "0x00606080")],
                )

    def test_legacy_missing_code_runs_restricts_fallback(self) -> None:
        stats = vds.audit_doc_lines(
            "crates/sh2-core/src/example.rs",
            ["/// Stage `0x00571234`, non-stage `0x004b151b`, pad `0x00606081`."],
            slus=_make_index("s", []),
            slpm=_make_index("p", []),
            sh2pc=_make_index("c", []),
            pc_code_runs=None,
        )
        self.assertEqual(stats.pc_text_indirect_hits, 1)  # 0x00571234 only
        self.assertEqual(
            stats.pc_unmapped,
            [
                ("crates/sh2-core/src/example.rs", 1, "0x004b151b"),
                ("crates/sh2-core/src/example.rs", 1, "0x00606081"),
            ],
        )

    def test_extract_pc_code_runs_filters_padding_and_checks_pe32_magic(self) -> None:
        text = bytearray(b"\x55" * (drm.PC_TEXT_MAX - drm.PC_TEXT_MIN))
        text[0x10:0x18] = b"\x90" * 8
        text[0x20:0x24] = b"\xcc" * 4
        text[0x30:0x34] = b"\x00" * 4  # 4-byte imm operand must stay code
        text[-32:] = b"\x00" * 32
        with tempfile.TemporaryDirectory() as tmp:
            pe_path = Path(tmp) / "sh2pc.exe"
            _write_synthetic_pe(pe_path, bytes(text))
            self.assertEqual(
                drm.extract_pc_code_runs(pe_path),
                [
                    (drm.PC_TEXT_MIN, 0x10),
                    (drm.PC_TEXT_MIN + 0x18, 0x08),
                    (drm.PC_TEXT_MIN + 0x24, len(text) - 32 - 0x24),
                ],
            )
            bad_pe = Path(tmp) / "pe64.exe"
            _write_synthetic_pe(bad_pe, bytes(text), opt_magic=0x020B)
            with self.assertRaises(ValueError):
                drm.extract_pc_code_runs(bad_pe)

    def test_strict_cli_fails_on_unmapped_ps2_pc_padding_and_legacy_v1(self) -> None:
        slus = _make_index("SLUS", [(0x0010_0100, 0x20)])
        slpm = _make_index("SLPM", [])
        sh2pc = _make_index("sh2pc", [(0x004A_2760, 0x20)])
        runs = _make_index("runs", [(0x004A_2A50, 0x10)], strict_runs=True)
        for label, comment, embed_runs, expected in (
            ("ps2", "/// Bad PS2 addr (`0x00100001`).\n", True, "ps2_unmapped=1"),
            ("pc_pad", "/// Bad PC pad addr (`0x004999af`).\n", True, "pc_unmapped=1"),
            ("legacy_v1", "/// Clean (`0x00571234`).\n", False, "--strict requires pc_code_runs"),
        ):
            with self.subTest(label=label), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                (root / "scripts" / "data").mkdir(parents=True)
                (root / "crates" / "demo").mkdir(parents=True)
                script_copy = root / "scripts" / "verify_decomp_symbols.py"
                shutil.copy2(SCRIPTS_DIR / "verify_decomp_symbols.py", script_copy)
                shutil.copy2(SCRIPTS_DIR / "decomp_range_map.py", root / "scripts" / "decomp_range_map.py")
                drm.write_range_map(
                    root / "scripts" / "data" / "code_ranges.bin",
                    slus,
                    slpm,
                    sh2pc,
                    runs if embed_runs else None,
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

    def test_wgsl_comment_citations_and_non_comment_hex_ignored(self) -> None:
        slus = _make_index("SLUS", [(0x0010_0100, 0x20)])
        slpm = _make_index("SLPM", [])
        sh2pc = _make_index("sh2pc", [(0x004A_2760, 0x20)])
        runs = _make_index("runs", [(0x004B_1500, 0x40)], strict_runs=True)
        lines = [
            "// Valid PS2 citation (`0x00100100`) and PC citation (`0x004a2760`).",
            "    // Indented PC indirect (`0x004b151b`) and PS2 rodata (`0x002ab5c0`).",
            "// Unmapped PS2 citation (`0x00100001`).",
            "// Unmapped PC padding citation (`0x004999af`).",
            "const IGNORED_PS2_CODE_HEX: u32 = 0x00100001u;",
            "let ignored_pc_code_hex: u32 = 0x004999afu;",
        ]
        stats = vds.audit_doc_lines(
            "crates/sh2-renderer/src/example.wgsl",
            lines,
            slus=slus,
            slpm=slpm,
            sh2pc=sh2pc,
            pc_code_runs=runs,
        )
        self.assertEqual(stats.exact_hits, 2)
        self.assertEqual(stats.pc_text_indirect_hits, 1)
        self.assertEqual(stats.ps2_rodata_hits, 1)
        self.assertEqual(
            stats.ps2_unmapped,
            [("crates/sh2-renderer/src/example.wgsl", 3, "0x00100001")],
        )
        self.assertEqual(
            stats.pc_unmapped,
            [("crates/sh2-renderer/src/example.wgsl", 4, "0x004999af")],
        )

    def test_strict_cli_catches_unmapped_wgsl_citations(self) -> None:
        slus = _make_index("SLUS", [(0x0010_0100, 0x20)])
        slpm = _make_index("SLPM", [])
        sh2pc = _make_index("sh2pc", [(0x004A_2760, 0x20)])
        runs = _make_index("runs", [(0x004A_2A50, 0x10)], strict_runs=True)
        for label, wgsl_src, expected_rc, expected_text in (
            (
                "wgsl_valid",
                "// Valid PS2 `0x00100100` & PC `0x004a2760`.\nconst RAW: u32 = 0x00100001u;\n",
                0,
                "ps2_unmapped=0",
            ),
            (
                "wgsl_ps2_unmapped",
                "// Bad WGSL PS2 addr (`0x00100001`).\n",
                1,
                "ps2_unmapped=1",
            ),
            (
                "wgsl_pc_unmapped",
                "// Bad WGSL PC pad addr (`0x004999af`).\n",
                1,
                "pc_unmapped=1",
            ),
        ):
            with self.subTest(label=label), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                (root / "scripts" / "data").mkdir(parents=True)
                (root / "crates" / "demo").mkdir(parents=True)
                script_copy = root / "scripts" / "verify_decomp_symbols.py"
                shutil.copy2(SCRIPTS_DIR / "verify_decomp_symbols.py", script_copy)
                shutil.copy2(SCRIPTS_DIR / "decomp_range_map.py", root / "scripts" / "decomp_range_map.py")
                drm.write_range_map(
                    root / "scripts" / "data" / "code_ranges.bin",
                    slus,
                    slpm,
                    sh2pc,
                    runs,
                )
                (root / "crates" / "demo" / "shader.wgsl").write_text(wgsl_src, encoding="utf-8")
                res = subprocess.run(
                    [sys.executable, str(script_copy), "--strict"],
                    cwd=root,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(res.returncode, expected_rc, msg=res.stdout + res.stderr)
                self.assertIn(expected_text, res.stdout)

    def test_strict_cli_passes_on_workspace_from_other_cwd(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            res = subprocess.run(
                [sys.executable, str(SCRIPTS_DIR / "verify_decomp_symbols.py"), "--strict"],
                cwd=tmp,
                capture_output=True,
                text=True,
                check=False,
            )
        self.assertEqual(res.returncode, 0, msg=res.stdout + res.stderr)
        self.assertIn("pc_code_runs=7876", res.stdout)
        self.assertIn("non_code_literal=6", res.stdout)
        self.assertIn("ps2_unmapped=0", res.stdout)
        self.assertIn("pc_unmapped=0", res.stdout)


if __name__ == "__main__":
    unittest.main()
