//! Prometheus exposition for kernel-level peer metrics. Pure formatting; the
//! data comes from `wg show <iface> dump` (parsed in `wg::show`) and the
//! friendly-name lookup comes from the watcher cache.

use std::collections::{BTreeMap, HashMap};

use crate::shared::wireguard::conf::WgPeer;
use crate::wg::counters::PacketCount;
use crate::wg::show::KernelPeer;

// Drop-in match for prom-wireguard-exporter so existing dashboards keep working.
const WG_SENT_BYTES_TOTAL: &str = "wireguard_sent_bytes_total";
const WG_RECEIVED_BYTES_TOTAL: &str = "wireguard_received_bytes_total";
const WG_LATEST_HANDSHAKE_SECONDS: &str = "wireguard_latest_handshake_seconds";
const WG_UDP_PACKETS_TOTAL: &str = "wireguard_udp_packets_total";

/// Build a `public_key → friendly_name` lookup from the watcher cache. Skips
/// peers that have no friendly name.
pub fn friendly_name_index(cache: &BTreeMap<String, WgPeer>) -> HashMap<&str, &str> {
    cache
        .values()
        .filter_map(|p| {
            p.friendly_name
                .as_deref()
                .map(|n| (p.public_key.as_str(), n))
        })
        .collect()
}

/// Render the kernel-peer Prometheus block. Returns an empty string when
/// there are no peers, so callers can append unconditionally.
pub fn render_kernel_block(
    peers: &[KernelPeer],
    friendly: &HashMap<&str, &str>,
    interface: &str,
) -> String {
    if peers.is_empty() {
        return String::new();
    }

    let mut out = String::new();
    out.push_str(&format!(
        "\n# HELP {WG_SENT_BYTES_TOTAL} Bytes sent to the peer (kernel counter).\n\
         # TYPE {WG_SENT_BYTES_TOTAL} counter\n\
         # HELP {WG_RECEIVED_BYTES_TOTAL} Bytes received from the peer (kernel counter).\n\
         # TYPE {WG_RECEIVED_BYTES_TOTAL} counter\n\
         # HELP {WG_LATEST_HANDSHAKE_SECONDS} Unix epoch of the latest handshake; 0 if never.\n\
         # TYPE {WG_LATEST_HANDSHAKE_SECONDS} gauge\n",
    ));
    for peer in peers {
        let friendly_name = friendly
            .get(peer.public_key.as_str())
            .copied()
            .unwrap_or("");
        let labels = format!(
            r#"interface="{interface}",public_key="{pk}",allowed_ips="{ips}",friendly="{friendly}""#,
            interface = interface,
            pk = escape_label(&peer.public_key),
            ips = escape_label(&peer.allowed_ips),
            friendly = escape_label(friendly_name),
        );
        out.push_str(&format!(
            "{WG_SENT_BYTES_TOTAL}{{{labels}}} {tx}\n\
             {WG_RECEIVED_BYTES_TOTAL}{{{labels}}} {rx}\n\
             {WG_LATEST_HANDSHAKE_SECONDS}{{{labels}}} {hs}\n",
            tx = peer.tx_bytes,
            rx = peer.rx_bytes,
            hs = peer.latest_handshake_unix,
        ));
    }
    out
}

/// Render the listen-port packet counters (iptables, by direction and
/// WireGuard message type). Returns an empty string when there are none.
pub fn render_packet_counts_block(counts: &[PacketCount], interface: &str) -> String {
    if counts.is_empty() {
        return String::new();
    }
    let mut out = format!(
        "\n# HELP {WG_UDP_PACKETS_TOTAL} WireGuard UDP packets on the listen port, by direction and message type (iptables counters in the pod netns).\n\
         # TYPE {WG_UDP_PACKETS_TOTAL} counter\n",
    );
    for c in counts {
        out.push_str(&format!(
            "{WG_UDP_PACKETS_TOTAL}{{interface=\"{interface}\",direction=\"{d}\",type=\"{t}\"}} {p}\n",
            d = escape_label(&c.direction),
            t = escape_label(&c.msg_type),
            p = c.packets,
        ));
    }
    out
}

/// Prometheus exposition format requires escaping `\`, `"`, and `\n` in label
/// values. Public keys are base64 (safe), but allowed_ips and friendly names
/// can contain arbitrary user input.
pub fn escape_label(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str(r"\\"),
            '"' => out.push_str(r#"\""#),
            '\n' => out.push_str(r"\n"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(public_key: &str, allowed_ips: &str, hs: u64, rx: u64, tx: u64) -> KernelPeer {
        KernelPeer {
            public_key: public_key.into(),
            allowed_ips: allowed_ips.into(),
            latest_handshake_unix: hs,
            rx_bytes: rx,
            tx_bytes: tx,
        }
    }

    #[test]
    fn escape_label_passes_through_safe_chars() {
        assert_eq!(escape_label("alice-laptop"), "alice-laptop");
        assert_eq!(escape_label("10.200.0.5/32"), "10.200.0.5/32");
    }

    #[test]
    fn escape_label_handles_quotes_backslashes_newlines() {
        assert_eq!(escape_label(r#"a"b"#), r#"a\"b"#);
        assert_eq!(escape_label(r"a\b"), r"a\\b");
        assert_eq!(escape_label("a\nb"), r"a\nb");
    }

    #[test]
    fn render_kernel_block_empty_peers_yields_empty_string() {
        let friendly = HashMap::new();
        assert_eq!(render_kernel_block(&[], &friendly, "wg0"), "");
    }

    #[test]
    fn render_kernel_block_emits_three_metrics_per_peer_with_help_and_type() {
        let peers = vec![peer("PUB=", "10.200.0.5/32", 1_700_000_000, 1024, 2048)];
        let mut friendly = HashMap::new();
        friendly.insert("PUB=", "alice");

        let out = render_kernel_block(&peers, &friendly, "wg0");

        assert!(out.contains(&format!("# HELP {WG_SENT_BYTES_TOTAL}")));
        assert!(out.contains(&format!("# TYPE {WG_SENT_BYTES_TOTAL} counter")));
        assert!(out.contains(&format!("# HELP {WG_RECEIVED_BYTES_TOTAL}")));
        assert!(out.contains(&format!("# TYPE {WG_LATEST_HANDSHAKE_SECONDS} gauge")));

        assert!(out.contains(&format!(
            r#"{WG_SENT_BYTES_TOTAL}{{interface="wg0",public_key="PUB=",allowed_ips="10.200.0.5/32",friendly="alice"}} 2048"#
        )));
        assert!(out.contains(&format!(
            r#"{WG_RECEIVED_BYTES_TOTAL}{{interface="wg0",public_key="PUB=",allowed_ips="10.200.0.5/32",friendly="alice"}} 1024"#
        )));
        assert!(out.contains(&format!(
            r#"{WG_LATEST_HANDSHAKE_SECONDS}{{interface="wg0",public_key="PUB=",allowed_ips="10.200.0.5/32",friendly="alice"}} 1700000000"#
        )));
    }

    #[test]
    fn render_kernel_block_uses_empty_friendly_when_unmapped() {
        let peers = vec![peer("BOB=", "10.200.0.6/32", 0, 0, 0)];
        let friendly: HashMap<&str, &str> = HashMap::new();

        let out = render_kernel_block(&peers, &friendly, "wg0");
        assert!(out.contains(r#"friendly="""#));
    }

    #[test]
    fn render_kernel_block_escapes_label_contents() {
        let peers = vec![peer("PUB=", "10.0.0.1/32", 0, 0, 0)];
        let mut friendly = HashMap::new();
        friendly.insert("PUB=", r#"a"b\c"#);

        let out = render_kernel_block(&peers, &friendly, "wg0");
        assert!(out.contains(r#"friendly="a\"b\\c""#));
    }

    #[test]
    fn render_packet_counts_block_emits_one_series_per_rule() {
        let counts = vec![
            PacketCount {
                direction: "in".into(),
                msg_type: "initiation".into(),
                packets: 1234,
            },
            PacketCount {
                direction: "out".into(),
                msg_type: "cookie".into(),
                packets: 0,
            },
        ];
        let out = render_packet_counts_block(&counts, "wg0");
        assert!(out.contains(&format!("# HELP {WG_UDP_PACKETS_TOTAL} ")));
        assert!(out.contains(&format!("# TYPE {WG_UDP_PACKETS_TOTAL} counter")));
        assert!(out.contains(&format!(
            r#"{WG_UDP_PACKETS_TOTAL}{{interface="wg0",direction="in",type="initiation"}} 1234"#
        )));
        assert!(out.contains(&format!(
            r#"{WG_UDP_PACKETS_TOTAL}{{interface="wg0",direction="out",type="cookie"}} 0"#
        )));
    }

    #[test]
    fn render_packet_counts_block_empty_yields_empty_string() {
        assert_eq!(render_packet_counts_block(&[], "wg0"), "");
    }

    #[test]
    fn friendly_name_index_skips_peers_without_friendly_name() {
        let mut cache = BTreeMap::new();
        cache.insert(
            "id1".to_string(),
            WgPeer {
                public_key: "A".into(),
                preshared_key: None,
                allowed_ips: "10.0.0.1/32".into(),
                friendly_name: Some("alice".into()),
            },
        );
        cache.insert(
            "id2".to_string(),
            WgPeer {
                public_key: "B".into(),
                preshared_key: None,
                allowed_ips: "10.0.0.2/32".into(),
                friendly_name: None,
            },
        );

        let map = friendly_name_index(&cache);
        assert_eq!(map.len(), 1);
        assert_eq!(map.get("A").copied(), Some("alice"));
        assert!(!map.contains_key("B"));
    }
}
