# wireguard-node

A Kubernetes DaemonSet that runs a kernel WireGuard server on every node you choose, with peers managed as
Kubernetes Secrets.

Each pod watches the peer Secrets in its namespace, renders a `wg0.conf`, brings the interface up with `wg-quick`,
applies later changes with `wg syncconf` (no tunnel drop), keeps kernel routes in sync, and exposes Prometheus
metrics on `:9090`. Every pod has the same server key and peer list, so a LoadBalancer Service can send any client
to any pod.

## Quick start

Requirements: Linux nodes with the WireGuard kernel module (Linux 5.6+), Helm 3, and a way to expose a UDP
LoadBalancer Service (a cloud load balancer, MetalLB, …).

```sh
# 1. Install, generating the server key on first install only
helm install wireguard-node oci://ghcr.io/anmshkmr/charts/wireguard-node \
  --namespace wireguard --create-namespace \
  --set privateKey=$(wg genkey)

# 2. Add a peer (edit the keys and address first)
kubectl --namespace wireguard apply -f examples/peer-secret.yaml

# 3. Get what the client config needs
kubectl --namespace wireguard get service wireguard          # EXTERNAL-IP
kubectl --namespace wireguard get secret wireguard-private-key \
  -o jsonpath='{.data.WG_PRIVATE_KEY}' | base64 -d | wg pubkey   # server public key
```

Client config (`wg-quick` format):

```ini
[Interface]
PrivateKey = <client private key>
Address = 10.200.0.2/32           # the peer Secret's allowed-ips
DNS = 10.200.0.1                  # CoreDNS sidecar on the server's tunnel address

[Peer]
PublicKey = <server public key>
PresharedKey = <psk, if you set one>
Endpoint = <EXTERNAL-IP>:51820
AllowedIPs = 0.0.0.0/0            # full tunnel; narrow it for split tunnel
PersistentKeepalive = 25
```

The server's tunnel address is the first host of the chart's `subnet` (default `10.200.0.0/22` → `10.200.0.1`).

Upgrades keep the existing key: `helm upgrade wireguard-node oci://ghcr.io/anmshkmr/charts/wireguard-node
--namespace wireguard` (leave `privateKey` unset). The key Secret has `helm.sh/resource-policy: keep`, so it also
survives `helm uninstall`.

## Peer Secrets

One Secret per client device, in the chart's namespace (see [`examples/peer-secret.yaml`](examples/peer-secret.yaml)):

| Field | Value |
|---|---|
| `metadata.name` | `wg-peer-<id>`, where `<id>` is a stable, unique device id |
| labels | `app: wireguard`, `kind: peer` |
| annotation `wireguard-node.io/public-key` | the client's public key (required) |
| annotation `wireguard-node.io/allowed-ips` | the client's tunnel address, e.g. `10.200.0.2/32` (required) |
| annotation `wireguard-node.io/name` | a friendly name for metrics (optional) |
| `data.psk` | a preshared key (optional) |

To revoke a device without deleting its Secret, add the label `wireguard-node.io/state: disabled`. Peers are
applied within about a second of a change, with no restart and no drop for other clients.

wireguard-node doesn't issue client keys or addresses itself: create the Secrets by hand, with GitOps, or from your
own registration service.

## Chart values

| Value | Default | Meaning |
|---|---|---|
| `image.repository` | `ghcr.io/anmshkmr/wireguard-node` | |
| `image.tag` | chart `appVersion` | |
| `privateKey` | `""` | server private key; set on first install only |
| `subnet` | `10.200.0.0/22` | client tunnel subnet; avoid your pod, service and LAN CIDRs |
| `listenPort` | `51820` | WireGuard port inside the pod |
| `service.port` | `51820` | external UDP port on the LoadBalancer |
| `service.type` | `LoadBalancer` | |
| `upstreamDnsServers` | `1.1.1.1,1.0.0.1,8.8.8.8` | resolvers the CoreDNS sidecar forwards to (`cluster.local` goes to cluster DNS) |
| `nodeSelector` | `{}` | node labels to run on; empty = every node |

## How it works

1. **Peer watcher** (`src/peer_watch.rs`) keeps an in-memory peer cache from a watch on the peer Secrets.
   Disabled peers are filtered out by the label selector on the API server.
2. **Reconciler** (`src/reconciler.rs`) renders a wg-native config and runs `wg syncconf` only when its hash
   changes. Startup uses `wg-quick up`; if only the process restarted and `wg0` still exists, it is recreated
   first. Routes are reconciled separately because `wg syncconf` doesn't touch the routing table.
3. **Node watcher** (`src/node_watch.rs`) watches the pod's own Node. While its `NetworkUnavailable` condition is
   `True`, `/ready` fails, so kube-proxy stops sending clients to a node that can't carry their traffic out.
4. **Metrics** (`src/metrics/`): per-peer traffic and handshakes, rejected-handshake and junk-packet counters, and
   the binary's own counters. See [docs/metrics.md](docs/metrics.md).

Decrypted client traffic leaves through the pod's `eth+` interfaces with `MASQUERADE`, so it appears to come from
the pod.

## Security notes

- The `wireguard` container drops all capabilities and adds only `NET_ADMIN`.
- The pod can read every Secret in its namespace (to watch peers), including the server private key. Install it in
  a namespace of its own.
- It needs read access to `nodes` (a ClusterRole) and fails at startup without it.
- Clients reach whatever the pods can reach, including in-cluster Services. Use NetworkPolicies to narrow that.

See [SECURITY.md](SECURITY.md) to report a vulnerability.

## Limitations

- IPv4 only (the tunnel subnet, NAT and packet counters).
- Linux kernel WireGuard only; no userspace implementation.
- One interface (`wg0`) and one subnet per release.
- The rejected-handshake counters need the `xt_u32`, `xt_length` and `xt_comment` kernel modules; without them that
  one metric is left out.

## Building

```sh
cargo test
docker buildx build -f docker/Dockerfile --platform linux/amd64,linux/arm64 -t <registry>/wireguard-node:<tag> --push .
```

The Dockerfile cross-compiles on the build machine's own architecture, so multi-arch builds need no emulation.
Running the binary outside a pod needs Linux, `NET_ADMIN` and a cluster; see `.env.example` for its environment.

## License

[MIT](LICENSE)
