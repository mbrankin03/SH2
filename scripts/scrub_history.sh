#!/usr/bin/env bash
# Phase 2 History-Scrub & Anonymous-Remote Migration Helper (SH2-266).
#
# Creates a fresh mirror clone of this repository, rewrites all Git author and
# committer identities + commit messages/diffs using `git-filter-repo`, and
# verifies the scrubbed clone with `git log --all` before you push to a new
# anonymous GitHub repository.
#
# IMPORTANT:
#   - Never commit your mailmap or replace-text file to the repository! Keep
#     them in /tmp or another directory outside the repo.
#   - Force-pushing rewritten history to an existing GitHub repo does NOT remove
#     old PRs, issue comments, or Actions logs tied to a personal account. Push
#     the scrubbed mirror to a fresh repository under your anonymous account.
#
# Usage:
#   ./scripts/scrub_history.sh \
#     --anon-name "SH2 Open Port" \
#     --anon-email "123456+sh2-port@users.noreply.github.com" \
#     --out-dir /tmp/sh2-clean-mirror \
#     [--replace-text /tmp/pii_replacements.txt] \
#     [--branch main]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

ANON_NAME=""
ANON_EMAIL=""
OUT_DIR=""
REPLACE_TEXT=""
TARGET_BRANCH="main"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --anon-name)
            ANON_NAME="${2:-}"
            shift 2
            ;;
        --anon-email)
            ANON_EMAIL="${2:-}"
            shift 2
            ;;
        --out-dir)
            OUT_DIR="${2:-}"
            shift 2
            ;;
        --replace-text)
            REPLACE_TEXT="${2:-}"
            shift 2
            ;;
        --branch)
            TARGET_BRANCH="${2:-}"
            shift 2
            ;;
        -h|--help)
            sed -n '2,25p' "$0"
            exit 0
            ;;
        *)
            echo "error: unknown option '$1'" >&2
            exit 1
            ;;
    esac
done

if [[ -z "${ANON_NAME}" || -z "${ANON_EMAIL}" || -z "${OUT_DIR}" ]]; then
    echo "error: --anon-name, --anon-email, and --out-dir are required." >&2
    echo "Run with --help for usage." >&2
    exit 1
fi

if ! command -v git-filter-repo >/dev/null 2>&1; then
    echo "error: git-filter-repo is not installed." >&2
    echo "Install it first (e.g. 'sudo pacman -S git-filter-repo' or 'pipx install git-filter-repo')." >&2
    exit 1
fi

if [[ -e "${OUT_DIR}" ]]; then
    echo "error: output directory '${OUT_DIR}' already exists; remove it or pick a new path." >&2
    exit 1
fi

echo "==> Cloning single branch '${TARGET_BRANCH}' from ${REPO_ROOT} -> ${OUT_DIR}..."
git clone --single-branch --branch "${TARGET_BRANCH}" "${REPO_ROOT}" "${OUT_DIR}"

FILTER_ARGS=(
    --force
    --name-callback "import os; return os.environ['SH2_ANON_NAME'].encode('utf-8')"
    --email-callback "import os; return os.environ['SH2_ANON_EMAIL'].encode('utf-8')"
)

if [[ -n "${REPLACE_TEXT}" ]]; then
    if [[ ! -f "${REPLACE_TEXT}" ]]; then
        echo "error: replace-text file '${REPLACE_TEXT}' not found." >&2
        exit 1
    fi
    FILTER_ARGS+=(--replace-text "${REPLACE_TEXT}" --replace-message "${REPLACE_TEXT}")
fi

echo "==> Rewriting history with git-filter-repo..."
(
    cd "${OUT_DIR}"
    SH2_ANON_NAME="${ANON_NAME}" SH2_ANON_EMAIL="${ANON_EMAIL}" git filter-repo "${FILTER_ARGS[@]}"
    git config user.name "${ANON_NAME}"
    git config user.email "${ANON_EMAIL}"
)

echo "==> Verifying unique authors/committers in scrubbed repo..."
git -C "${OUT_DIR}" log --all --format='%an <%ae> | %cn <%ce>' | sort -u

echo "==> Running scripts/check_privacy.py on scrubbed repo..."
python3 "${OUT_DIR}/scripts/check_privacy.py" --repo-root "${OUT_DIR}"

cat <<EOF

Scrubbed repository ready at: ${OUT_DIR}

Next steps for Phase 2 cutover:
  1. Inspect git log in ${OUT_DIR} for any remaining personal strings:
       git -C ${OUT_DIR} log --all -p | grep -iE '<your-private-terms>' || echo CLEAN
  2. Add your new anonymous remote and push:
       git -C ${OUT_DIR} remote add origin <new-anonymous-repo-url>
       git -C ${OUT_DIR} push -u origin ${TARGET_BRANCH}
  3. Update your local working clone's git identity:
       git -C ${REPO_ROOT} config user.name "${ANON_NAME}"
       git -C ${REPO_ROOT} config user.email "${ANON_EMAIL}"
EOF
