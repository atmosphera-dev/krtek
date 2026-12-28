//! The environment variables that move a folder or the socket. Not those of the Mullvad VPN app: what
//! is set for that must not move Krtek's.

pub const RESOURCE_DIR: &str = "KRTEK_RESOURCE_DIR";
pub const SETTINGS_DIR: &str = "KRTEK_SETTINGS_DIR";
pub const CACHE_DIR: &str = "KRTEK_CACHE_DIR";
pub const LOG_DIR: &str = "KRTEK_LOG_DIR";
pub const RPC_SOCKET_PATH: &str = "KRTEK_RPC_SOCKET_PATH";

#[cfg(test)]
mod tests {
    use super::*;

    /// They could come back with a merge from upstream.
    #[test]
    fn variables_of_mullvad_vpn_are_not_read() {
        for name in [
            RESOURCE_DIR,
            SETTINGS_DIR,
            CACHE_DIR,
            LOG_DIR,
            RPC_SOCKET_PATH,
        ] {
            assert!(name.starts_with("KRTEK_"), "{name}");
        }
    }
}
