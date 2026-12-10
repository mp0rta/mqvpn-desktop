# Install

You also need an mqvpn server; see the
[mqvpn README](https://github.com/mp0rta/mqvpn#server).

## Linux (Debian/Ubuntu)

Download the deb (amd64) from the
[latest release](https://github.com/mp0rta/mqvpn-desktop/releases/latest), or
[build it](DEVELOPING.md#build). Download the `mqvpn` deb (0.22.0 or later)
from the [mqvpn releases](https://github.com/mp0rta/mqvpn/releases/latest),
and install both:

```sh
sudo apt install ./mqvpn_<version>_amd64.deb ./mqvpn-desktop_<version>_amd64.deb
```

At first start the app asks to add you to the `mqvpn` group. Sign out and back
in afterwards.

## macOS

Apple silicon only, macOS 15 or later.

1. Open the `.dmg` and drag the app to `/Applications`.
2. Not notarized: the first open is blocked. Go to System Settings →
   Privacy & Security and click Open Anyway.
3. At the first start the app shows "mqvpn needs to install its background
   service." and asks for an administrator password. This installs the engine
   to `/usr/local/libexec/mqvpn` and a LaunchDaemon
   (`/Library/LaunchDaemons/dev.mp0rta.mqvpn.client.plist`).

Only administrator accounts can use the app: the service's socket is open to
group `admin`. A standard account is not asked to install the service, and
once it is installed sees "Only administrator accounts can use mqvpn on this
Mac."

Upgrade: when the new app carries a newer engine than the one installed, it
asks for the password again to replace the service. It checks each time the
app attaches to the service (normally once, at app start): if a connection is
up at that moment, nothing is asked then, and a refused prompt is not repeated
in that run. While the prompt is open, Connect is refused.

Engine log: `/var/log/mqvpn-client.log`, early errors in
`/var/log/mqvpn-client.stderr`; reading them needs administrator rights.

Remove: deleting the app leaves the service running. First run

```sh
sudo "/Applications/mqvpn-desktop.app/Contents/Resources/engine/uninstall-service.sh"
```

which stops the service and removes its files and logs, then delete the app.

## Windows

Windows 10 or 11, x64 or arm64.

1. Run the installer. Unsigned build: SmartScreen warns; click More info →
   Run anyway. It installs for all users and must go under Program Files;
   it creates the local group `mqvpn` and registers and starts the service
   `mqvpn`.
2. At the first start the app asks, through a UAC prompt, to add your account
   to group `mqvpn` (the service's socket is open to that group). Administrator
   accounts need this too: the app runs without elevation. Sign out and back
   in after it. If you decline, it asks again at the next start.

Upgrade: the installer stops the service before it replaces the engine, so a
live connection drops.

Wi-Fi next to a wired connection: while a wired adapter (Ethernet, USB
tethering) has internet access, Windows may disconnect Wi-Fi when little
traffic flows over it. mqvpn keeps the session on the remaining path and
takes Wi-Fi back when it returns. This is Windows' policy "Minimize the
number of simultaneous connections to the Internet or a Windows Domain"
(`fMinimizeConnections`); the installer does not change it.

Engine log: `C:\ProgramData\mqvpn\logs\client.log`; reading it needs
administrator rights.

Remove: run the uninstaller. It stops and deletes the
service. It leaves the engine's log folder `C:\ProgramData\mqvpn`, which an
administrator can delete, and the group `mqvpn`.

## What was checked on hardware

Checked on hardware, on a few machines only:

- **Windows** (10 and 11, x64): install and service, group access after
  signing in again, connect with a pasted link, two paths (Wi-Fi and USB
  tether, adapter names in Japanese), routes, DNS, IPv6, failover on unplug,
  path re-add, automatic reconnect, reorder, TCP boost, disconnect cleanup.
  With engine 0.23.0: the kill switch blocks traffic while the engine
  reconnects. Not checked: arm64, the tray menu, leftovers after Quit, a
  session with one path that drops and returns, a move to another network
  while reconnecting, IPv6-only networks.
- **macOS** (26, Apple silicon): service, connect, routes, DNS, kill switch
  rules (kept across a reconnect after sleep), two paths (Wi-Fi and USB
  tether), failover and re-add, disconnect cleanup, Quit. Not checked: a
  first install of the service, IPv6 (the network had none), whether packets
  are dropped while reconnecting.

Reorder needs the server on the same engine release as the client.
