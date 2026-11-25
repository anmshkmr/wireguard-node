mod config;
mod metrics;
mod node_watch;
mod peer_watch;
mod reconciler;
mod shared;
mod wg;

use tokio::signal::unix::{signal, SignalKind};
use tokio::sync::mpsc;
use tracing::{error, info, warn};

use crate::config::Config;
use crate::reconciler::Reconciler;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    crate::shared::logging::init_tracing();

    // As PID 1 in a container the kernel ignores SIGTERM unless we handle it,
    // so without this the kubelet waits out the whole grace period (30s) and
    // then SIGKILLs. Nothing needs cleaning up: wg0 and its NAT rules live in
    // the pod's network namespace and go away with it.
    let mut sigterm = signal(SignalKind::terminate())?;
    tokio::select! {
        result = run() => result,
        _ = sigterm.recv() => {
            info!("SIGTERM received; exiting");
            Ok(())
        }
        _ = tokio::signal::ctrl_c() => {
            info!("SIGINT received; exiting");
            Ok(())
        }
    }
}

async fn run() -> anyhow::Result<()> {
    let config = Config::from_env()?;

    // Install the metrics layer before anything else so any early counter
    // calls have a recorder to write to.
    let (_prom_layer, prom_handle) = metrics::install_layer();

    let kube_client = crate::shared::kube::default_client().await?;

    // In-cluster, this resolves to the pod's own namespace via the SA token
    // mount; with a kubeconfig, it's the current-context namespace (or "default").
    let namespace = kube_client.default_namespace().to_string();

    info!(
        interface = %config::WG_INTERFACE,
        namespace = %namespace,
        "wireguard starting"
    );

    // Fails startup if the Node can't be read (missing NODE_NAME or RBAC),
    // like MetalLB's speaker: the readiness signal depends on it.
    let network_unavailable =
        node_watch::spawn(kube_client.clone(), config.node_name.clone()).await?;

    let (cache, mut events, watcher_alive) = peer_watch::spawn(kube_client, namespace)?;

    // Count-only iptables rules on the listen port (rejected handshakes, junk).
    // Optional: if iptables can't set them up, log once and run without them.
    let port = config.wg_listen_port;
    let packet_counters = match tokio::task::spawn_blocking(move || wg::counters::setup(port)).await
    {
        Ok(Ok(())) => true,
        Ok(Err(e)) => {
            warn!("WireGuard packet counters disabled: {e:#}");
            false
        }
        Err(e) => {
            warn!("WireGuard packet counter setup panicked: {e}");
            false
        }
    };

    // Spawn the metrics + health listener. Lives for the lifetime of the
    // process; if it errors, the binary exits.
    let metrics_state = metrics::MetricsState {
        handle: prom_handle,
        interface: config::WG_INTERFACE.to_string(),
        peer_cache: cache.clone(),
        watcher_alive: watcher_alive.clone(),
        network_unavailable,
        packet_counters,
    };
    let metrics_app = metrics::router(metrics_state);
    let metrics_bind_addr = format!("0.0.0.0:{}", config::METRICS_PORT);
    tokio::spawn(async move {
        if let Err(e) = crate::shared::http::serve(metrics_app, &metrics_bind_addr).await {
            error!("metrics listener exited: {e}");
        }
    });

    // Wait for the first event (the watcher signals once the initial
    // LIST is in) before bringing the interface up, so the kernel state
    // matches the desired peer list from the start.
    peer_watch::await_first(&mut events).await?;

    let mut reconciler = Reconciler::new(config);
    reconciler
        .initial_bringup(peer_watch::snapshot(&cache).await)
        .await;

    while let Some(()) = drain_signals(&mut events).await {
        let peers = peer_watch::snapshot(&cache).await;
        reconciler.tick(peers).await;
    }

    warn!("peer watch event channel closed; exiting");
    Ok(())
}

/// Coalesce bursts of events into a single reconcile: the channel uses
/// `try_send`, so multiple Applied/Deleted events that arrive faster than we
/// can process them all wake up exactly one reconcile cycle. We then drain
/// any extras with `try_recv` so we don't reconcile N times when the cache
/// state hasn't changed between the first and last drained signal.
async fn drain_signals(rx: &mut mpsc::Receiver<()>) -> Option<()> {
    rx.recv().await?;
    while rx.try_recv().is_ok() {}
    Some(())
}
