# Plan

What is next, what is waiting, and on whom. Update it in the same commit as
the work. A handoff between agents is written here first.

## Now

Nothing in progress. 0.4.0 is released to the owner's cluster and running;
which version runs where is tracked in the owner's infrastructure repo, not
here.

## Next: first public release on GitHub (waiting on the owner)

Done 2026-12-13: `anmshkmr/wireguard-node` created, `main` pushed, GitHub
CI green, reviewed by the owner and made **public** after a final scan for
sensitive details. Remote `github` uses HTTPS through `gh`'s login until the
owner adds their SSH key on GitHub as an authentication key; then switch the
remote to `git@github.com:anmshkmr/wireguard-node.git` and remove the
repo-local credential helper.

1. Owner: turn on private vulnerability reporting (Settings → Security);
   `SECURITY.md` points to it.
2. With the owner's OK, push the tag `v0.4.0`. The release workflow
   publishes the image and the chart to ghcr and creates the GitHub Release.
3. Owner: make both ghcr packages (the image and the chart) public; new ones
   start private.
4. Triage Dependabot's first pull requests (the actions group fails CI).

## Waiting

- The handoff test (owner): a different agent, given only a clean clone,
  says what is next, builds, runs `scripts/check` and makes a small change.
  Whatever it gets wrong gets fixed here.

## Later (optional)

- An end-to-end test in kind: install the chart, add a peer, run a real
  handshake.
- Signed images (cosign) and an SBOM in the release workflow.
