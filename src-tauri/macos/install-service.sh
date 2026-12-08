#!/bin/sh
# Installs or replaces the mqvpn LaunchDaemon. Run as root: install-service.sh <dir with mqvpn, desktop.conf, the plist template>
set -eu
src=$1
label=dev.mp0rta.mqvpn.client
dst=/usr/local/libexec/mqvpn
plist=/Library/LaunchDaemons/$label.plist
[ "$(id -u)" = 0 ] || { echo "must run as root" >&2; exit 1; }
for f in mqvpn desktop.conf "$label.plist"; do [ -f "$src/$f" ] || { echo "missing $src/$f" >&2; exit 1; }; done

# 1. everything that can fail for an ordinary reason, before the running service is touched
install -d -o root -g wheel -m 755 "$dst"
install -o root -g wheel -m 755 "$src/mqvpn" "$dst/mqvpn.new"
install -o root -g wheel -m 644 "$src/desktop.conf" "$dst/desktop.conf.new"
xattr -d com.apple.quarantine "$dst/mqvpn.new" "$dst/desktop.conf.new" 2>/dev/null || true
sed -e "s|@MQVPN_BIN@|$dst/mqvpn|" -e "s|@MQVPN_CONF_DIR@|$dst|" "$src/$label.plist" > "$plist.new"
chown root:wheel "$plist.new"; chmod 644 "$plist.new"

# 2. stop the old service
launchctl bootout "system/$label" 2>/dev/null || true
# 30 s: launchd force-kills a job only after its exit timeout (20 s by default)
i=0; while launchctl print "system/$label" >/dev/null 2>&1; do i=$((i+1)); [ "$i" -le 150 ] || { echo "old service did not stop" >&2; exit 1; }; sleep 0.2; done
# from here the old service is gone: on a failure remove the plist, so the app sees no service and offers
# a fresh install (in this run if it has not offered one yet, else at its next start)
trap 'rm -f "$plist" "$plist.new"' EXIT

# 3. put the new files in place and start the service
mv -f "$dst/mqvpn.new" "$dst/mqvpn"
mv -f "$dst/desktop.conf.new" "$dst/desktop.conf"
mv -f "$plist.new" "$plist"
launchctl bootstrap system "$plist"
trap - EXIT
