#!/bin/sh
# Removes the mqvpn LaunchDaemon, its files and its logs. Run as root.
set -eu
label=dev.mp0rta.mqvpn.client
plist=/Library/LaunchDaemons/$label.plist
[ "$(id -u)" = 0 ] || { echo "must run as root" >&2; exit 1; }
launchctl bootout "system/$label" 2>/dev/null || true
rm -f "$plist"
rm -rf /usr/local/libexec/mqvpn
rm -f /var/log/mqvpn-client.log /var/log/mqvpn-client.log.1 /var/log/mqvpn-client.stderr
