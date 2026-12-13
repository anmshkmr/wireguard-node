# Plan

What is next, what is waiting, and on whom. Update it in the same commit as
the work. A handoff between agents is written here first.

## Now

Nothing in progress. 0.4.0 is released to the owner's cluster and running;
which version runs where is tracked in the owner's infrastructure repo, not
here.

## Next: first public release on GitHub (waiting on the owner)

1. Owner: create an empty `anmshkmr/wireguard-node` on GitHub.
2. Add it as a remote named `github` and push `main`. CI
   (`.github/workflows/ci.yml`) has never run on GitHub, so expect to fix
   something.
3. Owner: turn on private vulnerability reporting (Settings → Security);
   `SECURITY.md` points to it.
4. Once CI passes, push the tag `v0.4.0`. The release workflow publishes the
   image and the chart to ghcr and creates the GitHub Release.
5. Owner: make both ghcr packages (the image and the chart) public; new ones
   start private.

## Waiting

- The handoff test (owner): a different agent, given only a clean clone,
  says what is next, builds, runs `scripts/check` and makes a small change.
  Whatever it gets wrong gets fixed here.

## Later (optional)

- An end-to-end test in kind: install the chart, add a peer, run a real
  handshake.
- Signed images (cosign) and an SBOM in the release workflow.
