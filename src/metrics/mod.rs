//! Prometheus metrics for the wireguard data-plane binary.
//!
//! Two sources, one endpoint:
//!
//! - **App-level metrics** — counters/gauges from this binary (watch events,
//!   syncconf attempts, route reconciles, peer-cache size). Recorded via the
//!   `metrics` crate facade and rendered through axum-prometheus's handle.
//!
//! - **Kernel-level peer metrics** — `wireguard_sent_bytes_total`,
//!   `wireguard_received_bytes_total`, `wireguard_latest_handshake_seconds`.
//!   Sourced from `wg show <iface> dump` per scrape and rendered as raw
//!   Prometheus exposition lines so peers that go away don't leave stale
//!   series in the recorder. Same metric names as prom-wireguard-exporter
//!   for drop-in dashboard compatibility.
//!
//! - **Listen-port packet counters** — `wireguard_udp_packets_total` by
//!   direction and WireGuard message type, read per scrape from the count-only
//!   iptables chain set up at startup (`wg::counters`). Omitted when the chain
//!   couldn't be set up or read; never fails the scrape.
//!
//! `render_metrics` concatenates all three sources into one response.
//!
//! The same listener serves `/health` (liveness: the peer watcher is alive)
//! and `/ready` (readiness: alive AND the Node's `NetworkUnavailable`
//! condition isn't `True`). A LAN outage must only take the pod out of the
//! Service, never restart it, so it affects `/ready` alone.

mod expose;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use axum::{extract::State, http::StatusCode, routing::get, Router};
use axum_prometheus::metrics_exporter_prometheus::PrometheusHandle;
use axum_prometheus::PrometheusMetricLayer;

use crate::peer_watch::PeerCache;
use crate::wg::{counters, show};

// ── App-level metric names ─────────────────────────────────────────────────

pub const WATCH_EVENTS_TOTAL: &str = "wg_node_watch_events_total";
pub const SYNCCONF_ATTEMPTS_TOTAL: &str = "wg_node_syncconf_attempts_total";
pub const WG_QUICK_UP_ATTEMPTS_TOTAL: &str = "wg_node_wg_quick_up_attempts_total";
pub const ROUTE_RECONCILES_TOTAL: &str = "wg_node_route_reconciles_total";
pub const KERNEL_ROUTE_CHANGES_TOTAL: &str = "wg_node_kernel_route_changes_total";

// ── State threaded into the metrics router ────────────────────────────────

#[derive(Clone)]
pub struct MetricsState {
    pub handle: PrometheusHandle,
    pub interface: String,
    pub peer_cache: PeerCache,
    pub watcher_alive: Arc<AtomicBool>,
    pub network_unavailable: Arc<AtomicBool>,
    /// Whether `wg::counters::setup` succeeded at startup; if not, the packet
    /// counter block is never rendered.
    pub packet_counters: bool,
}

// ── Layer + state setup ────────────────────────────────────────────────────

pub fn install_layer() -> (PrometheusMetricLayer<'static>, PrometheusHandle) {
    // The recorder must exist before the descriptions are registered: with no
    // recorder installed, `describe_*!` calls go nowhere and /metrics has no
    // HELP lines.
    let pair = PrometheusMetricLayer::pair();
    describe();
    pair
}

fn describe() {
    metrics::describe_counter!(
        WATCH_EVENTS_TOTAL,
        "Peer Secret watch events received from the K8s API, by event kind."
    );
    metrics::describe_counter!(
        SYNCCONF_ATTEMPTS_TOTAL,
        "Invocations of `wg syncconf`, by outcome."
    );
    metrics::describe_counter!(
        WG_QUICK_UP_ATTEMPTS_TOTAL,
        "Invocations of `wg-quick up` at pod startup, by outcome."
    );
    metrics::describe_counter!(
        ROUTE_RECONCILES_TOTAL,
        "Kernel route reconciliation passes after a peer-set change."
    );
    metrics::describe_counter!(
        KERNEL_ROUTE_CHANGES_TOTAL,
        "Individual kernel route additions/removals applied during reconciliation."
    );
}

// ── Event-time helpers ─────────────────────────────────────────────────────

pub fn record_watch_event(kind: &'static str) {
    metrics::counter!(WATCH_EVENTS_TOTAL, "kind" => kind).increment(1);
}

pub fn record_syncconf_attempt(result: &'static str) {
    metrics::counter!(SYNCCONF_ATTEMPTS_TOTAL, "result" => result).increment(1);
}

pub fn record_wg_quick_up_attempt(result: &'static str) {
    metrics::counter!(WG_QUICK_UP_ATTEMPTS_TOTAL, "result" => result).increment(1);
}

pub fn record_route_reconcile() {
    metrics::counter!(ROUTE_RECONCILES_TOTAL).increment(1);
}

pub fn record_route_change(action: &'static str) {
    metrics::counter!(KERNEL_ROUTE_CHANGES_TOTAL, "action" => action).increment(1);
}

// ── HTTP routes ────────────────────────────────────────────────────────────

pub fn router(state: MetricsState) -> Router {
    Router::new()
        .route("/metrics", get(render_metrics))
        .route("/health", get(health))
        .route("/ready", get(ready))
        .with_state(state)
}

async fn health(State(state): State<MetricsState>) -> StatusCode {
    if state.watcher_alive.load(Ordering::SeqCst) {
        StatusCode::OK
    } else {
        // Watcher task ended (panic or unrecoverable error). Process is alive
        // but no longer reconciling peers — kubelet should restart us.
        StatusCode::SERVICE_UNAVAILABLE
    }
}

async fn ready(State(state): State<MetricsState>) -> StatusCode {
    if state.watcher_alive.load(Ordering::SeqCst)
        && !state.network_unavailable.load(Ordering::SeqCst)
    {
        StatusCode::OK
    } else {
        // Not reconciling peers, or the node has no outbound network: VPN
        // clients sent here would get a tunnel with no traffic. kube-proxy
        // drops the pod from the Service until this flips back.
        StatusCode::SERVICE_UNAVAILABLE
    }
}

async fn render_metrics(State(state): State<MetricsState>) -> String {
    let mut body = state.handle.render();

    let peers = show::dump_peers(&state.interface);
    if !peers.is_empty() {
        let cache = state.peer_cache.lock().await;
        let friendly = expose::friendly_name_index(&cache);
        body.push_str(&expose::render_kernel_block(
            &peers,
            &friendly,
            &state.interface,
        ));
    }

    if state.packet_counters {
        if let Some(counts) = counters::read() {
            body.push_str(&expose::render_packet_counts_block(
                &counts,
                &state.interface,
            ));
        }
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    // The recorder axum-prometheus installs is for its own version of the
    // `metrics` crate. If ours differs, our counters compile but go nowhere,
    // and /metrics silently loses every wg_node_* series. The only test that
    // installs the global recorder, so it can run once per process.
    #[tokio::test]
    async fn app_counters_reach_the_installed_recorder_with_help_text() {
        let (_layer, handle) = install_layer();
        record_watch_event("applied");
        record_syncconf_attempt("success");

        let out = handle.render();
        assert!(
            out.contains(r#"wg_node_watch_events_total{kind="applied"} 1"#),
            "{out}"
        );
        assert!(
            out.contains(r#"wg_node_syncconf_attempts_total{result="success"} 1"#),
            "{out}"
        );
        assert!(
            out.contains("# HELP wg_node_watch_events_total Peer Secret watch events"),
            "{out}"
        );
    }
}
