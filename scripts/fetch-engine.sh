#!/bin/sh
# Fetches the pinned mqvpn engine into src-tauri/engine/: fetch-engine.sh <darwin_arm64|windows_amd64|windows_arm64>
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
. "$root/scripts/engine-pin"
case ${1:-} in
  darwin_arm64) ext=tar.gz; files="mqvpn desktop.conf dev.mp0rta.mqvpn.client.plist LICENSE NOTICE third-party" ;;
  windows_amd64|windows_arm64) ext=zip; files="mqvpn.exe mqvpnctl.exe xquic.dll wintun.dll desktop.conf LICENSE NOTICE THIRD_PARTY_LICENSES" ;;
  *) echo "usage: $0 <darwin_arm64|windows_amd64|windows_arm64>" >&2; exit 1 ;;
esac
eval "want=\${SHA256_$1:-}"
[ -n "$want" ] || { echo "no pinned hash for $1 in scripts/engine-pin" >&2; exit 1; }

# a temp folder next to the target, so the final rename never crosses a file system
tmp=$(mktemp -d "$root/src-tauri/.engine.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
archive=$tmp/mqvpn.$ext
curl -fsSL -o "$archive" "https://github.com/mp0rta/mqvpn/releases/download/$TAG/mqvpn_${VERSION}_$1.$ext"
if command -v sha256sum >/dev/null 2>&1; then got=$(sha256sum "$archive"); else got=$(shasum -a 256 "$archive"); fi
got=${got%% *}
[ "$got" = "$want" ] || { echo "sha256 mismatch for $1: got $got, pinned $want" >&2; exit 1; }

mkdir "$tmp/x" "$tmp/engine"
# GNU tar (Git Bash on Windows) cannot read zip and CI runners do not always have unzip; Windows' own tar reads it
if [ "$ext" = zip ]; then "${SYSTEMROOT:-C:/Windows}/System32/tar.exe" -xf "$archive" -C "$tmp/x"; else tar -xzf "$archive" -C "$tmp/x"; fi
for f in $files; do
  [ -e "$tmp/x/$f" ] || { echo "$f is missing from the archive" >&2; exit 1; }
  cp -R "$tmp/x/$f" "$tmp/engine/"
done
rm -rf "$root/src-tauri/engine"
mv "$tmp/engine" "$root/src-tauri/engine"
