# Decisions

What the owner has decided, newest first. Current state only: when a decision
is replaced, edit it here; the history is in git and `CHANGELOG.md`.

## 2026-12-13: tool-neutral repo
- Any agent, on any model, must be able to work from a clean clone:
  `AGENTS.md` holds the rules, `docs/plan.md` the work queue and handoffs,
  this file the decisions, `scripts/check` the one check.
- Handoffs, queues and approvals live in these files. A message between
  sessions is a shortcut, never the only copy.

## 2026-12-06: push after every commit
- After each commit, push the branch to `origin` (the owner's private git
  server), with `-u` for a new branch, and push tags. Never force-push `main`.

## 2026-11-25: open-source release
- Public at `github.com/anmshkmr/wireguard-node`, MIT licence, copyright
  Animesh Kumar. First public version 0.4.0.
- Image `ghcr.io/anmshkmr/wireguard-node` (amd64 and arm64); chart
  `oci://ghcr.io/anmshkmr/charts/wireguard-node`; the chart's image tag
  defaults to its `appVersion`.
- The public history starts fresh at 0.4.0. Commits are authored as
  `Animesh Kumar <1840479+anmshkmr@users.noreply.github.com>`.
- Peer Secret annotations and the revoke label use the `wireguard-node.io/`
  prefix. No other project's name appears anywhere in the repo.
- Nothing about the owner's own deployment goes in this repo: hostnames,
  addresses, registry names, cluster names. Those notes live in the owner's
  private infrastructure repo. `scripts/check` guards against the known ones.
- Dependencies stay free of RustSec advisories (`cargo deny`). This moved
  `kube` to 5.x, which sets the minimum Kubernetes version to 1.33 and the
  minimum Rust version to 1.95.

## 2026-11-24: rejected-handshake counters
- Count WireGuard packets by message type with target-less iptables rules in
  the pod's own network namespace (chain `WGNODE_COUNT`), set up by the
  binary at startup and safe to repeat. Design and metrics: `docs/metrics.md`.
- If iptables fails or a rule is missing, leave the metric out and log once;
  never fail `/metrics`, `/health` or `/ready`.
