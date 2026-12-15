#!/usr/bin/env bash
# Csak a main egy olyan commitja mehet ki, amelynek minden futása sikeres.
set -euo pipefail

commit=$1
[[ $commit =~ ^[0-9a-f]{7,40}$ ]] || { echo "::error::Érvénytelen commit."; exit 1; }
sha=$(git rev-parse --verify "$commit^{commit}")
git merge-base --is-ancestor "$sha" origin/main || { echo "::error::A commit nincs a main ágon."; exit 1; }

failed=0
# A Docs csak a Markdown-fájlok változásakor fut, ezért hiányozhat.
for workflow in ci.yml security.yml docker.yml docs.yml; do
  state=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/$workflow/runs?head_sha=$sha&branch=main&event=push" \
    --jq '.workflow_runs[0] | if . then .conclusion // .status else "nem futott" end')
  echo "$workflow: $state"
  [[ $state == success || ($workflow == docs.yml && $state == "nem futott") ]] || failed=1
done
[[ $failed == 0 ]] || { echo "::error::Nem minden ellenőrzés sikeres ezen: $sha"; exit 1; }

# A Docker image workflow címkéje (docker/metadata-action, type=sha)
printf 'sha=%s\nversion=sha-%s\n' "$sha" "${sha:0:7}" >> "${GITHUB_OUTPUT:-/dev/stdout}"
