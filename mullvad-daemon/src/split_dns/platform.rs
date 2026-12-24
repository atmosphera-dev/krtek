//! DNS dispatch owned by the managed capture frontend.
use super::{home_io, transport};

#[path = "capture.rs"]
pub(crate) mod capture;
#[path = "dot.rs"]
mod dot;
#[path = "home_path.rs"]
pub(crate) mod home_path;
#[path = "local_path.rs"]
mod local_path;
#[path = "managed.rs"]
mod managed;
#[path = "response.rs"]
mod response;
#[path = "system.rs"]
mod system;
#[path = "tcp.rs"]
mod tcp;
#[path = "tcp_egress.rs"]
mod tcp_egress;
#[path = "tcp_io.rs"]
mod tcp_io;
#[path = "udp.rs"]
mod udp;
#[path = "udp_work.rs"]
mod udp_work;

#[cfg(test)]
use super::fixture;
#[cfg(test)]
#[path = "../../../test/split-dns-server/src/server.rs"]
mod fixture_server;

/// The production selector retains the existing direct path owner. The Home
/// carrier is owned separately by the committed-policy worker.
pub(crate) fn local_home_path(
    authority: std::sync::Arc<crate::local_delivery::DeliveryAuthority>,
    buffers: std::sync::Arc<dyn talpid_types::relay_flow::RelayBufferAllocator>,
    #[cfg(target_os = "android")] home: std::sync::Arc<crate::local_network::home::HomePolicy>,
) -> std::sync::Arc<dyn home_path::HomeDnsPath> {
    let path = local_path::LocalHomeDnsPath::new(authority, buffers);
    #[cfg(target_os = "android")]
    let path = path.with_tunnel(home);
    std::sync::Arc::new(path)
}
