//! Wraps a wg-native config (suitable for `wg syncconf`) with the wg-quick
//! extensions (`Address`, `PostUp`, `PostDown`) needed by `wg-quick up`.

/// Wraps a wg-native config with wg-quick extensions (Address, PostUp, PostDown)
/// for use with `wg-quick up`.
pub fn wrap_wg_quick(wg_conf: &str, address: &str, post_up: &str, post_down: &str) -> String {
    // Insert wg-quick fields after the [Interface] line.
    let mut out = String::new();
    for line in wg_conf.lines() {
        out.push_str(line);
        out.push('\n');
        if line.trim() == "[Interface]" {
            out.push_str(&format!("Address = {}\n", address));
            if !post_up.is_empty() {
                out.push_str(&format!("PostUp = {}\n", post_up));
            }
            if !post_down.is_empty() {
                out.push_str(&format!("PostDown = {}\n", post_down));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_wg_quick_inserts_address_and_hooks_after_interface() {
        let input = "[Interface]\nListenPort = 51820\nPrivateKey = AAAA\n";
        let out = wrap_wg_quick(input, "10.200.0.1/24", "echo up", "echo down");
        let expected = "\
[Interface]
Address = 10.200.0.1/24
PostUp = echo up
PostDown = echo down
ListenPort = 51820
PrivateKey = AAAA
";
        assert_eq!(out, expected);
    }

    #[test]
    fn wrap_wg_quick_omits_empty_post_hooks() {
        let input = "[Interface]\nListenPort = 51820\n";
        let out = wrap_wg_quick(input, "10.200.0.1/24", "", "");
        assert!(out.contains("Address = 10.200.0.1/24"));
        assert!(!out.contains("PostUp"));
        assert!(!out.contains("PostDown"));
    }

    #[test]
    fn wrap_wg_quick_preserves_peer_sections_verbatim() {
        let input = "[Interface]\nListenPort = 51820\n\n[Peer]\nPublicKey = PUB\nAllowedIPs = 10.200.0.5/32\n";
        let out = wrap_wg_quick(input, "10.200.0.1/24", "up", "down");
        assert!(out.contains("[Peer]\nPublicKey = PUB\nAllowedIPs = 10.200.0.5/32"));
        let interface_pos = out.find("[Interface]").unwrap();
        let address_pos = out.find("Address =").unwrap();
        let peer_pos = out.find("[Peer]").unwrap();
        assert!(interface_pos < address_pos && address_pos < peer_pos);
    }
}
