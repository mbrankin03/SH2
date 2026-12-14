#!/usr/bin/env python3
"""Unit tests for `scripts/check_orphaned_parity_helpers.py` (`SH2-293`)."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import check_orphaned_parity_helpers as checker


def write_files(root: Path, files: dict[str, str]) -> None:
    for rel, content in files.items():
        p = root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(content, encoding="utf-8")


BASE_MANIFEST = """
scan_paths = ["crates/sh2-core/src/effects"]
consumer_crates = ["sh2-app", "sh2-renderer"]
"""


class OrphanedParityHelperTests(unittest.TestCase):
    def test_direct_and_transitive_consumer_calls_pass(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_files(
                root,
                {
                    "scripts/data/parity_wiring_manifest.toml": BASE_MANIFEST,
                    "crates/sh2-core/src/effects/sample.rs": """
pub fn leaf_helper(x: f32) -> [f32; 4] {
    [x, x, x, 1.0]
}
pub fn mid_helper(x: f32) -> [f32; 4] {
    leaf_helper(x)
}
pub struct FxRunner;
impl FxRunner {
    pub fn step(&mut self) {
        let _ = mid_helper(1.0);
    }
}
""",
                    "crates/sh2-app/src/main.rs": """
fn run(r: &mut FxRunner) {
    r.step();
}
""",
                },
            )
            rc = checker.run_check(root, root / "scripts/data/parity_wiring_manifest.toml")
            self.assertEqual(rc, 0)

    def test_cfg_test_and_pub_use_do_not_count_as_callers(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_files(
                root,
                {
                    "scripts/data/parity_wiring_manifest.toml": BASE_MANIFEST,
                    "crates/sh2-core/src/effects/orphan.rs": """
pub fn orphan_parity_fix() -> u32 {
    42
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn t() {
        assert_eq!(orphan_parity_fix(), 42);
    }
}
""",
                    "crates/sh2-core/src/lib.rs": "pub use effects::orphan::orphan_parity_fix;\n",
                    "crates/sh2-app/src/main.rs": """
use sh2_core::orphan_parity_fix;
#[cfg(test)]
fn only_in_test() {
    let _ = orphan_parity_fix();
}
""",
                },
            )
            rc = checker.run_check(root, root / "scripts/data/parity_wiring_manifest.toml")
            self.assertEqual(rc, 1)

    def test_parity_wired_tag_outside_scan_paths_is_enforced(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_files(
                root,
                {
                    "scripts/data/parity_wiring_manifest.toml": BASE_MANIFEST,
                    "crates/sh2-core/src/camera/special.rs": """
// @parity_wired
pub fn tagged_camera_fix() -> f32 {
    1.0
}
""",
                    "crates/sh2-app/src/main.rs": "fn main() {}\n",
                },
            )
            rc = checker.run_check(root, root / "scripts/data/parity_wiring_manifest.toml")
            self.assertEqual(rc, 1)

    def test_allowlisted_orphan_passes_and_stale_wired_allowlist_fails(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            manifest = BASE_MANIFEST + """
[[allowlist]]
symbol = "tracked_orphan"
file = "crates/sh2-core/src/effects/tracked.rs"
jira = "SH2-293"
reason = "Pending runtime wiring."
"""
            write_files(
                root,
                {
                    "scripts/data/parity_wiring_manifest.toml": manifest,
                    "crates/sh2-core/src/effects/tracked.rs": "pub fn tracked_orphan() -> u8 { 1 }\n",
                    "crates/sh2-app/src/main.rs": "fn main() {}\n",
                },
            )
            # Still orphaned -> allowlist permits it
            self.assertEqual(
                checker.run_check(root, root / "scripts/data/parity_wiring_manifest.toml"),
                0,
            )

            # Now wire it in sh2-app -> stale allowlist entry must fail!
            write_files(
                root,
                {"crates/sh2-app/src/main.rs": "fn main() { let _ = tracked_orphan(); }\n"},
            )
            self.assertEqual(
                checker.run_check(root, root / "scripts/data/parity_wiring_manifest.toml"),
                1,
            )

    def test_rust_char_literal_quote_and_lifetimes_do_not_corrupt_lexing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_files(
                root,
                {
                    "scripts/data/parity_wiring_manifest.toml": BASE_MANIFEST,
                    "crates/sh2-core/src/effects/quoted.rs": """
pub fn after_char_quote_helper<'a>(s: &'a str) -> &'a str {
    let _ = ('"', '{', '}', '\\'', '\\\\', '\\x22', '\\u{22}', b'"');
    s
}
""",
                    "crates/sh2-app/src/main.rs": """
fn escape_html<'a>(ch: char, s: &'a str, out: &mut String) -> &'a str {
    match ch {
        '"' => out.push_str("&quot;"),
        '\\'' => out.push_str("&#39;"),
        _ => out.push(ch),
    }
    after_char_quote_helper(s)
}
""",
                },
            )
            rc = checker.run_check(root, root / "scripts/data/parity_wiring_manifest.toml")
            self.assertEqual(rc, 0)

    def test_unrelated_generic_method_name_does_not_mask_orphaned_controller(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            write_files(
                root,
                {
                    "scripts/data/parity_wiring_manifest.toml": BASE_MANIFEST,
                    "crates/sh2-core/src/effects/unused_ctrl.rs": """
pub fn masked_orphan_helper() -> u8 {
    7
}
pub struct UnusedShadowController;
impl UnusedShadowController {
    pub fn update(&mut self) -> u8 {
        masked_orphan_helper()
    }
}
""",
                    "crates/sh2-app/src/main.rs": """
struct Camera;
impl Camera {
    fn update(&mut self) {}
}
fn main() {
    let mut c = Camera;
    c.update();
}
""",
                },
            )
            rc = checker.run_check(root, root / "scripts/data/parity_wiring_manifest.toml")
            self.assertEqual(rc, 1)


if __name__ == "__main__":
    unittest.main()
