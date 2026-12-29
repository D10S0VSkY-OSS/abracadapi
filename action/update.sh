#!/usr/bin/env bash
# Brings the last document, writes everything again and leaves it in one pull request.
set -euo pipefail

branch=abracadapi/update
base=$(git branch --show-current)
scratch=$(mktemp -d)

if [ -z "$base" ]; then
  echo "::error::Run it on a branch: the pull request goes to it"
  exit 1
fi

curl --fail --silent --show-error --location --proto '=https' --max-time 120 --retry 3 \
  --output "$scratch/document" -- "$DOCUMENT_URL"
# Two words on purpose: `uvx abracadapi`
# shellcheck disable=SC2086
$ABRACADAPI update "$FOLDER" --from "$scratch/document" | tee "$scratch/report"

# The token of GitHub Actions may not change workflows, and would refuse all the rest.
git add --update -- . ':(exclude).github/workflows'
git add -- "$FOLDER"
git reset --quiet -- .github/workflows
if ! git diff --quiet -- .github/workflows; then
  echo "::notice::The workflow that publishes has changed: run 'abracadapi update' and push it"
  git restore .github/workflows
fi
if git diff --cached --quiet; then
  echo "Everything is up to date"
  exit 0
fi

next=$(sed -n 's/^Next version: \*\*\([0-9.]*\)\*\*.*/ \1/p' "$scratch/report")
title="Update the API clients${next:+ to$next}"
# GitHub takes 65,536 characters.
head -c 60000 "$scratch/report" | iconv -c -t UTF-8 >"$scratch/body"

git switch --quiet --force-create "$branch"
git -c user.name="github-actions[bot]" \
  -c user.email="41898282+github-actions[bot]@users.noreply.github.com" \
  commit --quiet --message "$title"
# The same change of yesterday does not need another commit.
if ! git fetch --quiet origin "$branch" 2>/dev/null || ! git diff --quiet FETCH_HEAD; then
  git push --quiet --force origin "$branch"
fi

url=$(gh pr list --head "$branch" --base "$base" --json url --jq '.[0].url // ""')
if [ -n "$url" ]; then
  gh pr edit "$url" --title "$title" --body-file "$scratch/body"
else
  url=$(gh pr create --head "$branch" --base "$base" --title "$title" --body-file "$scratch/body")
fi
echo "pull-request=$url" >>"$GITHUB_OUTPUT"
echo "$url"
