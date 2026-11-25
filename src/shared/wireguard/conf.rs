//! wg-native config rendering (suitable for `wg syncconf`). No wg-quick
//! extensions — those are layered on by `crate::wg::wrap_wg_quick`.

/// Represents a wg-native config (compatible with `wg syncconf`).
/// Does not include wg-quick extensions (Address, PostUp, PostDown, etc.).
#[derive(Debug, Clone)]
pub struct WgConfig {
    pub listen_port: u16,
    pub private_key: String,
    pub peers: Vec<WgPeer>,
}

/// Represents a [Peer] section.
#[derive(Debug, Clone)]
pub struct WgPeer {
    pub public_key: String,
    pub preshared_key: Option<String>,
    pub allowed_ips: String,
    pub friendly_name: Option<String>,
}

/// Renders a `WgConfig` to a wg-native config string (compatible with `wg syncconf`).
pub fn render_wg_conf(cfg: &WgConfig) -> String {
    let mut out = String::new();

    out.push_str("[Interface]\n");
    out.push_str(&format!("ListenPort = {}\n", cfg.listen_port));
    out.push_str(&format!("PrivateKey = {}\n", cfg.private_key));

    for peer in &cfg.peers {
        out.push('\n');
        write_peer(&mut out, peer);
    }

    out
}

fn write_peer(out: &mut String, peer: &WgPeer) {
    out.push_str("[Peer]\n");
    out.push_str(&format!("PublicKey = {}\n", peer.public_key));
    if let Some(psk) = &peer.preshared_key {
        out.push_str(&format!("PresharedKey = {}\n", psk));
    }
    out.push_str(&format!("AllowedIPs = {}\n", peer.allowed_ips));
    if let Some(name) = &peer.friendly_name {
        out.push_str(&format!("# friendly_name = {}\n", name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_interface_section_with_port_and_key() {
        let cfg = WgConfig {
            listen_port: 51820,
            private_key: "AAAA".into(),
            peers: vec![],
        };
        let out = render_wg_conf(&cfg);
        assert!(out.starts_with("[Interface]\n"));
        assert!(out.contains("ListenPort = 51820"));
        assert!(out.contains("PrivateKey = AAAA"));
    }

    #[test]
    fn renders_peer_with_psk_and_friendly_name() {
        let cfg = WgConfig {
            listen_port: 51820,
            private_key: "AAAA".into(),
            peers: vec![WgPeer {
                public_key: "PUB".into(),
                preshared_key: Some("PSK".into()),
                allowed_ips: "10.200.0.5/32".into(),
                friendly_name: Some("alice".into()),
            }],
        };
        let out = render_wg_conf(&cfg);
        assert!(out.contains("[Peer]"));
        assert!(out.contains("PublicKey = PUB"));
        assert!(out.contains("PresharedKey = PSK"));
        assert!(out.contains("AllowedIPs = 10.200.0.5/32"));
        assert!(out.contains("# friendly_name = alice"));
    }

    #[test]
    fn omits_psk_and_friendly_when_absent() {
        let cfg = WgConfig {
            listen_port: 51820,
            private_key: "AAAA".into(),
            peers: vec![WgPeer {
                public_key: "PUB".into(),
                preshared_key: None,
                allowed_ips: "10.200.0.5/32".into(),
                friendly_name: None,
            }],
        };
        let out = render_wg_conf(&cfg);
        assert!(!out.contains("PresharedKey"));
        assert!(!out.contains("friendly_name"));
    }
}
