//! Process configuration loaded from environment variables at startup.

use crate::shared::env::{
    require_base64_32byte_env, require_cidr_env, require_env, require_port_env,
};

// ── Binary↔chart contract constants ─────────────────────────────────────────
//
// Pinned in the binary because the chart references them from multiple
// places (containerPort, port name binding on probes, ConfigMap key). An env
// alone wouldn't be operator-tunable without correlated chart edits, so we
// don't dress it up as one.

/// WireGuard kernel interface name. Used both as the syncconf target and to
/// derive the config file path. The `wg0.conf` ConfigMap key in the chart is
/// fixed at this same name; renaming would require correlated chart edits.
pub const WG_INTERFACE: &str = "wg0";

/// Port for the Prometheus `/metrics`, `/health` and `/ready` listener. Bound on
/// `0.0.0.0` (not via any Service); PodMonitor scrapes pods directly by
/// IP+port. MUST match `containerPort` and the named port on probes in
/// the chart's DaemonSet template.
pub const METRICS_PORT: u16 = 9090;

/// On-disk path of the wg-quick config file, derived from [`WG_INTERFACE`].
/// The `/etc/wireguard` prefix is the mount path of the `wg-conf` volume in
/// the daemonset.
pub const CONFIG_FILE: &str = "/etc/wireguard/wg0.conf";

#[derive(Clone)]
pub struct Config {
    /// WireGuard interface address (e.g. "10.200.0.1").
    pub wg_address: String,
    pub wg_post_up: String,
    pub wg_post_down: String,
    /// WireGuard server private key (base64-encoded).
    pub wg_private_key: String,
    /// WireGuard listen port.
    pub wg_listen_port: u16,
    /// This pod's Node (downward API `spec.nodeName`); its `NetworkUnavailable`
    /// condition drives `/ready`.
    pub node_name: String,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let wg_subnet = require_cidr_env("WG_SUBNET")?;
        let wg_address = crate::shared::wireguard::subnet::server_ip(&wg_subnet)?;
        let egress_interface = require_env("EGRESS_INTERFACE")?;
        let wg_post_up = iptables_rules('A', &egress_interface);
        let wg_post_down = iptables_rules('D', &egress_interface);
        let wg_private_key = require_base64_32byte_env("WG_PRIVATE_KEY", "wg genkey")?;
        let wg_listen_port = require_port_env("WG_LISTEN_PORT")?;
        let node_name = require_env("NODE_NAME")?;

        Ok(Config {
            wg_address,
            wg_post_up,
            wg_post_down,
            wg_private_key,
            wg_listen_port,
            node_name,
        })
    }
}

/// Build PostUp/PostDown rules. `action` is `'A'` (append, for PostUp) or
/// `'D'` (delete, for PostDown). Includes:
/// - FORWARD accept rules for the WireGuard interface
/// - MASQUERADE for outbound NAT
///
/// Note: wg-quick manages kernel routes from the Address field, so we do NOT
/// add explicit `ip route` commands here (they conflict with wg-quick's own
/// route setup and can cause `set -e` failures).
fn iptables_rules(action: char, egress_iface: &str) -> String {
    format!(
        "iptables -{action} FORWARD -i %i -j ACCEPT; \
         iptables -{action} FORWARD -o %i -j ACCEPT; \
         iptables -t nat -{action} POSTROUTING -o {egress_iface} -j MASQUERADE"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iptables_rules_uses_action_for_all_three_chains() {
        let up = iptables_rules('A', "eth0");
        assert!(up.contains("iptables -A FORWARD -i %i -j ACCEPT"));
        assert!(up.contains("iptables -A FORWARD -o %i -j ACCEPT"));
        assert!(up.contains("iptables -t nat -A POSTROUTING -o eth0 -j MASQUERADE"));

        let down = iptables_rules('D', "eth0");
        assert!(down.contains("iptables -D FORWARD -i %i -j ACCEPT"));
        assert!(down.contains("iptables -D FORWARD -o %i -j ACCEPT"));
        assert!(down.contains("iptables -t nat -D POSTROUTING -o eth0 -j MASQUERADE"));
    }

    #[test]
    fn iptables_rules_threads_egress_interface_through() {
        let up = iptables_rules('A', "ens5");
        assert!(up.contains("-o ens5"));
        assert!(!up.contains("eth0"));
    }
}
