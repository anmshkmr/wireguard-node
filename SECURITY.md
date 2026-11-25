# Security policy

wireguard-node terminates VPN tunnels, so please report security problems privately.

## Reporting a vulnerability

Use GitHub's private vulnerability reporting: on the repository's **Security** tab, choose **Report a
vulnerability**. Please don't open a public issue, pull request or discussion for it.

Include what you found, how to reproduce it, and the version (image tag or commit) affected. You should get an
answer within a week. Fixes are released as a new version and announced in a GitHub Security Advisory.

## Supported versions

Only the latest release gets security fixes.

## Scope

In scope: this binary, its Dockerfile and its Helm chart. Problems in WireGuard itself, the Linux kernel, or other
dependencies should go to those projects, though a heads-up here is welcome if wireguard-node is affected.
