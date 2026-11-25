//! CIDR helpers shared by the AllowedIPs parser and the route reconciler.

use std::collections::HashSet;

/// Extract the canonicalized set of CIDRs from `AllowedIPs = ...` lines in a
/// wg-native peer config string. Bare addresses become /32 (IPv4) or /128
/// (IPv6).
pub fn parse_allowed_ips(peers: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for line in peers.lines() {
        let line = line.trim();
        let Some(eq) = line.find('=') else { continue };
        if !line[..eq].trim().eq_ignore_ascii_case("AllowedIPs") {
            continue;
        }
        for cidr in line[eq + 1..].split(',') {
            let cidr = cidr.trim();
            if !cidr.is_empty() {
                out.insert(canonicalize_cidr(cidr));
            }
        }
    }
    out
}

pub(super) fn canonicalize_cidr(cidr: &str) -> String {
    if cidr.contains('/') {
        cidr.to_string()
    } else if cidr.contains(':') {
        format!("{}/128", cidr)
    } else {
        format!("{}/32", cidr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_allowed_ips_extracts_single_v4() {
        let peers = "[Peer]\nPublicKey = PUB\nAllowedIPs = 10.200.0.5/32\n";
        let out = parse_allowed_ips(peers);
        assert_eq!(out.len(), 1);
        assert!(out.contains("10.200.0.5/32"));
    }

    #[test]
    fn parse_allowed_ips_handles_multiple_peers_and_comma_lists() {
        let peers = "\
[Peer]
PublicKey = A
AllowedIPs = 10.200.0.5/32, 10.200.0.6/32
[Peer]
PublicKey = B
AllowedIPs = 10.200.0.7/32
";
        let out = parse_allowed_ips(peers);
        assert_eq!(out.len(), 3);
        assert!(out.contains("10.200.0.5/32"));
        assert!(out.contains("10.200.0.6/32"));
        assert!(out.contains("10.200.0.7/32"));
    }

    #[test]
    fn parse_allowed_ips_canonicalizes_bare_addresses() {
        let peers = "AllowedIPs = 10.0.0.1, fd00::1\n";
        let out = parse_allowed_ips(peers);
        assert!(out.contains("10.0.0.1/32"));
        assert!(out.contains("fd00::1/128"));
    }

    #[test]
    fn parse_allowed_ips_is_case_insensitive_on_key() {
        let peers = "allowedips = 10.0.0.1/32\nALLOWEDIPS = 10.0.0.2/32\n";
        let out = parse_allowed_ips(peers);
        assert!(out.contains("10.0.0.1/32"));
        assert!(out.contains("10.0.0.2/32"));
    }

    #[test]
    fn parse_allowed_ips_ignores_other_keys_and_garbage() {
        let peers = "PublicKey = PUB\nPresharedKey = PSK\n# comment\nrandom line without equals\nAllowedIPs = 10.0.0.1/32\n";
        let out = parse_allowed_ips(peers);
        assert_eq!(out.len(), 1);
        assert!(out.contains("10.0.0.1/32"));
    }

    #[test]
    fn parse_allowed_ips_drops_empty_entries_in_list() {
        let peers = "AllowedIPs = 10.0.0.1/32, , 10.0.0.2/32,\n";
        let out = parse_allowed_ips(peers);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn canonicalize_passthrough_when_prefix_present() {
        assert_eq!(canonicalize_cidr("10.0.0.1/32"), "10.0.0.1/32");
        assert_eq!(canonicalize_cidr("fd00::1/128"), "fd00::1/128");
        assert_eq!(canonicalize_cidr("10.0.0.0/24"), "10.0.0.0/24");
    }

    #[test]
    fn canonicalize_bare_v4_appends_slash_32() {
        assert_eq!(canonicalize_cidr("10.0.0.1"), "10.0.0.1/32");
    }

    #[test]
    fn canonicalize_bare_v6_appends_slash_128() {
        assert_eq!(canonicalize_cidr("fd00::1"), "fd00::1/128");
        assert_eq!(canonicalize_cidr("::1"), "::1/128");
    }
}
