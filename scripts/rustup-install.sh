#!/usr/bin/env bash
# `rustup toolchain install` with three attempts. A network blip while fetching
# the channel manifest from static.rust-lang.org otherwise fails a whole run
# (and, in the release workflow, a tagged release). Same arguments as rustup.
set -uo pipefail
for attempt in 1 2 3; do
  if rustup toolchain install "$@"; then exit 0; fi
  if [ "$attempt" -lt 3 ]; then
    echo "::warning::rustup toolchain install failed (attempt $attempt of 3); retrying"
    sleep $((attempt * 10))
  fi
done
echo "::error::rustup toolchain install failed three times"
exit 1
