"""Rust source lexical sanitization helpers for `check_orphaned_parity_helpers.py` (`SH2-293`).

Strips comments, string literals, character/byte-character literals (without confusing Rust
lifetimes), `#[cfg(test)]` items, and `use`/`pub use` statements while preserving line counts.
"""

from __future__ import annotations

import re
from pathlib import Path

CHAR_LIT_RE = re.compile(
    r"b?'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]{1,6}\}|['\"\\nrt0])|[^'\\\n])'"
)
CFG_TEST_RE = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")
USE_STMT_RE = re.compile(r"(?:^|\n)\s*(?:pub(?:\([^)]*\))?\s+)?use\b[^;]*;", re.MULTILINE)


def is_test_rs_file(path: Path) -> bool:
    """Returns `True` for unit/integration test `.rs` files."""
    name = path.name
    if name in ("tests.rs", "test.rs") or name.endswith("_tests.rs") or name.endswith("_test.rs"):
        return True
    return "tests" in path.parts


def strip_comments_and_strings(src: str) -> str:
    """Replaces comments, string literals, and char literals with spaces, preserving line counts."""
    out: list[str] = []
    i = 0
    n = len(src)
    while i < n:
        ch = src[i]
        nxt = src[i + 1] if i + 1 < n else ""
        # Line comment
        if ch == "/" and nxt == "/":
            while i < n and src[i] != "\n":
                out.append(" ")
                i += 1
            continue
        # Block comment (supports Rust nesting)
        if ch == "/" and nxt == "*":
            depth = 1
            out.append("  ")
            i += 2
            while i < n and depth > 0:
                if src[i] == "/" and i + 1 < n and src[i + 1] == "*":
                    depth += 1
                    out.append("  ")
                    i += 2
                elif src[i] == "*" and i + 1 < n and src[i + 1] == "/":
                    depth -= 1
                    out.append("  ")
                    i += 2
                else:
                    out.append("\n" if src[i] == "\n" else " ")
                    i += 1
            continue
        # Rust character / byte-character literal (`'"'`, `'{'`, `'\''`, `b'"'`, `'\u{...}'`)
        # without confusing Rust lifetimes (`'a`, `'static`).
        if ch == "'" or (
            ch == "b"
            and nxt == "'"
            and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_"))
        ):
            m_char = CHAR_LIT_RE.match(src, i)
            if m_char:
                out.append(" " * (m_char.end() - i))
                i = m_char.end()
                continue
        # Raw string r#"..."#
        if ch == "r" and i + 1 < n and src[i + 1] in ('"', "#"):
            j = i + 1
            hashes = 0
            while j < n and src[j] == "#":
                hashes += 1
                j += 1
            if j < n and src[j] == '"':
                out.append(" " * (j - i + 1))
                i = j + 1
                end_seq = '"' + "#" * hashes
                while i < n:
                    if src.startswith(end_seq, i):
                        out.append(" " * len(end_seq))
                        i += len(end_seq)
                        break
                    out.append("\n" if src[i] == "\n" else " ")
                    i += 1
                continue
        # Normal string literal
        if ch == '"':
            out.append(" ")
            i += 1
            while i < n:
                if src[i] == "\\" and i + 1 < n:
                    out.append("  ")
                    i += 2
                    continue
                if src[i] == '"':
                    out.append(" ")
                    i += 1
                    break
                out.append("\n" if src[i] == "\n" else " ")
                i += 1
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def strip_cfg_test_items(code: str) -> str:
    """Removes `#[cfg(test)]` annotated modules/functions/items, preserving line numbers."""
    out = list(code)
    n = len(code)
    pos = 0
    while True:
        m = CFG_TEST_RE.search(code, pos)
        if not m:
            break
        start = m.start()
        i = m.end()
        while i < n:
            while i < n and code[i].isspace():
                i += 1
            if i < n and code[i] == "#":
                bracket = 0
                while i < n:
                    if code[i] == "[":
                        bracket += 1
                    elif code[i] == "]":
                        bracket -= 1
                        if bracket == 0:
                            i += 1
                            break
                    i += 1
                continue
            break
        brace_depth = 0
        seen_brace = False
        while i < n:
            c = code[i]
            if c == "{":
                brace_depth += 1
                seen_brace = True
            elif c == "}":
                brace_depth -= 1
                if seen_brace and brace_depth == 0:
                    i += 1
                    break
            elif c == ";" and not seen_brace:
                i += 1
                break
            i += 1
        for k in range(start, min(i, n)):
            if out[k] != "\n":
                out[k] = " "
        pos = i
    return "".join(out)


def strip_use_statements(code: str) -> str:
    """Removes `use ...;` and `pub use ...;` statements so re-exports do not count as callers."""
    return USE_STMT_RE.sub(lambda m: "\n" * m.group(0).count("\n"), code)


def sanitize_non_test_code(raw: str) -> str:
    """Applies comment/string, `#[cfg(test)]`, and `use` stripping in sequence."""
    no_comments = strip_comments_and_strings(raw)
    no_tests = strip_cfg_test_items(no_comments)
    return strip_use_statements(no_tests)
