#!/usr/bin/env python3
"""Repository-wide privacy and anonymity guardrail (SH2-266).

Scans all Git-tracked text files for accidentally committed developer
identifiers without embedding any personal strings in this script itself:

1. Hardcoded developer home directories (`/home/<user>/`, `/Users/<user>/`,
   `C:\\Users\\<user>\\`) outside synthetic unit-test fixtures (`alice`, `bob`,
   `user`, `tester`, `dev`, `runner`, `example`).
2. Consumer/personal email addresses (e.g. `@gmail.com`, `@outlook.com`,
   `@hotmail.com`, `@yahoo.com`, `@icloud.com`, `@proton.me`, `@protonmail.com`).
3. Private Jira Cloud hostnames (`*.atlassian.net` other than `your-org` /
   `example`).
4. Identifying legacy personal branch prefixes.
5. Optional extra denylist terms supplied via `--deny-file <path>` (one regex
   per line, `#` comments ignored) or `SH2_PRIVACY_DENYLIST` (comma-separated)
   for local pre-release sweeps.

Exit code 0 on clean pass, 1 if any violations are found.
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable, Sequence

# Synthetic placeholder usernames allowed in unit-test fixtures (e.g. bug_reporter/sanitize.rs).
SYNTHETIC_USERNAMES = frozenset(
    {
        "alice",
        "bob",
        "james",
        "user",
        "username",
        "tester",
        "dev",
        "runner",
        "example",
        "player",
    }
)

HOME_PATH_RE = re.compile(
    r"(?:(?:/home/|/Users/)([A-Za-z0-9._-]+)/|(?:[A-Za-z]:(?:\\{1,2}|/)Users(?:\\{1,2}|/))([A-Za-z0-9._-]+)(?:\\{1,2}|/))",
    re.IGNORECASE,
)

CONSUMER_EMAIL_RE = re.compile(
    r"[A-Za-z0-9._%+-]+@(?:gmail|googlemail|outlook|hotmail|live|yahoo|icloud|me|proton|protonmail)\.[A-Za-z]{2,}",
    re.IGNORECASE,
)

JIRA_HOST_RE = re.compile(
    r"https?://([A-Za-z0-9-]+)\.atlassian\.net",
    re.IGNORECASE,
)
ALLOWED_JIRA_SUBDOMAINS = frozenset({"your-org", "example", "example-org", "company"})

# Split the prefix across literals so this guardrail script never matches itself.
LEGACY_BRANCH_PREFIX = "mb" + "-u/"
LEGACY_BRANCH_RE = re.compile(re.escape(LEGACY_BRANCH_PREFIX), re.IGNORECASE)

# Files that are expected to be binary and skipped during text scanning.
BINARY_SUFFIXES = frozenset(
    {
        ".png",
        ".jpg",
        ".jpeg",
        ".webp",
        ".bmp",
        ".ico",
        ".gif",
        ".otf",
        ".ttf",
        ".bin",
        ".wav",
        ".ogg",
        ".mp3",
        ".exe",
        ".dll",
        ".so",
        ".dylib",
        ".zip",
        ".gz",
        ".xz",
        ".pdf",
    }
)

# Files whose own purpose is to document or test the privacy rules.
SELF_EXEMPT_PATHS = frozenset(
    {
        "scripts/check_privacy.py",
        "scripts/test_check_privacy.py",
    }
)


@dataclass(frozen=True)
class Violation:
    path: str
    line_no: int
    rule: str
    snippet: str


def is_binary_path(rel_path: str) -> bool:
    return Path(rel_path).suffix.lower() in BINARY_SUFFIXES


def scan_text(
    rel_path: str,
    text: str,
    extra_patterns: Sequence[tuple[str, re.Pattern[str]]] = (),
) -> list[Violation]:
    """Scan a single file's text and return all privacy violations."""
    if rel_path in SELF_EXEMPT_PATHS or is_binary_path(rel_path):
        return []

    violations: list[Violation] = []
    for idx, line in enumerate(text.splitlines(), start=1):
        # 1. Developer home paths
        for match in HOME_PATH_RE.finditer(line):
            username = (match.group(1) or match.group(2) or "").lower()
            if username and username not in SYNTHETIC_USERNAMES:
                violations.append(
                    Violation(
                        path=rel_path,
                        line_no=idx,
                        rule="hardcoded-home-path",
                        snippet=line.strip()[:160],
                    )
                )
                break

        # 2. Consumer/personal emails
        if CONSUMER_EMAIL_RE.search(line):
            violations.append(
                Violation(
                    path=rel_path,
                    line_no=idx,
                    rule="personal-email",
                    snippet=line.strip()[:160],
                )
            )

        # 3. Private Jira Cloud hostnames
        for match in JIRA_HOST_RE.finditer(line):
            subdomain = match.group(1).lower()
            if subdomain not in ALLOWED_JIRA_SUBDOMAINS:
                violations.append(
                    Violation(
                        path=rel_path,
                        line_no=idx,
                        rule="private-jira-host",
                        snippet=line.strip()[:160],
                    )
                )
                break

        # 4. Identifying legacy branch prefix
        if LEGACY_BRANCH_RE.search(line):
            violations.append(
                Violation(
                    path=rel_path,
                    line_no=idx,
                    rule="identifying-branch-prefix",
                    snippet=line.strip()[:160],
                )
            )

        # 5. Optional caller-supplied denylist terms
        for rule_name, pattern in extra_patterns:
            if pattern.search(line):
                violations.append(
                    Violation(
                        path=rel_path,
                        line_no=idx,
                        rule=rule_name,
                        snippet=line.strip()[:160],
                    )
                )

    return violations


def load_extra_patterns(
    deny_file: Path | None, env_denylist: str | None
) -> list[tuple[str, re.Pattern[str]]]:
    patterns: list[tuple[str, re.Pattern[str]]] = []
    if deny_file is not None:
        for raw in deny_file.read_text(encoding="utf-8").splitlines():
            term = raw.strip()
            if not term or term.startswith("#"):
                continue
            patterns.append((f"denylist:{term}", re.compile(term, re.IGNORECASE)))
    if env_denylist:
        for raw in env_denylist.split(","):
            term = raw.strip()
            if term:
                patterns.append((f"denylist:{term}", re.compile(re.escape(term), re.IGNORECASE)))
    return patterns


def list_tracked_files(repo_root: Path) -> list[str]:
    proc = subprocess.run(
        ["git", "-C", str(repo_root), "ls-files", "-z"],
        check=True,
        capture_output=True,
    )
    return [p for p in proc.stdout.decode("utf-8", errors="replace").split("\0") if p]


def scan_repository(
    repo_root: Path,
    extra_patterns: Sequence[tuple[str, re.Pattern[str]]] = (),
    files: Iterable[str] | None = None,
) -> list[Violation]:
    rel_paths = list(files) if files is not None else list_tracked_files(repo_root)
    all_violations: list[Violation] = []
    for rel_path in rel_paths:
        if rel_path in SELF_EXEMPT_PATHS or is_binary_path(rel_path):
            continue
        full_path = repo_root / rel_path
        if not full_path.is_file():
            continue
        try:
            raw = full_path.read_bytes()
        except OSError:
            continue
        if b"\x00" in raw[:8192]:
            continue
        text = raw.decode("utf-8", errors="replace")
        all_violations.extend(scan_text(rel_path, text, extra_patterns))
    return all_violations


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Audit tracked repo files for PII leaks.")
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Repository root directory (default: parent of scripts/).",
    )
    parser.add_argument(
        "--deny-file",
        type=Path,
        default=None,
        help="Optional local-only file with extra case-insensitive regexes (one per line).",
    )
    args = parser.parse_args(argv)

    extra = load_extra_patterns(args.deny_file, os.environ.get("SH2_PRIVACY_DENYLIST"))
    violations = scan_repository(args.repo_root, extra_patterns=extra)

    if violations:
        print(f"ERROR: Found {len(violations)} privacy/anonymity violation(s):", file=sys.stderr)
        for v in violations:
            print(f"  {v.path}:{v.line_no}: [{v.rule}] {v.snippet}", file=sys.stderr)
        return 1

    print("OK: Privacy audit passed with 0 violations.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
