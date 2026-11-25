# Metrics

Every pod serves Prometheus metrics on `:9090/metrics`. The port is not on any Service: scrape the pods directly,
for example with a `PodMonitor` that selects `app: wireguard` and port `metrics`.

| Metric | Type | Labels | Source |
|---|---|---|---|
| `wireguard_sent_bytes_total` | counter | `interface`, `public_key`, `allowed_ips`, `friendly` | `wg show wg0 dump` |
| `wireguard_received_bytes_total` | counter | same | `wg show wg0 dump` |
| `wireguard_latest_handshake_seconds` | gauge (Unix time, 0 = never) | same | `wg show wg0 dump` |
| `wireguard_udp_packets_total` | counter | `interface`, `direction`, `type` | iptables counters, see below |
| `wg_node_watch_events_total` | counter | `kind` | peer Secret watch events |
| `wg_node_syncconf_attempts_total` | counter | `result` | `wg syncconf` runs |
| `wg_node_wg_quick_up_attempts_total` | counter | `result` | `wg-quick up` at startup |
| `wg_node_route_reconciles_total` | counter | | route reconcile passes |
| `wg_node_kernel_route_changes_total` | counter | `action` | routes added or removed |

The three per-peer metrics use the same names as
[prometheus_wireguard_exporter](https://github.com/MindFlavor/prometheus_wireguard_exporter), so existing dashboards
keep working. They are read on every scrape, so a removed peer's series stop at once.

`friendly` is the peer Secret's `wireguard-node.io/name` annotation (empty if unset).

## Rejected handshakes and junk packets

WireGuard never answers a handshake it rejects (unknown peer, bad MAC, replayed timestamp) and always answers a valid
one. Every WireGuard message starts with a 1-byte type and 3 zero bytes, and handshake messages have fixed sizes:

| Type | Message | UDP payload | IPv4 total length | Direction (server) |
|---|---|---|---|---|
| 1 | Handshake initiation | 148 B | 176 | in |
| 2 | Handshake response | 92 B | 120 | out |
| 3 | Cookie reply (under load) | 64 B | 92 | out |
| 4 | Transport data (32 B = keepalive) | ≥ 32 B | ≥ 60 | both |

At startup the binary sets up a chain, `WGNODE_COUNT`, in the pod's own network namespace. It is hooked from `INPUT`
(`--dport`) and `OUTPUT` (`--sport`) on `WG_LISTEN_PORT`, and its rules match by type byte (`u32`) and length:

```
-A WGNODE_COUNT -p udp --dport 51820 -m length --length 176 -m u32 --u32 "0>>22&0x3C@8=0x01000000" -m comment --comment wgnode:in:initiation
-A WGNODE_COUNT -p udp --dport 51820 -m u32 --u32 "0>>22&0x3C@8=0x04000000" -m comment --comment wgnode:in:transport
-A WGNODE_COUNT -p udp --dport 51820 -m comment --comment wgnode:in:all
-A WGNODE_COUNT -p udp --sport 51820 -m length --length 120 -m u32 --u32 "0>>22&0x3C@8=0x02000000" -m comment --comment wgnode:out:response
-A WGNODE_COUNT -p udp --sport 51820 -m length --length 92 -m u32 --u32 "0>>22&0x3C@8=0x03000000" -m comment --comment wgnode:out:cookie
```

`0>>22&0x3C` is the IPv4 header length, `@8` skips the UDP header, and the 4 bytes there are the type and its 3 zero
bytes. The rules have no target, so they only count and never change which packets are accepted.

Setup is safe to repeat: the chain is created if missing and flushed, and the jumps are added only if absent. Each
process start resets the counters, which `increase()` and `rate()` handle as a counter reset. If iptables fails, or the
chain is missing any of the five rules, `wireguard_udp_packets_total` is left out of `/metrics` and the reason is
logged once; nothing else is affected.

Per pod:

- **rejected handshakes** = `in:initiation − out:response − out:cookie`
- **junk** = `in:all − in:initiation − in:transport`: packets on the port that aren't WireGuard (port scanners, probes)

```promql
# Rejected handshakes per 15 min
sum(increase(wireguard_udp_packets_total{direction="in",type="initiation"}[15m]))
  - sum(increase(wireguard_udp_packets_total{direction="out",type=~"response|cookie"}[15m]))

# Junk packets per 15 min
sum(increase(wireguard_udp_packets_total{direction="in",type="all"}[15m]))
  - sum(increase(wireguard_udp_packets_total{direction="in",type=~"initiation|transport"}[15m]))
```

Limits:

- **No source address.** With a Service using `externalTrafficPolicy: Cluster`, kube-proxy rewrites the source
  before the packet reaches the pod. The counters say how many, not who.
- **No reason.** A scanner that doesn't know the server's public key and a client with a revoked key both count as
  rejected.
- **IPv4 only**, like the rest of the data plane.

Requires the `xt_u32`, `xt_length` and `xt_comment` kernel modules on the nodes.

To test from outside your network, send a 148-byte UDP packet starting with `01 00 00 00` (random bytes after) to
the public endpoint: `in:initiation` goes up by 1 and `out:response` doesn't. A real client connecting raises both.

## Health and readiness

- `/health` (liveness) returns 503 only if the peer watcher task has died, so kubelet restarts the pod.
- `/ready` (readiness) also returns 503 while the Node's `NetworkUnavailable` condition is `True`, so kube-proxy stops
  sending VPN clients to a node that can't carry their traffic out. A network outage takes the pod out of the Service
  but never restarts it.
