//! Watches this pod's own Node and tracks its `NetworkUnavailable` condition.
//!
//! While the condition is `True` the node can't carry traffic out, so the
//! pod reports not-ready (`/ready`) and kube-proxy stops sending VPN clients
//! to it. Same signal MetalLB's speaker uses to stop announcing from a node.
//!
//! Required, like MetalLB: `NODE_NAME` (downward API `spec.nodeName`) and
//! RBAC `get`/`list`/`watch` on `nodes`. The initial GET runs at startup so
//! a missing ClusterRole fails the pod with a clear error instead of
//! silently disabling the check.
//!
//! Pure event-driven via `kube_runtime::watcher`, scoped to one Node by a
//! field selector. On watch errors the last known state is kept, so an API
//! outage alone doesn't take the pod out of rotation.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use anyhow::Context;
use futures::StreamExt;
use k8s_openapi::api::core::v1::Node;
use kube::{
    runtime::{
        watcher::{self, Event},
        WatchStreamExt,
    },
    Api, Client,
};
use tracing::{info, warn};

const CONDITION: &str = "NetworkUnavailable";

/// Fetch the Node once, then spawn the watch loop. Returns
/// `network_unavailable`, kept up to date as events arrive; the /ready
/// handler reads it.
pub async fn spawn(client: Client, node_name: String) -> anyhow::Result<Arc<AtomicBool>> {
    let api: Api<Node> = Api::all(client);

    let node = api.get(&node_name).await.with_context(|| {
        format!("failed to read Node `{node_name}` (needs RBAC get/list/watch on nodes)")
    })?;
    let initial = is_network_unavailable(&node);
    info!(node = %node_name, network_unavailable = initial, "node watcher started");
    let network_unavailable = Arc::new(AtomicBool::new(initial));

    let config = watcher::Config::default().fields(&format!("metadata.name={node_name}"));

    tokio::spawn({
        let network_unavailable = network_unavailable.clone();
        async move {
            let mut stream = watcher::watcher(api, config).default_backoff().boxed();
            while let Some(event) = stream.next().await {
                let node = match event {
                    Ok(Event::Apply(node) | Event::InitApply(node)) => node,
                    // Our own Node going away means the pod is going too.
                    Ok(Event::Init | Event::InitDone | Event::Delete(_)) => continue,
                    Err(e) => {
                        // Keep the last known state; the stream re-LISTs
                        // with backoff.
                        warn!("node watcher: {}", e);
                        continue;
                    }
                };
                let now = is_network_unavailable(&node);
                if network_unavailable.swap(now, Ordering::SeqCst) != now {
                    info!(node = %node_name, network_unavailable = now, "NetworkUnavailable changed");
                }
            }
            warn!("node watcher stream ended");
        }
    });

    Ok(network_unavailable)
}

/// `true` only when the condition is present and `True`. Absent or
/// `False`/`Unknown` counts as available: most clusters never set it.
fn is_network_unavailable(node: &Node) -> bool {
    node.status
        .as_ref()
        .and_then(|s| s.conditions.as_ref())
        .and_then(|cs| cs.iter().find(|c| c.type_ == CONDITION))
        .is_some_and(|c| c.status == "True")
}

#[cfg(test)]
mod tests {
    use super::*;
    use k8s_openapi::api::core::v1::{NodeCondition, NodeStatus};

    fn node_with(conditions: Option<Vec<(&str, &str)>>) -> Node {
        Node {
            status: Some(NodeStatus {
                conditions: conditions.map(|cs| {
                    cs.into_iter()
                        .map(|(t, s)| NodeCondition {
                            type_: t.to_string(),
                            status: s.to_string(),
                            ..Default::default()
                        })
                        .collect()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn true_condition_is_unavailable() {
        let node = node_with(Some(vec![("Ready", "True"), (CONDITION, "True")]));
        assert!(is_network_unavailable(&node));
    }

    #[test]
    fn false_unknown_or_absent_is_available() {
        for status in ["False", "Unknown"] {
            assert!(!is_network_unavailable(&node_with(Some(vec![(
                CONDITION, status
            )]))));
        }
        assert!(!is_network_unavailable(&node_with(Some(vec![(
            "Ready", "True"
        )]))));
        assert!(!is_network_unavailable(&node_with(None)));
        assert!(!is_network_unavailable(&Node::default()));
    }
}
