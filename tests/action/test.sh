#!/usr/bin/env bash
# Runs the action in a repository of its own, without GitHub: `gh` and `curl` are pretended.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
here=$(mktemp -d)
trap 'rm -r "$here"' EXIT
mkdir "$here/bin"
cat >"$here/bin/curl" <<'FAKE'
#!/usr/bin/env bash
while [ "$1" != --output ]; do shift; done
cp "$HERE/published.yaml" "$2"
FAKE
cat >"$here/bin/gh" <<'FAKE'
#!/usr/bin/env bash
echo "$2" >>"$HERE/calls"
case "$2" in
  list) cat "$HERE/pr" 2>/dev/null || true ;;
  create) echo https://github.test/pull/1 | tee "$HERE/pr" ;;
esac
while [ $# -gt 1 ]; do
  [ "$1" = --body-file ] && cp "$2" "$HERE/body"
  shift
done
FAKE
chmod +x "$here"/bin/*
export HERE=$here PATH=$here/bin:$PATH GITHUB_OUTPUT=$here/output FOLDER=. \
  DOCUMENT_URL=https://api.test/openapi.yaml ABRACADAPI=$root/target/debug/abracadapi \
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null

check() { "$@" || { echo "failed: $*" >&2; exit 1; }; }
as_me() { git -c user.name=me -c user.email=me@example.com "$@"; }
again() { git switch --quiet main && "$root/action/update.sh" >"$here/log"; }

git init --quiet --bare --initial-branch main "$here/remote"
git clone --quiet "$here/remote" "$here/work" 2>/dev/null
cd "$here/work"
git switch --quiet --create main 2>/dev/null || true
cp "$root/crates/cli/tests/data/shop.yaml" shop.yaml
cp shop.yaml "$here/published.yaml"
"$ABRACADAPI" build shop.yaml --out sdk --publish github --repository acme/shop >/dev/null
echo "# From another version" >>.github/workflows/publish-sdk.yml
git add . && as_me commit --quiet --message start && git push --quiet origin main

again
check grep -q "up to date" "$here/log"
check test ! -e "$here/calls"

sed 's/created_at/made_at/' shop.yaml >"$here/published.yaml"
again
check grep -q "pull-request=https://github.test/pull/1" "$here/output"
check grep -q 'Item.created_at` was removed' "$here/body"
check test "$(git log -1 --format=%s origin/abracadapi/update)" = "Update the API clients to 2.0.0"
check git grep -q made_at origin/abracadapi/update -- sdk shop.yaml
# The token of an action cannot push them.
check git diff --quiet main origin/abracadapi/update -- .github
first=$(git -C "$here/remote" rev-parse abracadapi/update)

again
check test "$first" = "$(git -C "$here/remote" rev-parse abracadapi/update)"
check test "$(tr '\n' ' ' <"$here/calls")" = "list create list edit "
echo "action: good"
