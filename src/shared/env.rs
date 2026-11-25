//! Typed env-var loaders with empty + format validation. Used by
//! `Config::from_env()` so a malformed env var produces a clean
//! CrashLoopBackOff with a one-line "X must be …, got `…`" message rather
//! than a silently-degraded pod that runs but never functions.

use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use ipnetwork::Ipv4Network;

/// Reads `name` from the env. Errors if absent or whitespace-only.
pub fn require_env(name: &str) -> Result<String> {
    let v = std::env::var(name).with_context(|| format!("{name} not set"))?;
    if v.trim().is_empty() {
        bail!("{name} is empty");
    }
    Ok(v)
}

/// Parses as `u16` and rejects port 0 (binding to 0 means kernel-assigned,
/// which never matches the operator's intent for a fixed listener).
pub fn require_port_env(name: &str) -> Result<u16> {
    let raw = require_env(name)?;
    let port: u16 = raw
        .parse()
        .with_context(|| format!("{name} must be a u16 (got `{raw}`)"))?;
    if port == 0 {
        bail!("{name} must be between 1 and 65535");
    }
    Ok(port)
}

/// Validates the value is a parseable IPv4 CIDR (e.g. `10.200.0.0/22`) and
/// returns the original string. Callers that need the parsed form re-parse
/// — the startup-time check exists so we crash with a clear error rather
/// than during IP allocation.
pub fn require_cidr_env(name: &str) -> Result<String> {
    let raw = require_env(name)?;
    raw.parse::<Ipv4Network>().with_context(|| {
        format!("{name} must be a valid IPv4 CIDR (e.g. 10.200.0.0/22), got `{raw}`")
    })?;
    Ok(raw)
}

/// Reads an env var holding a base64-encoded 32-byte key, trims whitespace,
/// and validates that it decodes to exactly 32 bytes. Returns the trimmed
/// base64 string suitable for storing in a `Config`.
///
/// `hint` is appended to error messages to point at the right generation
/// command (e.g. `"openssl rand -base64 32"`, `"wg genkey"`).
pub fn require_base64_32byte_env(name: &str, hint: &str) -> Result<String> {
    let raw = require_env(name)?;
    let trimmed = raw.trim().to_string();
    let decoded = BASE64
        .decode(&trimmed)
        .map_err(|e| anyhow!("{name} must be base64-encoded (try: {hint}): {e}"))?;
    if decoded.len() != 32 {
        bail!(
            "{name} must decode to 32 bytes, got {} (try: {hint})",
            decoded.len()
        );
    }
    Ok(trimmed)
}
