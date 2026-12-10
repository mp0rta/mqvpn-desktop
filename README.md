<h1 align="center">mqvpn-desktop</h1>

<p align="center">
  <strong>Use Wi-Fi, cellular and Ethernet together, as one VPN connection.</strong><br>
  The desktop app for <a href="https://github.com/mp0rta/mqvpn">mqvpn</a>: more bandwidth, and your traffic continues when one connection fails.
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="https://github.com/mp0rta/mqvpn#server">Set up a server</a> ·
  <a href="docs/DEVELOPING.md">Build and develop</a>
</p>

<p align="center">
  <img src="docs/screenshots/hero.png" width="880" alt="Three screens of the app. Home: Connected, download and upload speed, and the share of each connection. Paths: Wi-Fi and Cellular set to Use, Ethernet not connected. Statistics: download and upload charts per connection, data sent and received, latency and packet loss.">
</p>

- Set up by pasting the `mqvpn://` link your server prints
- Choose per connection: **Use**, **Backup** or **Off**
- Live throughput and per-path status, in the window and in the tray
- Kill switch, DNS, scheduler and the other client settings

Runs on Linux (Debian/Ubuntu), macOS (Apple silicon) and Windows 10/11.
You need your own [mqvpn server](https://github.com/mp0rta/mqvpn#server).

## Install

There are no release downloads yet.

- **Linux**: [build the deb](docs/DEVELOPING.md#build) and install it together
  with the `mqvpn` deb (0.22.0 or later) from the
  [mqvpn releases](https://github.com/mp0rta/mqvpn/releases/latest):
  `sudo apt install ./mqvpn_<version>_amd64.deb ./mqvpn-desktop_<version>_amd64.deb`
- **macOS and Windows**: the installers are built by CI and carry the mqvpn
  engine themselves. They are not code-signed.

The steps for each system, upgrading and removing are in
[docs/INSTALL.md](docs/INSTALL.md).

## License

[Apache-2.0](LICENSE), the same as mqvpn.
