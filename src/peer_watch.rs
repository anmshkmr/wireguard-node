//! Watches per-device peer Secrets in the pod's namespace and emits cache
//! snapshots whenever the set changes.
//!
//! Convention (whatever creates the Secrets must follow it):
//!
//!   metadata.name        : wg-peer-<device-uuid>
//!   metadata.labels      : { app: wireguard, kind: peer }
//!                          (+ wireguard-node.io/state: disabled to revoke)
//!   metadata.annotations : { wireguard-node.io/{public-key,allowed-ips,name} }
//!   data                 : { psk }
//!
//! Pure event-driven via `kube_runtime::watcher`. No timer-based polling:
//! steady state is "wait on the watch stream"; recovery from disconnects is
//! handled internally by kube-rs via re-LIST and surfaces here as an
//! `Init` … `InitDone` sequence, which the consumer treats as a full re-apply.

use std::collections::BTreeMap;
use std::str::from_utf8;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use anyhow::Context;
use futures::StreamExt;
use k8s_openapi::api::core::v1::Secret;
use kube::{
    runtime::watcher::{self, Event},
    Api, Client,
};
use tokio::sync::{mpsc, Mutex};
use tracing::{info, warn};

use crate::metrics;
use crate::shared::wireguard::conf::WgPeer;

const ANNOTATION_PUBLIC_KEY: &str = "wireguard-node.io/public-key";
const ANNOTATION_ALLOWED_IPS: &str = "wireguard-node.io/allowed-ips";
const ANNOTATION_NAME: &str = "wireguard-node.io/name";
const SECRET_NAME_PREFIX: &str = "wg-peer-";

pub type PeerCache = Arc<Mutex<BTreeMap<String, WgPeer>>>;

/// Spawn the watch loop. Returns:
/// - `cache`: shared in-memory peer cache, keyed by device UUID, kept up to
///   date as events arrive.
/// - `events`: receiver that fires once per change (`Apply`, `Delete`, or
///   the end of a full LIST at start or after a reconnect). The
///   consumer treats every signal as "rebuild peer list from cache and apply."
/// - `watcher_alive`: set to `false` if the watcher task ever exits (panic or
///   unrecoverable error). The /health handler reads this; kubelet restarts
///   the pod if it goes false.
pub fn spawn(
    client: Client,
    namespace: String,
) -> anyhow::Result<(PeerCache, mpsc::Receiver<()>, Arc<AtomicBool>)> {
    let cache: PeerCache = Arc::new(Mutex::new(BTreeMap::new()));
    let (tx, rx) = mpsc::channel::<()>(8);
    let watcher_alive = Arc::new(AtomicBool::new(true));

    let api: Api<Secret> = Api::namespaced(client, &namespace);
    // Label selector excludes peers the producer has marked disabled
    // (`wireguard-node.io/state=disabled`). The API server filters these out
    // of watch events entirely, so the cache never sees a disabled peer —
    // transition to disabled surfaces as `Deleted`, transition back as
    // `Applied`. No client-side filtering needed.
    let config = watcher::Config::default()
        .labels("app=wireguard,kind=peer,wireguard-node.io/state!=disabled");

    tokio::spawn({
        let cache = cache.clone();
        let watcher_alive = watcher_alive.clone();
        async move {
            let mut stream = watcher::watcher(api, config).boxed();
            info!(namespace = %namespace, "peer watcher started");
            // A (re-)LIST arrives as Init, one InitApply per object, then
            // InitDone. Collect it here and swap it in whole at InitDone, so
            // the cache is never a half-listed peer set.
            let mut relist: BTreeMap<String, WgPeer> = BTreeMap::new();
            while let Some(event) = stream.next().await {
                match event {
                    Ok(Event::Apply(secret)) => {
                        metrics::record_watch_event("applied");
                        if let Some((id, peer)) = build_peer(&secret) {
                            cache.lock().await.insert(id, peer);
                            let _ = tx.try_send(());
                        }
                    }
                    Ok(Event::Delete(secret)) => {
                        metrics::record_watch_event("deleted");
                        if let Some(id) = device_id(&secret) {
                            cache.lock().await.remove(&id);
                            let _ = tx.try_send(());
                        }
                    }
                    Ok(Event::Init) => relist.clear(),
                    Ok(Event::InitApply(secret)) => {
                        if let Some((id, peer)) = build_peer(&secret) {
                            relist.insert(id, peer);
                        }
                    }
                    Ok(Event::InitDone) => {
                        metrics::record_watch_event("restarted");
                        *cache.lock().await = std::mem::take(&mut relist);
                        let _ = tx.try_send(());
                    }
                    Err(e) => {
                        // kube-rs watcher recovers from 410 Gone / disconnects
                        // by re-LISTing internally; transient errors here are
                        // logged but not fatal.
                        metrics::record_watch_event("error");
                        warn!("peer watcher: {}", e);
                    }
                }
            }
            warn!("peer watcher stream ended");
            watcher_alive.store(false, Ordering::SeqCst);
        }
    });

    Ok((cache, rx, watcher_alive))
}

fn device_id(secret: &Secret) -> Option<String> {
    secret
        .metadata
        .name
        .as_deref()
        .and_then(|n| n.strip_prefix(SECRET_NAME_PREFIX))
        .map(|s| s.to_string())
}

fn build_peer(secret: &Secret) -> Option<(String, WgPeer)> {
    let id = device_id(secret)?;

    let annotations = secret.metadata.annotations.as_ref();
    let public_key = annotations
        .and_then(|a| a.get(ANNOTATION_PUBLIC_KEY))?
        .clone();
    let allowed_ips = annotations
        .and_then(|a| a.get(ANNOTATION_ALLOWED_IPS))?
        .clone();
    let friendly_name = annotations.and_then(|a| a.get(ANNOTATION_NAME)).cloned();

    let psk = secret
        .data
        .as_ref()
        .and_then(|d| d.get("psk"))
        .and_then(|b| from_utf8(&b.0).ok())
        .map(|s| s.to_string());

    if public_key.is_empty() || allowed_ips.is_empty() {
        warn!(
            secret = ?secret.metadata.name,
            "skipping peer Secret missing required annotations"
        );
        return None;
    }

    Some((
        id,
        WgPeer {
            public_key,
            preshared_key: psk,
            allowed_ips,
            friendly_name,
        },
    ))
}

/// Build a stable, sorted peer list from the cache (sort by allowed_ips so
/// rendered output is deterministic across reconciles).
pub async fn snapshot(cache: &PeerCache) -> Vec<WgPeer> {
    let guard = cache.lock().await;
    let mut peers: Vec<WgPeer> = guard.values().cloned().collect();
    peers.sort_by(|a, b| a.allowed_ips.cmp(&b.allowed_ips));
    peers
}

/// Fail-fast helper for callers that want the initial full LIST before
/// they bring the WireGuard interface up.
pub async fn await_first(rx: &mut mpsc::Receiver<()>) -> anyhow::Result<()> {
    rx.recv()
        .await
        .context("peer watcher channel closed before first event")
}

#[cfg(test)]
mod tests {
    use super::*;
    use k8s_openapi::api::core::v1::Secret;
    use k8s_openapi::ByteString;
    use kube::api::ObjectMeta;

    fn secret(
        name: Option<&str>,
        public_key: Option<&str>,
        allowed_ips: Option<&str>,
        friendly_name: Option<&str>,
        psk: Option<&[u8]>,
    ) -> Secret {
        let mut annotations = BTreeMap::new();
        if let Some(v) = public_key {
            annotations.insert(ANNOTATION_PUBLIC_KEY.to_string(), v.to_string());
        }
        if let Some(v) = allowed_ips {
            annotations.insert(ANNOTATION_ALLOWED_IPS.to_string(), v.to_string());
        }
        if let Some(v) = friendly_name {
            annotations.insert(ANNOTATION_NAME.to_string(), v.to_string());
        }

        let data = psk.map(|bytes| {
            let mut d = BTreeMap::new();
            d.insert("psk".to_string(), ByteString(bytes.to_vec()));
            d
        });

        Secret {
            metadata: ObjectMeta {
                name: name.map(String::from),
                annotations: if annotations.is_empty() {
                    None
                } else {
                    Some(annotations)
                },
                ..Default::default()
            },
            data,
            type_: Some("Opaque".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn happy_path_builds_complete_peer() {
        let s = secret(
            Some("wg-peer-abc-123"),
            Some("PUB"),
            Some("10.200.0.5/32"),
            Some("alice-laptop"),
            Some(b"PSK"),
        );
        let (id, peer) = build_peer(&s).expect("should parse");
        assert_eq!(id, "abc-123");
        assert_eq!(peer.public_key, "PUB");
        assert_eq!(peer.allowed_ips, "10.200.0.5/32");
        assert_eq!(peer.friendly_name.as_deref(), Some("alice-laptop"));
        assert_eq!(peer.preshared_key.as_deref(), Some("PSK"));
    }

    #[test]
    fn missing_public_key_annotation_is_skipped() {
        let s = secret(
            Some("wg-peer-abc"),
            None,
            Some("10.200.0.5/32"),
            Some("alice"),
            Some(b"PSK"),
        );
        assert!(build_peer(&s).is_none());
    }

    #[test]
    fn missing_allowed_ips_annotation_is_skipped() {
        let s = secret(
            Some("wg-peer-abc"),
            Some("PUB"),
            None,
            Some("alice"),
            Some(b"PSK"),
        );
        assert!(build_peer(&s).is_none());
    }

    #[test]
    fn name_without_prefix_is_skipped() {
        let s = secret(
            Some("some-other-secret"),
            Some("PUB"),
            Some("10.200.0.5/32"),
            Some("alice"),
            Some(b"PSK"),
        );
        assert!(build_peer(&s).is_none());
    }

    #[test]
    fn missing_friendly_name_yields_none() {
        let s = secret(
            Some("wg-peer-abc"),
            Some("PUB"),
            Some("10.200.0.5/32"),
            None,
            Some(b"PSK"),
        );
        let (_, peer) = build_peer(&s).expect("should parse");
        assert_eq!(peer.friendly_name, None);
    }

    #[test]
    fn missing_psk_data_yields_none_psk() {
        let s = secret(
            Some("wg-peer-abc"),
            Some("PUB"),
            Some("10.200.0.5/32"),
            Some("alice"),
            None,
        );
        let (_, peer) = build_peer(&s).expect("should parse");
        assert_eq!(peer.preshared_key, None);
    }

    #[test]
    fn device_id_strips_prefix() {
        let s = secret(Some("wg-peer-550e8400"), None, None, None, None);
        assert_eq!(device_id(&s).as_deref(), Some("550e8400"));
    }
}
