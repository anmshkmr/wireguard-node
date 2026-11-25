use anyhow::Context;
use tracing::info;

/// Bind a TCP listener and serve an axum `Router`.
pub async fn serve(app: axum::Router, bind_addr: &str) -> anyhow::Result<()> {
    info!(addr = %bind_addr, "listening");

    let listener = tokio::net::TcpListener::bind(bind_addr)
        .await
        .context("failed to bind")?;

    axum::serve(listener, app).await?;
    Ok(())
}
