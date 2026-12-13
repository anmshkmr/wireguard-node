# Changelog

All notable changes are listed here. The project follows [Semantic Versioning](https://semver.org/); while the
version is below 1.0, a minor release may include breaking changes, and they are marked **Breaking**.

## [Unreleased]

- Dependency updates for RustSec advisories in `serde_json` and for yanked crates (`kube` 5.3).
- `scripts/check`: one command for the build, tests, lints, chart and `cargo deny`; also run in CI on Forgejo.

## [0.4.0] - 2026-11-25

First public release.

- **Breaking:** peer Secret annotations and the disable label use the `wireguard-node.io/` prefix
  (`wireguard-node.io/public-key`, `wireguard-node.io/allowed-ips`, `wireguard-node.io/name`,
  `wireguard-node.io/state`). Relabel existing peer Secrets before upgrading, or they are ignored.
- `wireguard_udp_packets_total`: packets on the listen port by direction and WireGuard message type, to count
  rejected handshakes and junk packets (see `docs/metrics.md`).
- The chart's image defaults to `ghcr.io/anmshkmr/wireguard-node` at the chart's `appVersion`.
- `/ready` fails while the Node's `NetworkUnavailable` condition is `True`.
- `wg0` is recreated when only the process restarted, so peer changes made while it was down are applied.
- The process exits promptly on SIGTERM.

[Unreleased]: https://github.com/anmshkmr/wireguard-node/compare/v0.4.0...HEAD
[0.4.0]: https://github.com/anmshkmr/wireguard-node/releases/tag/v0.4.0
