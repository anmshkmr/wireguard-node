//! Small helpers shared across the binary: env-var validation, the HTTP
//! listener, the kube client, logging setup, and wg-native config rendering.

pub mod env;
pub mod http;
pub mod kube;
pub mod logging;
pub mod wireguard;
