//! Count-only iptables rules on the WireGuard listen port, by message type.
//!
//! WireGuard never answers a handshake it rejects (unknown peer, bad MAC,
//! replayed timestamp) and replies to a valid one, so per pod:
//!
//! - rejected handshakes = in:initiation − out:response − out:cookie
//! - junk                = in:all − in:initiation − in:transport
//!
//! Every WireGuard message starts with a 1-byte type and 3 zero bytes; the
//! handshake messages also have fixed sizes (IPv4 total length 176 for an
//! initiation, 120 for a response, 92 for a cookie reply). The rules live in a
//! dedicated chain in the pod's own netns, hooked from INPUT (`--dport`) and
//! OUTPUT (`--sport`). They have no target, so they only count and never
//! change what happens to a packet.
//!
//! Setup is idempotent (`-N` ignoring "exists", `-F`, then `-C || -I` for the
//! jumps) because PostDown may not run when only the process restarted.
//! Flushing resets the counters, which Prometheus treats as a counter reset.

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result};
use tracing::{info, warn};

pub const CHAIN: &str = "WGNODE_COUNT";

/// Prefix of the rule comments; the full comment is `wgnode:<direction>:<type>`.
const COMMENT_PREFIX: &str = "wgnode:";

/// `0>>22&0x3C` is the IPv4 header length, `@8` skips the UDP header, and the
/// 4 bytes there are the message type followed by 3 zero bytes.
fn type_match(msg_type: u8) -> String {
    format!("0>>22&0x3C@8=0x{msg_type:02X}000000")
}

/// One counting rule: `(direction, type, port flag, IPv4 total length, WireGuard type byte)`.
type RuleSpec = (
    &'static str,
    &'static str,
    &'static str,
    Option<u16>,
    Option<u8>,
);

/// The counting rules, in order. Every (direction, type) pair here is one
/// series of `wireguard_udp_packets_total`.
const RULES: &[RuleSpec] = &[
    ("in", "initiation", "--dport", Some(176), Some(1)),
    ("in", "transport", "--dport", None, Some(4)),
    ("in", "all", "--dport", None, None),
    ("out", "response", "--sport", Some(120), Some(2)),
    ("out", "cookie", "--sport", Some(92), Some(3)),
];

/// Packet counts read from the chain, one per rule, in [`RULES`] order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PacketCount {
    pub direction: String,
    pub msg_type: String,
    pub packets: u64,
}

/// `iptables` argument lists that append the counting rules to [`CHAIN`].
/// None of them has a `-j`: they only count.
pub fn counting_rules(port: u16) -> Vec<Vec<String>> {
    RULES
        .iter()
        .map(|&(direction, msg_type, port_flag, length, type_byte)| {
            let mut args: Vec<String> = ["-A", CHAIN, "-p", "udp", port_flag]
                .iter()
                .map(|s| s.to_string())
                .collect();
            args.push(port.to_string());
            if let Some(len) = length {
                args.extend([
                    "-m".into(),
                    "length".into(),
                    "--length".into(),
                    len.to_string(),
                ]);
            }
            if let Some(t) = type_byte {
                args.extend(["-m".into(), "u32".into(), "--u32".into(), type_match(t)]);
            }
            args.extend([
                "-m".into(),
                "comment".into(),
                "--comment".into(),
                format!("{COMMENT_PREFIX}{direction}:{msg_type}"),
            ]);
            args
        })
        .collect()
}

/// The two jumps into [`CHAIN`], without the `-C`/`-I` verb:
/// `(builtin chain, rest of the rule)`.
pub fn jump_rules(port: u16) -> Vec<(&'static str, Vec<String>)> {
    [("INPUT", "--dport"), ("OUTPUT", "--sport")]
        .into_iter()
        .map(|(builtin, flag)| {
            let rest = ["-p", "udp", flag, &port.to_string(), "-j", CHAIN]
                .iter()
                .map(|s| s.to_string())
                .collect();
            (builtin, rest)
        })
        .collect()
}

/// Create (or reset) the chain, add the counting rules, and hook the chain
/// from INPUT/OUTPUT once. Safe to run on every start.
pub fn setup(port: u16) -> Result<()> {
    // -N fails if the chain is left from a previous run; -F below catches any
    // real error (no iptables, no NET_ADMIN).
    let _ = iptables(&["-N", CHAIN]);
    iptables(&["-F", CHAIN])?;
    for rule in counting_rules(port) {
        iptables(&rule.iter().map(String::as_str).collect::<Vec<_>>())?;
    }
    for (builtin, rest) in jump_rules(port) {
        let mut check = vec!["-C", builtin];
        check.extend(rest.iter().map(String::as_str));
        if iptables(&check).is_err() {
            let mut insert = vec!["-I", builtin];
            insert.extend(rest.iter().map(String::as_str));
            iptables(&insert)?;
        }
    }
    info!(chain = CHAIN, port, "WireGuard packet counters set up");
    Ok(())
}

/// Read the counters with `iptables -L <chain> -v -x -n`. Returns `None` when
/// iptables fails or a rule is missing, so callers skip the whole block rather
/// than publish counts that don't add up. Logs the first failure only.
pub fn read() -> Option<Vec<PacketCount>> {
    static LOGGED: AtomicBool = AtomicBool::new(false);
    let log_once = |msg: String| {
        if !LOGGED.swap(true, Ordering::Relaxed) {
            warn!("WireGuard packet counters unavailable (logged once): {msg}");
        }
    };

    let output = match Command::new("iptables")
        .args(["-L", CHAIN, "-v", "-x", "-n"])
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            log_once(format!("iptables exec failed: {e}"));
            return None;
        }
    };
    if !output.status.success() {
        log_once(format!(
            "iptables -L {CHAIN} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
        return None;
    }

    let counts = parse_listing(&String::from_utf8_lossy(&output.stdout));
    if counts.len() != RULES.len() {
        log_once(format!(
            "expected {} counting rules in {CHAIN}, found {}",
            RULES.len(),
            counts.len()
        ));
        return None;
    }
    Some(counts)
}

/// Parse `iptables -L <chain> -v -x -n`: the first column is the packet count
/// and the rule's comment shows as `/* wgnode:<direction>:<type> */`. Lines
/// without a `wgnode:` comment (headers, other rules) are skipped.
fn parse_listing(s: &str) -> Vec<PacketCount> {
    s.lines()
        .filter_map(|line| {
            let packets = line.split_whitespace().next()?.parse::<u64>().ok()?;
            let start = line.find("/* ")? + 3;
            let end = start + line[start..].find(" */")?;
            let comment = line[start..end].strip_prefix(COMMENT_PREFIX)?;
            let (direction, msg_type) = comment.split_once(':')?;
            Some(PacketCount {
                direction: direction.to_string(),
                msg_type: msg_type.to_string(),
                packets,
            })
        })
        .collect()
}

fn iptables(args: &[&str]) -> Result<()> {
    let output = Command::new("iptables")
        .args(args)
        .output()
        .context("failed to execute iptables")?;
    if output.status.success() {
        Ok(())
    } else {
        anyhow::bail!(
            "iptables {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(port: u16) -> Vec<String> {
        counting_rules(port).iter().map(|r| r.join(" ")).collect()
    }

    #[test]
    fn counting_rules_match_type_and_size_on_the_listen_port() {
        let rules = joined(51820);
        assert_eq!(
            rules,
            vec![
                "-A WGNODE_COUNT -p udp --dport 51820 -m length --length 176 -m u32 --u32 0>>22&0x3C@8=0x01000000 -m comment --comment wgnode:in:initiation",
                "-A WGNODE_COUNT -p udp --dport 51820 -m u32 --u32 0>>22&0x3C@8=0x04000000 -m comment --comment wgnode:in:transport",
                "-A WGNODE_COUNT -p udp --dport 51820 -m comment --comment wgnode:in:all",
                "-A WGNODE_COUNT -p udp --sport 51820 -m length --length 120 -m u32 --u32 0>>22&0x3C@8=0x02000000 -m comment --comment wgnode:out:response",
                "-A WGNODE_COUNT -p udp --sport 51820 -m length --length 92 -m u32 --u32 0>>22&0x3C@8=0x03000000 -m comment --comment wgnode:out:cookie",
            ]
        );
    }

    #[test]
    fn counting_rules_only_count() {
        for rule in counting_rules(51820) {
            assert!(!rule.iter().any(|a| a == "-j" || a == "-g"), "{rule:?}");
            assert_eq!(rule[0], "-A");
            assert_eq!(rule[1], CHAIN);
        }
    }

    #[test]
    fn rules_thread_the_listen_port_through() {
        for rule in joined(41000) {
            assert!(rule.contains("port 41000 "), "{rule}");
            assert!(!rule.contains("51820"), "{rule}");
        }
        for (_, rest) in jump_rules(41000) {
            assert!(rest.contains(&"41000".to_string()));
        }
    }

    #[test]
    fn jump_rules_hook_input_by_dport_and_output_by_sport() {
        let jumps: Vec<(&str, String)> = jump_rules(51820)
            .into_iter()
            .map(|(b, r)| (b, r.join(" ")))
            .collect();
        assert_eq!(
            jumps,
            vec![
                ("INPUT", "-p udp --dport 51820 -j WGNODE_COUNT".to_string()),
                ("OUTPUT", "-p udp --sport 51820 -j WGNODE_COUNT".to_string()),
            ]
        );
    }

    // Captured 2026-11-24 from a live pod (`iptables -L WGNODE_COUNT -v -x -n`,
    // iptables v1.8.9 nf_tables) after one fake initiation and one junk packet.
    // Target-less rules leave the target column empty, prot prints as `17`,
    // and u32 renders in hex.
    const LISTING: &str = "\
Chain WGNODE_COUNT (2 references)
    pkts      bytes target     prot opt in     out     source               destination
       2      352            17   --  *      *       0.0.0.0/0            0.0.0.0/0            udp dpt:51820 length 176 u32 \"0x0>>0x16&0x3c@0x8=0x1000000\" /* wgnode:in:initiation */
    2219   920196            17   --  *      *       0.0.0.0/0            0.0.0.0/0            udp dpt:51820 u32 \"0x0>>0x16&0x3c@0x8=0x4000000\" /* wgnode:in:transport */
    2222   920589            17   --  *      *       0.0.0.0/0            0.0.0.0/0            udp dpt:51820 /* wgnode:in:all */
       1      120            17   --  *      *       0.0.0.0/0            0.0.0.0/0            udp spt:51820 length 120 u32 \"0x0>>0x16&0x3c@0x8=0x2000000\" /* wgnode:out:response */
       0        0            17   --  *      *       0.0.0.0/0            0.0.0.0/0            udp spt:51820 length 92 u32 \"0x0>>0x16&0x3c@0x8=0x3000000\" /* wgnode:out:cookie */
";

    fn count(d: &str, t: &str, p: u64) -> PacketCount {
        PacketCount {
            direction: d.into(),
            msg_type: t.into(),
            packets: p,
        }
    }

    #[test]
    fn parses_packet_counts_by_comment() {
        assert_eq!(
            parse_listing(LISTING),
            vec![
                count("in", "initiation", 2),
                count("in", "transport", 2219),
                count("in", "all", 2222),
                count("out", "response", 1),
                count("out", "cookie", 0),
            ]
        );
    }

    #[test]
    fn skips_headers_and_rules_without_a_wgnode_comment() {
        let s = "\
Chain WGNODE_COUNT (2 references)
    pkts      bytes target     prot opt in     out     source               destination
       5      300            17   --  *      *       0.0.0.0/0            0.0.0.0/0            udp dpt:51820 /* someone else */
       7      420            17   --  *      *       0.0.0.0/0            0.0.0.0/0            udp dpt:51820
";
        assert!(parse_listing(s).is_empty());
        assert!(parse_listing("").is_empty());
    }
}
