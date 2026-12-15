#!/usr/bin/env python3
"""Unit tests for scripts/parity_check.py (SH2-342)."""

from __future__ import annotations

import unittest

import parity_check


class ParityCheckTests(unittest.TestCase):
    def test_bare_jira_key_does_not_satisfy_const_citation(self) -> None:
        lines = [
            "/// Visual tweak for SH2-223.",
            "pub const MAX_NORMALIZED_SPECULAR_COMPONENT: f32 = 1.35;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-renderer/src/skeletal/material.rs",
            lines,
            {2},
        )
        self.assertEqual([f.kind for f in findings], ["uncited_const"])

    def test_decomp_hex_address_satisfies_const_citation(self) -> None:
        lines = [
            "/// `sh2pc.exe` `ActorOpaqueDraw` (`0x00501a50`): specular scale 1/128.",
            "pub const PS2_SPECULAR_COLOR_SCALE: f32 = 1.0 / 128.0;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-renderer/src/skeletal/material.rs",
            lines,
            {2},
        )
        self.assertEqual(findings, [])

    def test_static_uncited_const_is_caught(self) -> None:
        lines = [
            "// Guessed flashlight sweep.",
            "static SWEEP_RATE: f32 = 0.28;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-core/src/timing.rs",
            lines,
            {2},
        )
        self.assertEqual([f.kind for f in findings], ["uncited_const"])

    def test_native_upgrade_tag_allowed(self) -> None:
        lines = [
            "/// Modern `native-upgrade` PCSS penumbra search radius.",
            "const PCSS_LIGHT_SIZE: f32 = 0.024;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-renderer/src/shadow/pcss.rs",
            lines,
            {2},
        )
        self.assertEqual(findings, [])

    def test_assets_sh2ee_leak_is_caught(self) -> None:
        lines = [
            "// Apply ChainsawSoundFix loop start patch unconditionally.",
            "let skip = 0x12180;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-assets/src/formats/sound/mod.rs",
            lines,
            {1},
        )
        self.assertEqual([f.kind for f in findings], ["assets_sh2ee_leak"])

    def test_sh2ee_symbol_outside_assets_is_not_assets_leak(self) -> None:
        lines = [
            "/// `SH2:EE` blood scale constant (`BloodColor.cpp`).",
            "pub const SH2EE_BLOOD_SIZE_SCALE: f32 = 0.75;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-core/src/effects/blood/types.rs",
            lines,
            {2},
        )
        self.assertEqual(findings, [])

    def test_cfg_test_lines_are_ignored(self) -> None:
        lines = [
            "pub fn foo() {}",
            "#[cfg(test)]",
            "mod tests {",
            "    const TEST_MAGIC: f32 = 42.5;",
            "}",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-core/src/foo.rs",
            lines,
            {4},
        )
        self.assertEqual(findings, [])

    def test_exempt_qa_tooling_paths_skipped(self) -> None:
        self.assertFalse(parity_check.is_audited_src("crates/sh2-app/src/stage_sweep/prefetch.rs"))
        self.assertFalse(parity_check.is_audited_src("crates/sh2-ui/src/dev_console.rs"))
        self.assertTrue(parity_check.is_audited_src("crates/sh2-app/src/rooms/combat_arena/camera_wiring/lighting/mod.rs"))
        self.assertTrue(parity_check.is_audited_src("crates/sh2-assets/src/formats/sound/mod.rs"))


if __name__ == "__main__":
    unittest.main()
