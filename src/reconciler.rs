//! Owns the desired-state reconciliation loop: render the wg config from the
//! peer cache, and apply it to the kernel via `wg-quick up` (initial) or
//! `wg syncconf` (steady-state). Routes are reconciled afterward because
//! `wg syncconf` does not touch the routing table.

use sha2::{Digest, Sha256};
use tracing::{error, info, warn};

use crate::config::{self, Config};
use crate::metrics;
use crate::shared::wireguard::conf::{render_wg_conf, WgConfig, WgPeer};
use crate::wg;

pub struct Reconciler {
    cfg: Config,
    last_hash: [u8; 32],
}

impl Reconciler {
    pub fn new(cfg: Config) -> Self {
        Self {
            cfg,
            last_hash: [0u8; 32],
        }
    }

    /// Render the initial config, write it, and bring the interface up via
    /// `wg-quick`. On success, records the resulting config hash so `tick` can
    /// short-circuit when nothing has changed.
    pub async fn initial_bringup(&mut self, peers: Vec<WgPeer>) {
        let full_conf = render_wg_conf(&self.build_wg_config(peers));

        let wg_quick_conf = wg::wrap_wg_quick(
            &full_conf,
            &self.cfg.wg_address,
            &self.cfg.wg_post_up,
            &self.cfg.wg_post_down,
        );
        write_config(config::CONFIG_FILE, &wg_quick_conf);

        let ok = run_wg_op(
            move || {
                // Only the process restarted (crash, OOM kill, SIGTERM to the
                // container): the pod's network namespace still has wg0 and its
                // NAT rules, so `wg-quick up` would fail with "already exists"
                // and leave the old config in place. Recreate it so startup
                // always takes the same path; the pod's tunnels drop for about
                // a second and clients reconnect on their next packet.
                if wg::interface_exists(config::WG_INTERFACE) {
                    warn!(
                        interface = %config::WG_INTERFACE,
                        "interface left from a previous run; recreating it"
                    );
                    if let Err(e) = wg::wg_quick_down(config::WG_INTERFACE, config::CONFIG_FILE) {
                        warn!("{e:#}");
                    }
                }
                wg::wg_quick_up(config::WG_INTERFACE, config::CONFIG_FILE)
            },
            "wg-quick up",
            metrics::record_wg_quick_up_attempt,
        )
        .await;
        if ok {
            info!("WireGuard interface is up");
            self.last_hash = hash_config(&full_conf);
            wg::reconcile_routes(config::WG_INTERFACE, &wg::parse_allowed_ips(&full_conf));
        }
    }

    /// One reconcile cycle: render, hash-compare against the last applied
    /// config, and run `wg syncconf` + route reconciliation if the peer set
    /// has changed.
    pub async fn tick(&mut self, peers: Vec<WgPeer>) {
        let full_conf = render_wg_conf(&self.build_wg_config(peers));
        let new_hash = hash_config(&full_conf);
        if new_hash == self.last_hash {
            return;
        }

        info!("peer set changed — applying wg syncconf");
        let syncconf_file = format!("{}.syncconf", config::CONFIG_FILE);
        write_config(&syncconf_file, &full_conf);

        let file = syncconf_file;
        let ok = run_wg_op(
            move || wg::run_syncconf(config::WG_INTERFACE, &file),
            "wg syncconf",
            metrics::record_syncconf_attempt,
        )
        .await;
        if ok {
            self.last_hash = new_hash;
            wg::reconcile_routes(config::WG_INTERFACE, &wg::parse_allowed_ips(&full_conf));
        }
    }

    fn build_wg_config(&self, peers: Vec<WgPeer>) -> WgConfig {
        WgConfig {
            listen_port: self.cfg.wg_listen_port,
            private_key: self.cfg.wg_private_key.clone(),
            peers,
        }
    }
}

/// Run a blocking `wg`/`wg-quick` invocation on the blocking pool, record an
/// attempt counter, and log on failure. Returns `true` on success so the caller
/// can gate follow-up work (route reconcile, hash update).
async fn run_wg_op<F>(op: F, label: &'static str, record: fn(&'static str)) -> bool
where
    F: FnOnce() -> anyhow::Result<()> + Send + 'static,
{
    match tokio::task::spawn_blocking(op).await {
        Ok(Ok(())) => {
            record("success");
            true
        }
        Ok(Err(e)) => {
            record("error");
            warn!("{label} failed: {e:#}");
            false
        }
        Err(e) => {
            record("panic");
            error!("{label} task panicked: {e}");
            false
        }
    }
}

fn write_config(path: &str, content: &str) {
    if let Err(e) = std::fs::write(path, content) {
        error!(path = %path, "failed to write config file: {}", e);
    }
}

fn hash_config(content: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    hasher.finalize().into()
}
