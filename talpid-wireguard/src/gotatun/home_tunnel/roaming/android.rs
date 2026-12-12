use std::{io, net::IpAddr, os::fd::AsRawFd};

use socket2::Socket;
use talpid_tunnel::tun_provider::local_network::LocalNetworkPlatform;

use super::Platform;

impl Platform for LocalNetworkPlatform {
    fn resolve(&self, token: i64, host: &str) -> io::Result<IpAddr> {
        self.resolve_home_endpoint(token, host)
            .ok()
            .flatten()
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    fn protect_and_bind(&self, token: i64, socket: &Socket) -> io::Result<()> {
        self.prepare_home_socket(socket.as_raw_fd(), token)
            .map_err(|_| io::ErrorKind::PermissionDenied.into())
    }
}
