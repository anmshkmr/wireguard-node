//! Kernel route reconciliation for the WireGuard interface.
//!
//! `wg syncconf` updates WireGuard protocol state but does not touch the
//! routing table; without this, peers added after `wg-quick up` have no
//! `dev <interface>` route and reply packets leak out via the default route.

use std::collections::HashSet;
use std::process::Command;

use tracing::{info, warn};

use super::cidr::canonicalize_cidr;
use crate::metrics;

/// Reconcile kernel routes on `interface` against the desired set of CIDRs.
/// Routes with `proto kernel` (e.g. IPv6 link-local) are left untouched.
pub fn reconcile_routes(interface: &str, desired: &HashSet<String>) {
    metrics::record_route_reconcile();
    let current = match list_current_routes(interface) {
        Ok(c) => c,
        Err(e) => {
            warn!(interface = %interface, "could not list current routes: {}", e);
            return;
        }
    };

    for cidr in desired.difference(&current) {
        run_ip_route(interface, "replace", cidr);
        metrics::record_route_change("add");
    }
    for cidr in current.difference(desired) {
        run_ip_route(interface, "del", cidr);
        metrics::record_route_change("del");
    }
}

fn list_current_routes(interface: &str) -> Result<HashSet<String>, String> {
    let mut routes = HashSet::new();
    for family in ["-4", "-6"] {
        let output = Command::new("ip")
            .args([family, "route", "show", "dev", interface])
            .output()
            .map_err(|e| format!("ip route show: {}", e))?;
        if !output.status.success() {
            continue;
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            if line.contains("proto kernel") {
                continue;
            }
            let Some(token) = line.split_whitespace().next() else {
                continue;
            };
            let cidr = if token == "default" {
                if family == "-6" {
                    "::/0".to_string()
                } else {
                    "0.0.0.0/0".to_string()
                }
            } else {
                canonicalize_cidr(token)
            };
            routes.insert(cidr);
        }
    }
    Ok(routes)
}

fn run_ip_route(interface: &str, action: &str, cidr: &str) {
    let family = if cidr.contains(':') { "-6" } else { "-4" };
    let output = match Command::new("ip")
        .args([family, "route", action, cidr, "dev", interface])
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            warn!(action = %action, cidr = %cidr, "ip route exec failed: {}", e);
            return;
        }
    };
    if output.status.success() {
        info!(action = %action, cidr = %cidr, interface = %interface, "route updated");
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        warn!(action = %action, cidr = %cidr, "ip route failed: {}", stderr.trim());
    }
}
