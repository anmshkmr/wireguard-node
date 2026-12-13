# Contributing

Issues and pull requests are welcome. For anything larger than a small fix, please open an issue first so we can
agree on the approach.

## Development

```sh
cargo fmt --all
scripts/check    # build, tests, clippy, chart, cargo deny; must pass
```

The unit tests run on any OS. Running the binary itself needs Linux, `NET_ADMIN` and a Kubernetes cluster (it
creates `wg0` and changes iptables), so try it in a pod, for example in a [kind](https://kind.sigs.k8s.io/)
cluster. See `.env.example` for its environment.

## Pull requests

- Keep each pull request to one change, with tests for new behavior.
- CI must pass (format, clippy, tests, chart lint).
- Add a line to the `Unreleased` section of `CHANGELOG.md` for anything a user would notice.
- If you change the peer Secret format, chart values or metric names, say so in the pull request: those are the
  project's public interface.

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE).
