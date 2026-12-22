#!/usr/bin/env bash
# One command that rebuilds every file that is generated from a lock or manifest:
#   experimental/licenses/  (manifest.json and texts/, from the app Cargo.lock and the pinned web lock)
#   linux/THIRD_PARTY_NOTICES.md  (Electron and ws rows, from linux/package.json)
# Run it on a dependabot branch after `git checkout <branch>`, review `git diff`, commit.
# It needs network (crates.io, npm, github.com for the pinned web commit) and the
# pinned Rust toolchain; it uses no credential. The pinned web checkout lives in
# ./mnema-talk (ignored by git), as the `licenses` CI job expects.
set -euo pipefail
cd "$(dirname "$0")/.."

toolchain=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' experimental/app/rust-toolchain.toml)
sha=$(tr -d '[:space:]' < experimental/licenses/web-source.txt)

if [ ! -d mnema-talk/.git ]; then
  git init --quiet mnema-talk
fi
if [ "$(git -C mnema-talk rev-parse -q --verify HEAD 2>/dev/null || true)" != "$sha" ]; then
  git -C mnema-talk fetch --quiet --depth=1 https://github.com/mnema-xyz/talk.git "$sha"
  git -C mnema-talk checkout --quiet --detach FETCH_HEAD
fi

npm ci --prefix mnema-talk/web --ignore-scripts --no-audit --no-fund
cargo "+${toolchain}" fetch --locked --manifest-path experimental/app/Cargo.toml
node experimental/scripts/collect-licenses.mjs
node scripts/sync-linux-notices.mjs
echo "Generated files rebuilt. Review 'git diff' and commit."
