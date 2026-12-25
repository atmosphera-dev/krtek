use super::{CaptureConfig, CaptureHandover, FrontendPlatform};
use crate::tun_provider::{AppliedTun, ConfigurationError};
use crate::tun_provider::{
    VpnServiceConfig,
    local_network::{FrontendHandoverConfig, LocalNetworkPlatform},
};
use std::{io, sync::Arc};
use talpid_types::capture_network::{
    CaptureExpectation, CaptureNetworkFeed, CapturePrefix, SetUpBlock,
};

impl FrontendPlatform for LocalNetworkPlatform {
    fn supports_managed_home_dns(&self) -> bool {
        // Android 9 does not attest the capture MTU or expose the live OS
        // lockdown gate needed by Partial system DNS.
        self.capture_api_level().is_ok_and(|api| api >= 29)
    }

    fn set_capture_service_lifetime(&self, wanted: bool) -> io::Result<()> {
        self.set_capture_lifetime(wanted)
            .map_err(|error| io::Error::other(ConfigurationError::from(error)))
    }

    fn system_dns(&self) -> Option<super::SystemDnsSnapshot> {
        match self.system_dns_snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                log::warn!("System DNS snapshot JNI failure: {error:?}");
                None
            }
        }
    }
    fn system_dns_current(&self, token: i64) -> bool {
        self.system_dns_call(token, None).unwrap_or(false)
    }
    fn system_dns_failure_token(&self) -> i64 {
        self.system_dns_failure().unwrap_or(0)
    }
    fn prepare_system_dns(&self, fd: i32, token: i64) -> io::Result<()> {
        match self.system_dns_call(token, Some(fd)) {
            Ok(true) => Ok(()),
            _ => Err(io::ErrorKind::PermissionDenied.into()),
        }
    }
    fn open(&self, generation: i64, config: &CaptureConfig) -> io::Result<AppliedTun> {
        match config {
            CaptureConfig::Partial(config, _) => self.open_frontend(generation, config),
            full => self.open_secured_frontend(
                generation,
                full.secured_config().expect("full capture profile").clone(),
            ),
        }
        .map_err(|error| io::Error::other(ConfigurationError::from(error)))
    }

    fn capture_feed(&self) -> Arc<CaptureNetworkFeed> {
        self.capture_network()
    }

    fn set_ranges_waiting(&self, waiting: bool) {
        if let Err(error) = self.report_ranges_waiting(waiting) {
            log::warn!("Android may stop the app while ranges are waiting: {error}");
        }
    }

    fn set_up_block(&self) -> Option<SetUpBlock> {
        self.capture_set_up_block().unwrap_or_else(|error| {
            log::warn!("Cannot tell what blocks the interface: {error}");
            None
        })
    }

    fn handover(
        &self,
        predecessor: i64,
        generation: i64,
        config: &CaptureConfig,
    ) -> CaptureHandover {
        let config = match config {
            CaptureConfig::Partial(config, _) => FrontendHandoverConfig::Partial(config),
            full => FrontendHandoverConfig::Secured(
                full.secured_config().expect("full capture profile").clone(),
            ),
        };
        let result = self.handover_frontend(predecessor, generation, config);
        CaptureHandover {
            descriptor: result
                .descriptor
                .map_err(|error| io::Error::other(ConfigurationError::from(error))),
            predecessor_retained: result.predecessor_retained,
        }
    }

    fn expectation(
        &self,
        config: &CaptureConfig,
        interface: String,
    ) -> io::Result<CaptureExpectation> {
        // SAFETY: geteuid is a read-only libc query with no pointer arguments.
        let uid = unsafe { nix::libc::geteuid() } as i32;
        let expected = match config.secured_config() {
            None => None,
            Some(config) => {
                // Exactly the same projection as open_secured_frontend, including
                // LAN subtraction, gateway/SOCKS exceptions and DNS filtering.
                let config = VpnServiceConfig::new(config.clone());
                let routes = config
                    .routes
                    .into_iter()
                    .map(|route| CapturePrefix {
                        address: route.address,
                        prefix_length: route.prefix_length,
                    })
                    .collect::<Vec<_>>();
                CaptureExpectation::requested(
                    interface,
                    uid,
                    self.capture_api_level().map_err(io::Error::other)?,
                    &config.addresses,
                    &routes,
                    &config.dns_servers,
                    config.mtu,
                )
            }
        };
        expected.ok_or_else(|| io::Error::other("Invalid capture projection"))
    }

    fn bind(&self, generation: i64, interface: &str) -> io::Result<bool> {
        self.bind_frontend(generation, interface)
            .map_err(io::Error::other)
    }

    fn watch_loss(&self, generation: i64, interface: &str) {
        if let Err(error) = self.bind_frontend(generation, interface) {
            log::warn!("Loss of interface {interface} cannot be observed: {error}");
        }
    }

    fn closed(&self, generation: i64) -> io::Result<()> {
        self.finish_frontend(generation).map_err(io::Error::other)
    }
}
