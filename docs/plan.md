# Plan

What is next, what is waiting, and on whom. Update it in the same commit as
the work. A handoff between agents is written here first.

## Now

Nothing in progress. 0.4.0 is released to the owner's cluster and running;
which version runs where is tracked in the owner's infrastructure repo, not
here.

## Next: Dependabot (owner's choice: after the release)

0.4.0 is released (2026-12-13): public repo, GitHub Release with the chart,
image `ghcr.io/anmshkmr/wireguard-node:0.4.0` (amd64, arm64) and chart
`oci://ghcr.io/anmshkmr/charts/wireguard-node` 0.4.0, both pullable
anonymously. Private vulnerability reporting is on.

1. Triage Dependabot's pull requests: fix the GitHub Actions group (fails
   CI), then merge the passing updates one at a time, each with
   `scripts/check`.
2. When the owner adds their SSH key on GitHub as an authentication key,
   switch remote `github` to `git@github.com:anmshkmr/wireguard-node.git`
   and remove the repo-local `gh` credential helper.

## Waiting

- The handoff test (owner): a different agent, given only a clean clone,
  says what is next, builds, runs `scripts/check` and makes a small change.
  Whatever it gets wrong gets fixed here.

## Later (optional)

- An end-to-end test in kind: install the chart, add a peer, run a real
  handshake.
- Signed images (cosign) and an SBOM in the release workflow.
