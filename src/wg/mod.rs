//! WireGuard data-plane operations: rendering wg-quick config, invoking the
//! `wg`/`wg-quick` binaries, and reconciling kernel routes against the desired
//! peer set.

mod cidr;
mod cmd;
mod conf;
pub mod counters;
mod routes;
pub mod show;

pub use cidr::parse_allowed_ips;
pub use cmd::{interface_exists, run_syncconf, wg_quick_down, wg_quick_up};
pub use conf::wrap_wg_quick;
pub use routes::reconcile_routes;
