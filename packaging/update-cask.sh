#!/bin/bash
# Makes Casks/kaleidocraft.rb in the tap match the released app. Safe to run again.
# Needs GH_TOKEN for this repository and TAP_TOKEN with write access to the tap.
set -euo pipefail
cd "$(dirname "$0")/.."
version="$1"
[ -n "${TAP_TOKEN:-}" ] || { echo "::error::The HOMEBREW_PAT secret is not set, so the tap was not updated"; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
asset="KaleidoCraft-${version}-macos-arm64.zip"
gh release download "v${version}" --pattern "$asset" --dir "$work"
sha=$(shasum -a 256 "$work/$asset" | cut -d' ' -f1)
sed -e "s/@VERSION@/${version}/" -e "s/@SHA256@/${sha}/" packaging/kaleidocraft.rb.in >"$work/cask.rb"

file="repos/GeneralD/homebrew-tap/contents/Casks/kaleidocraft.rb"
# Only "there is no such file yet" may be taken for an empty tap; any other failure stops here.
if ! GH_TOKEN="$TAP_TOKEN" gh api "$file" >"$work/current.json" 2>"$work/error"; then
  grep -q "HTTP 404" "$work/error" || { cat "$work/error" >&2; exit 1; }
  echo '{}' >"$work/current.json"
fi
current=$(jq -r '.content // ""' "$work/current.json" | base64 --decode)
if [ "$current" = "$(cat "$work/cask.rb")" ]; then
  echo "The tap is already up to date"
  exit 0
fi
# Running an older release again must not take the tap back. Versions are MAJOR.MINOR.PATCH (the
# workflow refuses others), which `sort -V` orders correctly.
listed=$(sed -n 's/^  version "\(.*\)"$/\1/p' <<<"$current")
if [ -n "$listed" ] && [ "$listed" != "$version" ] && [ "$(printf '%s\n' "$listed" "$version" | sort -V | tail -n 1)" = "$listed" ]; then
  echo "::warning::The tap already has ${listed}, newer than ${version}, so it was left as it is"
  exit 0
fi

jq -n --arg message "Update kaleidocraft to ${version}" --arg content "$(base64 <"$work/cask.rb" | tr -d '\n')" --arg sha "$(jq -r '.sha // ""' "$work/current.json")" \
  '{message: $message, content: $content} + if $sha == "" then {} else {sha: $sha} end' |
  GH_TOKEN="$TAP_TOKEN" gh api -X PUT "$file" --input - --jq '.commit.html_url'
