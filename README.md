# Krtek

Krtek is an independent, open-source Android fork of the [Mullvad VPN app](https://github.com/mullvad/mullvadvpn-app) built for people who also run their own home or private network. Alongside Mullvad VPN, Krtek lets you run your own WireGuard tunnel (directly or routed inside Mullvad, with automatic Wi-Fi/IP-range switching), reach selected local networks on home Wi-Fi without turning off your VPN, resolve private domains with automatic Split DNS, inspect real routing with built-in Ping and DNS check tools, and customize or disguise the app icon and first screen -- all in an OLED dark UI, with no Mullvad login required for WireGuard or local rules.

<img src="docs/screenshots/01-main.png" width="200"> <img src="docs/screenshots/02-settings.png" width="200"> <img src="docs/screenshots/03-wireguard.png" width="200"> <img src="docs/screenshots/04-auto-switch.png" width="200">

## How it works

- **Dual Mullvad + WireGuard tunnels:** Run Mullvad VPN and your own WireGuard tunnel independently or at the same time. Import WireGuard configs by QR code, file, paste, or manual entry. Routes assigned to WireGuard stay blocked when WireGuard is off or unavailable -- they do not fall back to Mullvad or the open network (except where an eligible Local network rule explicitly overlaps the range on home Wi-Fi).
- **Route through Mullvad & auto-switch:** Optionally route WireGuard traffic inside Mullvad's tunnel (failing closed whenever Mullvad is down), or configure **Auto-switch WireGuard** to automatically pause WireGuard on your home Wi-Fi / DHCP IP range and reconnect as soon as you leave.
- **Local network sharing:** Allow access to specific local IP ranges only on chosen Wi-Fi networks, plus a switch controlling whether excluded apps skip local rules.
- **Automatic Split DNS:** Send queries for your private domains (like `.home` or `.lan`) directly to your local DNS server when you are on home Wi-Fi and through your WireGuard tunnel when away, returning `SERVFAIL` if neither path is reachable instead of leaking to ordinary DNS. Note that Android Private DNS and apps with their own DNS over HTTPS bypass Split DNS and use their own resolver instead.
- **Built-in network tools:** **Settings -> Tools** includes **Ping** and **DNS check**, showing the exact route each probe took out of the device, DNS server used, latency, and response code.
- **App icon & disguises:** Pick from 10 helmet accent colors, light disguises, or full Weather, Notes, and Quote of the Day first-screen disguises (unlocking back to Krtek via the subtle top-right gear icon -> **Advanced settings**).

## Install and verify

Download signed Android APKs (`Krtek-<version>.apk`, application ID `io.github.alexindigo.krtek`) from [Krtek Releases](https://github.com/atmosphera-dev/krtek/releases).

- **Signing certificate SHA-256:** `93375f9a0b9519d89b6523063b6a94521a9a2aad91c057d1813f2e75f7c057d3`
- Release APKs are built from tagged commits via `:app:fdroidRelease` and manually signed. See the [Android release guide](android/scripts/release/README.md) for download and signature verification commands (and the distinction between APK signature validity and build provenance).
- Upstream Mullvad store listings and signing keys are not Krtek distribution channels, and Mullvad's upstream Android version notices are disabled.

## Support and security

Krtek is maintained independently of Mullvad. Mullvad's VPN service remains operated by [Mullvad](https://mullvad.net).

- **Issues & questions:** [Krtek Issues](https://github.com/atmosphera-dev/krtek/issues)
- **Vulnerability reports:** see [SECURITY.md](SECURITY.md)
- **Technical details:** [architecture](docs/architecture.md), [security model](docs/security.md), [split DNS](docs/split-dns.md), and [known issues](docs/known-issues.md)
- **Upstream audits:** preserved in [audits/README.md](audits/README.md) for upstream revisions only; they do not cover Krtek's fork additions.

## Upstream feature reference

Krtek focuses on Android. Desktop and iOS directories are retained from upstream as reference and are not tested Krtek release targets.

| Feature | Windows | Linux | macOS | Android | iOS |
|---|:---:|:---:|:---:|:---:|:---:|
| WireGuard | yes | yes | yes | yes | yes |
| Quantum-resistant tunnels | yes | yes | yes | yes | yes |
| [DAITA] | yes | yes | yes | yes | yes |
| WireGuard multihop | yes | yes | yes | yes | yes |
| WireGuard over TCP / Shadowsocks / QUIC / LWO | yes | yes | yes | yes | yes |
| Split tunneling | yes | yes | yes | yes | |
| Custom DNS & content blockers | yes | yes | yes | yes | yes |
| Optional local network access | yes | yes | yes | yes | yes\* |

\* Local network access is always enabled on upstream iOS.

[DAITA]: https://mullvad.net/en/blog/introducing-defense-against-ai-guided-traffic-analysis-daita

## Building from source

Clone the repository and initialize only the first level of submodules (avoid `--recursive`, which pulls large unneeded trees):

```bash
git clone https://github.com/atmosphera-dev/krtek.git
cd krtek
git submodule update --init
```

- **Android builds:** follow [android/docs/BuildInstructions.md](android/docs/BuildInstructions.md). Running `gradle --console plain fdroidRelease` inside `android/` builds an unsigned OSS release APK; for the full F-Droid preparation and environment steps, see `android/fdroid-build/metadata/io.github.alexindigo.krtek.yml` (and the containerized build guide in `android/docs/BuildInstructions.md`).
- **Manual signing & release checks:** see [android/scripts/release/README.md](android/scripts/release/README.md).
- **Android data paths:** settings and logs live under Android's app-private `getFilesDir()`, cache under `getCacheDir()`, and management socket under `getNoBackupFilesDir()`.

### Repository layout

- `android/` -- Android app UI, JNI glue, release scripts, and F-Droid build metadata.
- `mullvad-daemon/`, `mullvad-types/`, `mullvad-api/`, `mullvad-jni/` -- Rust daemon, policy, API, and Android JNI crates.
- `talpid-core/`, `talpid-tunnel/`, `talpid-wireguard/`, `talpid-lan-forwarder/`, `talpid-netstack/` -- Mullvad-agnostic tunnel, local forwarding, and netstack crates.
- `dist-assets/` -- Android version files (`android-version-name.txt`, `android-version-code.txt`), bundled relay snapshot, and binaries submodule.
- `docs/` -- Krtek architecture, security, split DNS, and known-issues docs.

## License

Copyright (C) 2026 Mullvad VPN AB

This program is free software: you can redistribute it and/or modify it under the terms of the
GNU General Public License as published by the Free Software Foundation, either version 3 of
the License, or (at your option) any later version.

For the full license agreement, see [LICENSE.md](LICENSE.md).

The source code for the upstream iOS app is GPL-3 licensed like everything else in this repository,
while upstream Apple App Store distributions fall under the [Apple App Store EULA].

[Apple App Store EULA]: https://www.apple.com/legal/internet-services/itunes/dev/stdeula/
