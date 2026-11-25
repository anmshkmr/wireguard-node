//! Parse `wg show <iface> dump` output for kernel-level peer state.
//!
//! Output format (tab-delimited):
//!
//!   First line — interface row:
//!     <private-key>  <public-key>  <listen-port>  <fwmark>
//!
//!   Subsequent lines — one per peer:
//!     <public-key>  <preshared-key>  <endpoint>  <allowed-ips>  <latest-handshake>  <transfer-rx>  <transfer-tx>  <persistent-keepalive>
//!
//! Sentinel values: `(none)` for fields with no value (e.g. preshared-key when
//! none is set), `off` for persistent-keepalive when disabled, `0` for
//! latest-handshake when no handshake has occurred yet. We pass the public
//! key, allowed-ips, latest-handshake, and transfer counters through; the rest
//! is ignored.
//!
//! Drop-in replacement for what prom-wireguard-exporter scrapes from the same
//! `wg show ... dump` source.

use std::process::Command;

use tracing::warn;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelPeer {
    pub public_key: String,
    pub allowed_ips: String,
    /// Unix epoch seconds of the most recent handshake. `0` means "never".
    pub latest_handshake_unix: u64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

/// Run `wg show <interface> dump` and parse the per-peer lines. Returns an
/// empty Vec on any error so the metrics endpoint can still emit app-level
/// data even when the kernel module isn't responding.
pub fn dump_peers(interface: &str) -> Vec<KernelPeer> {
    let output = match Command::new("wg")
        .args(["show", interface, "dump"])
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            warn!(interface = %interface, "wg show dump exec failed: {e}");
            return Vec::new();
        }
    };

    if !output.status.success() {
        warn!(
            interface = %interface,
            stderr = %String::from_utf8_lossy(&output.stderr).trim(),
            "wg show dump returned non-zero",
        );
        return Vec::new();
    }

    parse_dump(&String::from_utf8_lossy(&output.stdout))
}

fn parse_dump(s: &str) -> Vec<KernelPeer> {
    let mut peers = Vec::new();
    // First line is the interface row; skip it.
    for line in s.lines().skip(1) {
        if let Some(peer) = parse_peer_line(line) {
            peers.push(peer);
        }
    }
    peers
}

fn parse_peer_line(line: &str) -> Option<KernelPeer> {
    let cols: Vec<&str> = line.split('\t').collect();
    if cols.len() < 8 {
        return None;
    }
    let public_key = cols[0].trim().to_string();
    let allowed_ips = cols[3].trim().to_string();
    let latest_handshake_unix = cols[4].trim().parse::<u64>().unwrap_or(0);
    let rx_bytes = cols[5].trim().parse::<u64>().unwrap_or(0);
    let tx_bytes = cols[6].trim().parse::<u64>().unwrap_or(0);

    if public_key.is_empty() {
        return None;
    }

    Some(KernelPeer {
        public_key,
        allowed_ips,
        latest_handshake_unix,
        rx_bytes,
        tx_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Sample output structured as tab-delimited per `wg show ... dump` docs.
    const SAMPLE: &str = concat!(
        // interface row
        "PRIV_KEY_BASE64=\tSERVER_PUB_KEY=\t51820\toff\n",
        // peer rows
        "ALICE_PUB=\tPSK_ALICE=\t1.2.3.4:51820\t10.200.0.5/32\t1700000000\t1024\t2048\toff\n",
        "BOB_PUB=\t(none)\t(none)\t10.200.0.6/32\t0\t0\t0\toff\n",
    );

    #[test]
    fn parses_two_peers_skipping_interface_row() {
        let peers = parse_dump(SAMPLE);
        assert_eq!(peers.len(), 2);
        assert_eq!(peers[0].public_key, "ALICE_PUB=");
        assert_eq!(peers[0].allowed_ips, "10.200.0.5/32");
        assert_eq!(peers[0].latest_handshake_unix, 1_700_000_000);
        assert_eq!(peers[0].rx_bytes, 1024);
        assert_eq!(peers[0].tx_bytes, 2048);
    }

    #[test]
    fn never_handshaked_peer_yields_zero() {
        let peers = parse_dump(SAMPLE);
        assert_eq!(peers[1].public_key, "BOB_PUB=");
        assert_eq!(peers[1].latest_handshake_unix, 0);
        assert_eq!(peers[1].rx_bytes, 0);
        assert_eq!(peers[1].tx_bytes, 0);
    }

    #[test]
    fn empty_input_yields_no_peers() {
        assert!(parse_dump("").is_empty());
    }

    #[test]
    fn interface_row_only_yields_no_peers() {
        assert!(parse_dump("PRIV=\tPUB=\t51820\toff\n").is_empty());
    }

    #[test]
    fn malformed_line_is_skipped_not_panicked() {
        let s = "iface_row\tx\ty\tz\nbroken\tline\nALICE_PUB=\tPSK\t1.2.3.4:51820\t10.0.0.1/32\t1700\t100\t200\toff\n";
        let peers = parse_dump(s);
        assert_eq!(peers.len(), 1);
        assert_eq!(peers[0].public_key, "ALICE_PUB=");
    }
}
