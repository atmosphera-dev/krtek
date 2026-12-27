//! Production managed entry, also compiled against the platform boundary in Linux tests.
use super::*;
use crate::split_dns::platform::{capture::CaptureDns, home_path::HomeDnsPath, local_home_path};
use talpid_lan_forwarder::Forwarder;
use talpid_tunnel::android_frontend::{
    FrontendOwner, FrontendPlatform, FrontendState, LocalReceiver,
};

/// What Local traffic leaves free for name lookups, which share its storage. Enough for six of the
/// largest at once, however many devices the apps talk to.
const DNS_SHARE: usize = 2 * 1024 * 1024;

pub struct PlatformFactory(
    pub Arc<dyn FrontendPlatform>,
    #[cfg(target_os = "android")] pub(crate) Arc<crate::local_network::home::HomePolicy>,
);
pub struct PlatformOwner {
    owner: FrontendOwner,
    authority: Arc<DeliveryAuthority>,
    receiver: watch::Receiver<FrontendState>,
    open: bool,
    home: Arc<dyn HomeDnsPath>,
}
impl FrontendFactory for PlatformFactory {
    type Owner = PlatformOwner;
    fn supported(&self) -> bool {
        true
    }
    fn supports_managed_home_dns(&self) -> bool {
        self.0.supports_managed_home_dns()
    }
    fn set_capture_service_lifetime(&self, wanted: bool) -> io::Result<()> {
        self.0.set_capture_service_lifetime(wanted)
    }
    fn partial_dns(&self) -> Vec<IpAddr> {
        self.0
            .system_dns()
            .map_or_else(Vec::new, |snapshot| snapshot.dns_servers)
    }
    fn partial_lockdown(&self) -> bool {
        self.0.capture_feed().lockdown()
    }
    fn platform_changes(&self) -> Option<watch::Receiver<bool>> {
        Some(self.0.capture_feed().lockdown_changes())
    }
    fn set_ranges_waiting(&self, waiting: bool) {
        self.0.set_ranges_waiting(waiting);
    }
    fn set_up_block(&self) -> Option<SetUpBlock> {
        self.0.set_up_block()
    }
    fn set_up_changes(&self) -> Option<watch::Receiver<SetUpChanges>> {
        Some(self.0.capture_feed().set_up_changes())
    }
    fn start(
        &self,
        config: DeliveryConfig,
        authority: Arc<DeliveryAuthority>,
        buffers: Arc<dyn RelayBufferAllocator>,
        broker: AttachmentBroker,
    ) -> io::Result<PlatformOwner> {
        let updates = authority.subscribe();
        let classifier = authority.clone();
        let receiver_authority = authority.clone();
        let home = local_home_path(
            authority.clone(),
            buffers.clone(),
            #[cfg(target_os = "android")]
            self.1.clone(),
        );
        let dns = CaptureDns::new(authority.clone(), buffers.clone(), home.clone())
            .with_system(self.0.clone())
            .with_broker(broker.clone());
        let forwarder = LocalReceiver::new(move |mtu| {
            log::debug!("local-receiver-start capture_mtu={mtu}");
            Forwarder::with_mtu(receiver_authority.clone(), buffers.clone(), mtu)
                .map(|forwarder| forwarder.leaving_free(DNS_SHARE))
        })
        .with_dns(dns);
        let owner = FrontendOwner::start(
            self.0.clone(),
            config.into_frontend(classifier)?,
            forwarder,
            updates,
            broker,
        )?;
        let receiver = owner.state();
        Ok(PlatformOwner {
            owner,
            authority,
            receiver,
            open: true,
            home,
        })
    }
}
impl DeliveryOwner for PlatformOwner {
    #[cfg(target_os = "android")]
    fn home_dns_path(&self) -> Arc<dyn HomeDnsPath> {
        self.home.clone()
    }

    fn handover(&mut self, config: DeliveryConfig) -> io::Result<()> {
        self.owner
            .handover(config.into_frontend(self.authority.clone())?)
    }
    fn retry_handover_release(&mut self) -> io::Result<()> {
        self.owner.retry_handover_release()
    }
    async fn ready(&mut self) -> io::Result<()> {
        self.owner.ready().await
    }
    async fn stop(&mut self) -> io::Result<()> {
        self.owner.stop().await?;
        // Keep and retry the SAME joined Home close after a failed actor join.
        self.home.close().await
    }
    fn retry_release(&mut self) -> io::Result<()> {
        self.owner.retry_release()
    }
    fn state(&self) -> OwnerState {
        match *self.receiver.borrow() {
            FrontendState::Running => OwnerState::Running,
            FrontendState::Stopped => OwnerState::Stopped,
            FrontendState::Failed => OwnerState::Failed,
        }
    }
    fn release_failed(&self) -> bool {
        self.owner.release_failed()
    }
    async fn changed(&mut self) {
        if self.open {
            self.open = self.receiver.changed().await.is_ok();
        } else {
            std::future::pending().await
        }
    }
}
