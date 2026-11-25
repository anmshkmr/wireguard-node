//! Shared Kubernetes client construction.
//!
//! Single point so the error surface mentions both in-cluster (SA token) and
//! out-of-cluster (kubeconfig) paths — operators reading a CrashLoopBackOff
//! log don't have to guess which mode failed.

use anyhow::{Context, Result};

pub async fn default_client() -> Result<kube::Client> {
    kube::Client::try_default()
        .await
        .context("failed to create Kubernetes client (in-cluster: ServiceAccount token mount; out-of-cluster: KUBECONFIG)")
}
