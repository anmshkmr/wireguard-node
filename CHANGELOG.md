# Changelog

All notable changes are listed here. The project follows [Semantic Versioning](https://semver.org/); while the
version is below 1.0, a minor release may include breaking changes, and they are marked **Breaking**.

## [Unreleased]

## [0.4.1] - 2026-12-13

- `axum` 0.8, `axum-prometheus` 0.11 and `metrics` 0.25 (updated together); `ipnetwork` 0.21, `base64` 0.23.
- Fixed: the binary's own `wg_node_*` metrics had no `# HELP` text on `/metrics`.

## [0.4.0] - 2026-12-13

First public release.

- Built on `kube` 5 (Kubernetes 1.33 or later, Rust 1.95 or later) with every RustSec advisory resolved.
- `scripts/check`: one command for the build, tests, lints, chart and `cargo deny`.

- **Breaking:** peer Secret annotations and the disable label use the `wireguard-node.io/` prefix
  (`wireguard-node.io/public-key`, `wireguard-node.io/allowed-ips`, `wireguard-node.io/name`,
  `wireguard-node.io/state`). Relabel existing peer Secrets before upgrading, or they are ignored.
- `wireguard_udp_packets_total`: packets on the listen port by direction and WireGuard message type, to count
  rejected handshakes and junk packets (see `docs/metrics.md`).
- The chart's image defaults to `ghcr.io/anmshkmr/wireguard-node` at the chart's `appVersion`.
- `/ready` fails while the Node's `NetworkUnavailable` condition is `True`.
- `wg0` is recreated when only the process restarted, so peer changes made while it was down are applied.
- The process exits promptly on SIGTERM.

[Unreleased]: https://github.com/anmshkmr/wireguard-node/compare/v0.4.1...HEAD
[0.4.1]: https://github.com/anmshkmr/wireguard-node/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/anmshkmr/wireguard-node/releases/tag/v0.4.0
