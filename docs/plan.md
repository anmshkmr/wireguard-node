# Plan

What is next, what is waiting, and on whom. Update it in the same commit as
the work. A handoff between agents is written here first.

## Now

Nothing in progress. 0.4.1 is released (2026-12-13): GitHub Release with the
chart, image `ghcr.io/anmshkmr/wireguard-node:0.4.1` (amd64, arm64) and
chart `oci://ghcr.io/anmshkmr/charts/wireguard-node` 0.4.1, both pullable
anonymously; private vulnerability reporting on. Which build the owner's own
cluster runs is tracked outside this repo.

## Later (optional)

- An end-to-end test in kind: install the chart, add a peer, run a real
  handshake.
- Signed images (cosign) and an SBOM in the release workflow.
