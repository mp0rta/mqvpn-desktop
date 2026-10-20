#!/usr/bin/env bash
# Build mqvpn (at the pinned commit) and the helper, stage them as tauri sidecars.
set -euo pipefail
cd "$(dirname "$0")/.."

MQVPN_SRC=${MQVPN_SRC:-../mqvpn}
PIN=$(cat scripts/mqvpn-pin)
HEAD=$(git -C "$MQVPN_SRC" rev-parse HEAD)
if [ "$HEAD" != "$PIN" ]; then
  echo "error: $MQVPN_SRC is at $HEAD, expected pin $PIN (scripts/mqvpn-pin)." >&2
  echo "Check out the pin there, or set MQVPN_SRC=/path/to/mqvpn to a checkout that is." >&2
  exit 1
fi
# build.sh does not sync submodules, so a stale xquic would build without a word
if git -C "$MQVPN_SRC" submodule status --recursive | grep -q '^[-+U]'; then
  echo "error: submodules in $MQVPN_SRC do not match the pin." >&2
  echo "Run: git -C $MQVPN_SRC submodule update --init --recursive" >&2
  exit 1
fi

"$MQVPN_SRC/build.sh"
TRIPLE=$(rustc --print host-tuple)
cargo build --release --manifest-path helper/Cargo.toml

mkdir -p src-tauri/binaries
install -m 755 "$MQVPN_SRC/build/mqvpn" "src-tauri/binaries/mqvpn-$TRIPLE"
install -m 755 helper/target/release/mqvpn-desktop-helper "src-tauri/binaries/mqvpn-desktop-helper-$TRIPLE"
