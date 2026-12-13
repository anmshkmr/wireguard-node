# Plan

What is next, what is waiting, and on whom. Update it in the same commit as
the work. A handoff between agents is written here first.

## Now

Nothing in progress. 0.4.0 is released (2026-12-13): public repo, GitHub
Release with the chart, image `ghcr.io/anmshkmr/wireguard-node:0.4.0`
(amd64, arm64) and chart `oci://ghcr.io/anmshkmr/charts/wireguard-node`
0.4.0, both pullable anonymously; private vulnerability reporting on.

Since 0.4.0, on `main` (see `CHANGELOG.md`, Unreleased): Dependabot's
first updates (axum 0.8 with axum-prometheus 0.11 and metrics 0.25,
ipnetwork, base64, GitHub Actions) and the fix for missing HELP text. The
updated `release.yml` actions first run at the next release tag. Which
build the owner's own cluster runs is tracked outside this repo.

## Waiting

- The handoff test (owner): a different agent, given only a clean clone,
  says what is next, builds, runs `scripts/check` and makes a small change.
  Whatever it gets wrong gets fixed here.

## Later (optional)

- An end-to-end test in kind: install the chart, add a peer, run a real
  handshake.
- Signed images (cosign) and an SBOM in the release workflow.
