//! Wrappers around the `wg` and `wg-quick` binaries.

use std::process::Command;

use anyhow::{Context, Result};
use tracing::info;

/// Runs `wg syncconf <interface> <config_file>`.
/// The config file must contain only wg-native fields (no wg-quick extensions).
pub fn run_syncconf(interface: &str, config_file: &str) -> Result<()> {
    run_logged(
        "wg syncconf",
        interface,
        "wg",
        &["syncconf", interface, config_file],
    )
}

/// Runs `wg-quick up <config_file>` to bring up the WireGuard interface.
/// The config file must include wg-quick extensions (Address, PostUp, etc.).
pub fn wg_quick_up(interface: &str, config_file: &str) -> Result<()> {
    run_logged("wg-quick up", interface, "wg-quick", &["up", config_file])
}

/// Runs `wg-quick down <config_file>`: deletes the interface and runs the
/// config's PostDown, which removes the rules PostUp added.
pub fn wg_quick_down(interface: &str, config_file: &str) -> Result<()> {
    run_logged(
        "wg-quick down",
        interface,
        "wg-quick",
        &["down", config_file],
    )
}

/// Whether the interface exists in this network namespace.
pub fn interface_exists(interface: &str) -> bool {
    std::path::Path::new("/sys/class/net")
        .join(interface)
        .exists()
}

fn run_logged(label: &str, interface: &str, bin: &str, args: &[&str]) -> Result<()> {
    let output = Command::new(bin)
        .args(args)
        .output()
        .with_context(|| format!("failed to execute {label}"))?;

    if output.status.success() {
        info!(interface = %interface, "{label} completed");
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("{label} failed: {}", stderr.trim());
    }
}
