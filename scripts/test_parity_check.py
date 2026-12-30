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
        self.assertFalse(
            parity_check.is_audited_src("crates/sh2-assets/src/formats/texture/tests_native_sh2ee.rs")
        )
        self.assertFalse(parity_check.is_audited_src("crates/sh2-core/src/foo_test.rs"))
        self.assertTrue(
            parity_check.is_audited_src(
                "crates/sh2-app/src/rooms/combat_arena/camera_wiring/lighting/mod.rs"
            )
        )
        self.assertTrue(parity_check.is_audited_src("crates/sh2-assets/src/formats/sound/mod.rs"))

    def test_resolver_sh2ee_not_flagged_as_parser_leak(self) -> None:
        lines = [
            "pub const SH2EE_PROJECT_URL: &str = \"https://enhanced.townofsilenthill.com/SH2/\";",
            "// Reads ChainsawSoundFix from d3d8.ini",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-assets/src/resolver/sh2ee.rs",
            lines,
            {1, 2},
        )
        self.assertEqual(findings, [])

    def test_top_of_file_cfg_test_mod_decl_does_not_blind_linter(self) -> None:
        lines = [
            "#[cfg(test)]",
            "mod tests;",
            "",
            "// Uncited constant below a top-level test module declaration.",
            "pub const MYSTERY_THRESHOLD: f32 = 0.45;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-app/src/assets.rs",
            lines,
            {5},
        )
        self.assertEqual([f.kind for f in findings], ["uncited_const"])

    def test_hex_rhs_cannot_self_cite(self) -> None:
        lines = [
            "// Magic constant with no binary address.",
            "pub const MAGIC_MASK: u32 = 0x12345;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-core/src/foo.rs",
            lines,
            {2},
        )
        self.assertEqual([f.kind for f in findings], ["uncited_const"])

    def test_unverified_sh23ds_reference_is_caught(self) -> None:
        lines = [
            "// Copied shortcut from sh23ds without checking binary.",
            "let x = 1;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-core/src/foo.rs",
            lines,
            {1},
        )
        self.assertEqual([f.kind for f in findings], ["unverified_sh23ds"])

    def test_wgsl_is_audited_across_crates_and_respects_exemptions(self) -> None:
        self.assertTrue(parity_check.is_audited_src("crates/sh2-renderer/src/pipeline/geometry.wgsl"))
        self.assertTrue(parity_check.is_audited_src("crates/sh2-renderer/src/post/gtao.wgsl"))
        self.assertFalse(parity_check.is_audited_src("crates/sh2-renderer/tests/fixture.wgsl"))
        self.assertFalse(parity_check.is_audited_src("crates/other/src/shader.wgsl"))
        self.assertFalse(
            parity_check.is_audited_src("crates/sh2-app/src/synthetic_geometry/preview.wgsl")
        )

    def test_wgsl_uncited_const_and_override_caught(self) -> None:
        lines = [
            "// Visual tweak for SH2-494.",
            "const SPEC_BOOST: f32 = 1.35;",
            "override EXPOSURE_BIAS: f16 = 0.75h;",
            "const TAP_RADIUS: i32 = 8i;",
            "const CLUSTER_DIM: u32 = 16u;",
            "override NO_DEFAULT: f32;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-renderer/src/pipeline/pbr_world.wgsl",
            lines,
            {2, 3, 4, 5, 6},
        )
        self.assertEqual([f.kind for f in findings], ["uncited_const"] * 4)
        self.assertEqual([f.line_no for f in findings], [2, 3, 4, 5])
        self.assertIn("`//` citation", findings[0].message)

    def test_wgsl_trivial_literals_with_suffixes_allowed(self) -> None:
        lines = [
            "const Z0: i32 = 0;",
            "const Z1: u32 = 1u;",
            "const Z2: i32 = -2i;",
            "const F0: f32 = 0.0f;",
            "const F_HALF: f32 = 0.5;",
            "const F1: f32 = 1.0f;",
            "const H2: f16 = 2.0h;",
            "const INLINE_BLK: f32 = /* spacer */ 1.0f; // trailing",
            "const TRAILING_BLK: u32 = 0u /* zero */;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-renderer/src/post/shader.wgsl",
            lines,
            set(range(1, len(lines) + 1)),
        )
        self.assertEqual(findings, [])

    def test_wgsl_cited_const_and_comment_styles_allowed(self) -> None:
        lines = [
            "// `SLUS_202.28` `sh2gfw_Set_DepthFog` (0x00175df0): control scale.",
            "const FOG_SCALE: f32 = 4.0f;",
            "override PCSS_RADIUS: f32 = 0.024f; // native-upgrade PCSS search radius",
            "const HALF_TURN: f32 = /* math-derived: pi / 2 */ 1.57079633f;",
            "const RETAIL_CUTOFF: f32 = 0.939692; /* sh2pc.exe 0x0025bb80 */",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-renderer/src/fog/shader.wgsl",
            lines,
            {2, 3, 4, 5},
        )
        self.assertEqual(findings, [])

    def test_wgsl_hex_rhs_cannot_self_cite(self) -> None:
        cases = [
            (["// Magic bitmask with no binary address.", "const MAGIC_MASK: u32 = 0x12345u;"], ["uncited_const"]),
            (["const MAGIC_BLK: u32 = 0x12345u; /* not a citation */"], ["uncited_const"]),
            (["const MAGIC_CITED: u32 = 0x12345u; /* 0x00175df0 */"], []),
            (["const MAGIC_SLASH_BLK: u32 = 0x12345u; // /* unclosed"], ["uncited_const"]),
        ]
        for lines, expected in cases:
            with self.subTest(line=lines[-1]):
                findings = parity_check.audit_file_lines(
                    "crates/sh2-renderer/src/pipeline/geometry.wgsl",
                    lines,
                    {len(lines)},
                )
                self.assertEqual([f.kind for f in findings], expected)

    def test_wgsl_unverified_sh23ds_and_cfg_test_comment_not_skipped(self) -> None:
        lines = [
            "// #[cfg(test)]",
            "// mod tests {",
            "// Copied shortcut from sh23ds without verifying binary.",
            "const MAGIC: f32 = 1.5;",
            "// }",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-renderer/src/water/shader.wgsl",
            lines,
            {3, 4},
        )
        self.assertEqual([f.kind for f in findings], ["unverified_sh23ds", "uncited_const"])

    def test_wgsl_monolith_warning_over_500_loc(self) -> None:
        lines = ["// shader line"] * 501
        findings = parity_check.audit_file_lines(
            "crates/sh2-renderer/src/skeletal/skinning.wgsl",
            lines,
            {1},
        )
        self.assertEqual([f.kind for f in findings], ["monolith"])
        self.assertIn("501 LOC", findings[0].message)

    def test_wgsl_type_inferred_and_id_override_consts(self) -> None:
        lines = [
            "const INFERRED_F = 1.35;",
            "override INFERRED_OV = 0.25;",
            "const INFERRED_EXPR = (128.0 - 96.0) / 128.0;",
            "const INFERRED_SHIFT = 1u << 4u;",
            "const INFERRED_HEX = 0x12345u;",
            "const BC = 1.35 /* note */;",
            "const SP = 1.35 ;",
            "const NEG_P = -(1.5 + 0.5);",
            "const NOT_H = ~0x12345u;",
            "@id(0) override ID_TYPED: f32 = 0.25;",
            "@id(1) override ID_INFERRED = 0.75;",
            "@id(0x3u) override ID_HEX = 2.5;",
            "@id(0) override ID_UNINIT: f32;",
            "@id(2) override ID_TRIV: f32 = 1.0f;",
            "const INFERRED_TRIV = -0.5;",
            "const NON_NUM_REF = bar;",
            "const NON_NUM_NEG_REF = -bar;",
            "const NON_NUM_VEC = vec2<f32>(1.0, 2.0);",
            "const NON_NUM_BOOL = true;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-renderer/src/post/shader.wgsl",
            lines,
            set(range(1, len(lines) + 1)),
        )
        self.assertEqual([f.kind for f in findings], ["uncited_const"] * 12)
        self.assertEqual([f.line_no for f in findings], list(range(1, 13)))

    def test_wgsl_nested_and_multiline_block_comments(self) -> None:
        # Commented-out const across lines must not trigger.
        commented_out = [
            "/*",
            "const X: f32 = 1.35;",
            "*/",
        ]
        self.assertEqual(
            parity_check.audit_file_lines(
                "crates/sh2-renderer/src/pipeline/geometry.wgsl",
                commented_out,
                {2},
            ),
            [],
        )
        # Nested block comment closed before declaration must still catch X.
        nested_before = ["/* a /* b */ c */ const X: f32 = 1.35;"]
        findings = parity_check.audit_file_lines(
            "crates/sh2-renderer/src/pipeline/geometry.wgsl",
            nested_before,
            {1},
        )
        self.assertEqual([f.kind for f in findings], ["uncited_const"])
        # RHS hex cannot self-cite, while citation after nested block comment IS preserved.
        nested_cite = ["const X: u32 = 0x12345u; /* outer /* inner */ 0x00123456 */"]
        self.assertEqual(
            parity_check.audit_file_lines(
                "crates/sh2-renderer/src/pipeline/geometry.wgsl",
                nested_cite,
                {1},
            ),
            [],
        )
        # `//` inside an open `/*` must not close or disrupt multiline block-comment state.
        slash_in_block = [
            "/* note // 0x00123456",
            "const STILL_COMMENTED: f32 = 1.35;",
            "*/",
            "const AFTER_BLOCK: f32 = 1.35;",
        ]
        self.assertEqual(
            parity_check.audit_file_lines(
                "crates/sh2-renderer/src/pipeline/geometry.wgsl",
                slash_in_block,
                {2, 4},
            ),
            [],
        )
        # Prior-line RHS hex literal must not leak as a citation for the next WGSL const.
        prior_rhs = [
            "const PREV: u32 = 0x12345u;",
            "const NEXT: u32 = 0x67890u;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-renderer/src/pipeline/geometry.wgsl",
            prior_rhs,
            {1, 2},
        )
        self.assertEqual([f.line_no for f in findings], [1, 2])

    def test_wgsl_data_table_name_is_not_exempt(self) -> None:
        self.assertFalse(parity_check.is_data_table_file("crates/sh2-renderer/src/foo_lut.wgsl"))
        self.assertTrue(parity_check.is_data_table_file("crates/sh2-core/src/foo_lut.rs"))
        lines = [
            "// SLUS_202.28 0x00175df0 header only",
        ] + ["// filler"] * 10 + [
            "const UNSCOPED_VAL: f32 = 3.5;",
        ] + ["// filler"] * 495
        findings = parity_check.audit_file_lines(
            "crates/sh2-renderer/src/foo_lut.wgsl",
            lines,
            {12},
        )
        self.assertEqual([f.kind for f in findings], ["monolith", "uncited_const"])

    def test_wgsl_conservative_trivial_literals_flagged(self) -> None:
        lines = [
            "const SCI_ZERO: f32 = 0.0e0;",
            "const TRAILING_DOT: f32 = 1.;",
            "const LEADING_DOT: f32 = .5;",
            "const HEX_ZERO: u32 = 0x0u;",
            "const UPPER_SUFFIX: f32 = 1.0F;",
        ]
        findings = parity_check.audit_file_lines(
            "crates/sh2-renderer/src/post/shader.wgsl",
            lines,
            set(range(1, len(lines) + 1)),
        )
        self.assertEqual([f.kind for f in findings], ["uncited_const"] * 5)


if __name__ == "__main__":
    unittest.main()
