use anyhow::{anyhow, Context, Result};

/// Returns the first usable host in the given IPv4 CIDR subnet — by convention,
/// the WireGuard server's own address.
pub fn server_ip(subnet_cidr: &str) -> Result<String> {
    let network: ipnetwork::IpNetwork = subnet_cidr
        .parse()
        .with_context(|| format!("invalid subnet: {}", subnet_cidr))?;

    let ipnetwork::IpNetwork::V4(net) = network else {
        return Err(anyhow!("only IPv4 subnets are supported"));
    };

    let mut hosts = net.iter();
    hosts.next(); // skip network address

    hosts
        .next()
        .map(|ip| ip.to_string())
        .ok_or_else(|| anyhow!("subnet too small"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_ip_is_first_host() {
        assert_eq!(server_ip("10.200.0.0/24").unwrap(), "10.200.0.1");
        assert_eq!(server_ip("192.168.0.0/16").unwrap(), "192.168.0.1");
    }

    #[test]
    fn rejects_invalid_cidr() {
        assert!(server_ip("not-a-cidr").is_err());
    }
}
