"""Unit tests for scripts/check_privacy.py (SH2-266)."""

from __future__ import annotations

import re
import unittest
from pathlib import Path

import check_privacy


class CheckPrivacyTests(unittest.TestCase):
    def test_allows_generic_sanitizer_prefix_and_synthetic_users(self) -> None:
        sample = "\n".join(
            [
                's = redact_prefixed_segment(&s, "/home/", "<HOME>/");',
                'sanitize_text("loaded /home/alice/dev/SH2/save.bin");',
                'sanitize_text(r"win C:\\Users\\Bob\\Documents\\SH2");',
                'jira_url = "https://your-org.atlassian.net";',
                'email = "contributor@users.noreply.github.com";',
            ]
        )
        violations = check_privacy.scan_text("crates/sh2-debug/src/sanitize.rs", sample)
        self.assertEqual(violations, [])

    def test_flags_real_developer_home_paths(self) -> None:
        sample = "\n".join(
            [
                'let p = "/home/jsmith/dev/SH2/file.rs";',
                'let m = "/Users/jdoe/Desktop/secret.txt";',
                r'let w = "C:\Users\jsmith\Documents\SH2";',
                'let w_fwd = "C:/Users/jsmith/Documents/SH2";',
                r'let w_esc = "C:\\Users\\jsmith\\Documents\\SH2";',
            ]
        )
        violations = check_privacy.scan_text("crates/sh2-app/src/main.rs", sample)
        self.assertEqual(len(violations), 5)
        self.assertTrue(all(v.rule == "hardcoded-home-path" for v in violations))

    def test_flags_personal_emails_jira_hosts_and_legacy_branch_prefix(self) -> None:
        prefix = "mb" + "-u/Core/SH2-1"
        sample = "\n".join(
            [
                'authors = ["Jane Doe <jdoe99@gmail.com>"]',
                'url = "https://myteam.atlassian.net/browse/SH2-1"',
                f"branch = {prefix}",
            ]
        )
        violations = check_privacy.scan_text("Cargo.toml", sample)
        rules = [v.rule for v in violations]
        self.assertEqual(
            rules,
            ["personal-email", "private-jira-host", "identifying-branch-prefix"],
        )

    def test_extra_denylist_patterns(self) -> None:
        extra = [("denylist:secretcorp", re.compile("secretcorp", re.IGNORECASE))]
        violations = check_privacy.scan_text(
            "README.md",
            "Hosted at https://internal.SecretCorp.example",
            extra_patterns=extra,
        )
        self.assertEqual(len(violations), 1)
        self.assertEqual(violations[0].rule, "denylist:secretcorp")

    def test_current_repo_passes_privacy_audit(self) -> None:
        repo_root = Path(__file__).resolve().parent.parent
        violations = check_privacy.scan_repository(repo_root)
        self.assertEqual(violations, [], f"Unexpected violations: {violations}")


if __name__ == "__main__":
    unittest.main()
