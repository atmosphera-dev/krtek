use super::{CaptureConfig, CaptureFormat, FrontendPlatform, fd_name};
use crate::packet_attachment::{AttachmentError, CaptureEpochChange, CaptureLease};
use ipnetwork::IpNetwork;
use std::{
    io,
    os::fd::BorrowedFd,
    sync::{Arc, Mutex},
    time::Duration,
};
use talpid_types::{
    capture_network::{CaptureNetworkFeed, CaptureNetworkState, CaptureRoute, CaptureWatch},
    relay_flow::{RelaySink, RelaySources},
};
use tokio::sync::{oneshot, watch};

pub(super) const OBSERVATION_TIMEOUT: Duration = Duration::from_secs(2);

pub(super) fn failure(error: impl std::error::Error + Send + Sync + 'static) -> io::Error {
    io::Error::other(error)
}

/// Epoch-only observation. The owner retains the logical lease across drops of
/// these records; an old observer can invalidate only its own feed generation.
pub(super) struct Observation {
    pub cause: Option<crate::tun_provider::ConfigurationError>,
    pub generation: i64,
    feed: Option<Arc<CaptureNetworkFeed>>,
    // An interface without a feed is ready by itself. Only its loss is reported.
    watched: Option<(Arc<CaptureNetworkFeed>, watch::Receiver<CaptureWatch>)>,
    pub updates: Option<watch::Receiver<CaptureNetworkState>>,
    pub lease: Arc<CaptureLease>,
    pub sources: RelaySources,
    pub dns_servers: Vec<std::net::IpAddr>,
    mtu: u16,
    requested_routes: Vec<CaptureRoute>,
    lifecycle: Mutex<Option<(i64, String, String)>>,
    format: Option<CaptureFormat>,
    interface: String,
    sink: Mutex<Option<RelaySink>>,
}

impl Observation {
    pub fn begin(
        platform: &dyn FrontendPlatform,
        config: &CaptureConfig,
        lease: Arc<CaptureLease>,
        predecessor: Option<&Observation>,
        change: Option<&CaptureEpochChange>,
    ) -> io::Result<Self> {
        let generation = i64::try_from(
            change.map_or_else(|| lease.generation(), CaptureEpochChange::generation),
        )
        .map_err(io::Error::other)?;
        let managed = config.secured_config().is_some();
        let feed = managed.then(|| platform.capture_feed());
        let updates = match predecessor.and_then(|old| old.feed.as_ref().map(|feed| (old, feed))) {
            Some((old, feed)) => feed
                .begin_handover(old.generation, managed.then_some(generation))
                .ok_or_else(|| {
                    io::Error::other(
                        crate::tun_provider::ConfigurationError::ObservationUnavailable,
                    )
                })?,
            None => match &feed {
                Some(feed) => Some(feed.begin(generation).ok_or_else(|| {
                    io::Error::other(
                        crate::tun_provider::ConfigurationError::ObservationUnavailable,
                    )
                })?),
                None => None,
            },
        };
        let watched = match &feed {
            Some(_) => None,
            None => {
                let feed = platform.capture_feed();
                feed.watch_loss(generation).map(|updates| (feed, updates))
            }
        };
        Ok(Self {
            cause: None,
            generation,
            feed,
            watched,
            updates,
            lease,
            sources: config.sources(),
            dns_servers: match config {
                CaptureConfig::Partial(config, _) => config.dns_servers.clone(),
                _ => Vec::new(),
            },
            mtu: config.mtu(),
            requested_routes: Vec::new(),
            lifecycle: Mutex::new(None),
            format: None,
            interface: String::new(),
            sink: Mutex::new(None),
        })
    }

    // Joined blocking work on the borrowed sole fd. Stock Partial performs
    // only native queries; an aliased Home profile is explicitly observed.
    pub fn bind(
        &mut self,
        platform: &dyn FrontendPlatform,
        config: &CaptureConfig,
        fd: BorrowedFd<'_>,
        format: CaptureFormat,
    ) -> io::Result<()> {
        if config.sources().ipv6.is_some() && config.mtu() < crate::MIN_IPV6_MTU {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Applied IPv6 capture MTU below minimum",
            ));
        }
        self.sources = config.sources();
        self.mtu = config.mtu();
        if let Some(profile) = config.secured_config() {
            self.lease
                .applied_profile(self.generation as u64, profile.clone())
                .map_err(failure)?;
        }
        self.format = Some(format);
        self.interface = platform.interface_name(fd)?;
        if self.watched.is_some() {
            platform.watch_loss(self.generation, &self.interface);
        }
        if let Some(feed) = &self.feed {
            let observation_failure = |error| {
                io::Error::other(crate::tun_provider::ConfigurationError::Observation(
                    Arc::new(error),
                ))
            };
            let expected = platform
                .expectation(config, self.interface.clone())
                .map_err(observation_failure)?;
            if expected.addresses.len()
                != usize::from(self.sources.ipv4.is_some())
                    + usize::from(self.sources.ipv6.is_some())
                || expected
                    .addresses
                    .iter()
                    .any(|p| !self.sources.contains(p.address))
                || !feed.bind_descriptor(
                    self.generation,
                    expected.clone(),
                    fd_name::interface_index(fd, &self.interface),
                )
                || !platform
                    .bind(self.generation, &self.interface)
                    .map_err(observation_failure)?
            {
                return Err(io::Error::other(
                    crate::tun_provider::ConfigurationError::ObservationUnavailable,
                ));
            }
            self.requested_routes = expected.routes;
            self.dns_servers = expected.dns_servers;
        }
        Ok(())
    }

    pub async fn wait_ready(
        &self,
        config: &CaptureConfig,
        change: Option<&CaptureEpochChange>,
        stop: &mut oneshot::Receiver<()>,
    ) -> io::Result<()> {
        let mut updates = self.updates.clone();
        let mut broker_updates = self.lease.changes();
        let wait = async {
            loop {
                let snapshot = *broker_updates.borrow();
                if snapshot.closed || snapshot.capture_generation != Some(self.generation as u64) {
                    return Err(io::Error::other(
                        crate::tun_provider::ConfigurationError::ObservationUnavailable,
                    ));
                }
                // A target's cancellation is not loss of this owned, exact
                // descriptor. Adoption still requires the complete observed
                // configuration, while obsolete targets never receive an ack.
                match updates
                    .as_mut()
                    .map(|updates| updates.borrow_and_update().clone())
                {
                    None | Some(CaptureNetworkState::Ready(_)) => {
                        return self.acknowledge(config, change);
                    }
                    Some(CaptureNetworkState::Lost | CaptureNetworkState::Rebinding { .. }) => {
                        return Err(io::Error::other(
                            crate::tun_provider::ConfigurationError::ObservationUnavailable,
                        ));
                    }
                    Some(CaptureNetworkState::Pending) => {}
                }
                tokio::select! {
                    result = async { updates.as_mut().expect("managed updates").changed().await } => result.map_err(|error| io::Error::other(crate::tun_provider::ConfigurationError::Observation(Arc::new(io::Error::other(error)))))?,
                    _ = broker_updates.changed() => {},
                }
            }
        };
        tokio::select! {
            _ = stop => Err(io::ErrorKind::Interrupted.into()),
            result = tokio::time::timeout(OBSERVATION_TIMEOUT, wait) => result.map_err(|_| io::Error::new(io::ErrorKind::TimedOut, crate::tun_provider::ConfigurationError::RoutesTimedOut))?,
        }
    }

    /// Resolves once Android has taken away an interface that has no feed.
    pub async fn lost(&self) {
        if let Some((_, updates)) = &self.watched {
            let mut updates = updates.clone();
            loop {
                let state = *updates.borrow_and_update();
                let changed = match state {
                    CaptureWatch::Lost => return,
                    CaptureWatch::Present => updates.changed().await,
                    CaptureWatch::Missing => {
                        match tokio::time::timeout(OBSERVATION_TIMEOUT, updates.changed()).await {
                            Ok(changed) => changed,
                            Err(_) => return,
                        }
                    }
                };
                if changed.is_err() {
                    break;
                }
            }
        }
        std::future::pending().await
    }

    /// Retain the sole reader and its carrier, but do no capture I/O while
    /// Android has no verified agent. The deadline does not reset on new samples.
    pub async fn wait_for_agent(&self, fd: BorrowedFd<'_>) -> bool {
        let (Some(feed), Some(mut updates)) = (&self.feed, self.updates.clone()) else {
            return false;
        };
        let wait = async {
            loop {
                let state = updates.borrow_and_update().clone();
                match state {
                    CaptureNetworkState::Ready(_) => return self.current(),
                    CaptureNetworkState::Rebinding { candidate, .. } => {
                        if let Some(candidate) = candidate {
                            let Some(index) = fd_name::interface_index(fd, &self.interface) else {
                                return false;
                            };
                            if feed.confirm_rebind(self.generation, &candidate, index) {
                                log::info!(
                                    "capture-agent-rebound generation={} handle={} interface={} ifindex={index}",
                                    self.generation,
                                    candidate.network_handle,
                                    self.interface
                                );
                                *self.lifecycle.lock().expect("capture lifecycle") = Some((
                                    candidate.network_handle,
                                    candidate.network.clone(),
                                    self.interface.clone(),
                                ));
                                return self.current();
                            }
                        }
                    }
                    _ => return false,
                }
                if updates.changed().await.is_err() {
                    return false;
                }
            }
        };
        tokio::time::timeout(OBSERVATION_TIMEOUT, wait)
            .await
            .unwrap_or(false)
    }

    fn acknowledge(
        &self,
        config: &CaptureConfig,
        change: Option<&CaptureEpochChange>,
    ) -> io::Result<()> {
        let bind = |handle| {
            let receipt = match change {
                Some(change) => {
                    change.bind_identity(&self.interface, handle, self.sources, self.mtu)
                }
                None => self.lease.bind_frontend_identity(
                    &self.interface,
                    handle,
                    self.sources,
                    self.mtu,
                ),
            }
            .map_err(failure)?;
            if let Some((broker, request)) = config.operation() {
                broker
                    .complete_capture_request(request, &receipt, self.cause.clone())
                    .map_err(failure)?;
            }
            *self.sink.lock().expect("capture sink") =
                self.lease.capability().and_then(|session| session.sink());
            Ok(())
        };
        match &self.feed {
            None => bind(None),
            Some(feed) => {
                let revoke: Arc<dyn Fn() + Send + Sync> = match change {
                    Some(change) => Arc::new(change.revoker()),
                    None => Arc::new(self.lease.revoker()),
                };
                feed.acknowledge(self.generation, revoke, |observed| {
                    bind(Some(observed.network_handle as u64))?;
                    log::info!("capture-ready generation={} handle={} network={} interface={} requested_routes={:?} observed_routes={:?} api={} owner_uid={:?} mtu={:?} route_types_reported={} representation=plain-ip tun_flags={:#06x}",
                        self.generation, observed.network_handle, observed.network, observed.interface_name,
                        self.requested_routes, observed.routes, observed.api_level, observed.owner_uid, observed.mtu,
                        observed.api_level >= 33, self.format.expect("bound format").flags());
                    *self.lifecycle.lock().expect("capture lifecycle") = Some((observed.network_handle, observed.network.clone(), observed.interface_name.clone()));
                    Ok(())
                }).ok_or_else(|| io::Error::other("Capture no longer ready"))?
            }
        }
    }

    pub fn rollback_feed(&self, successor: &Observation) -> bool {
        match &self.feed {
            Some(feed) => feed.rollback_handover(self.generation),
            None => {
                successor.retire();
                true
            }
        }
    }

    pub fn current(&self) -> bool {
        self.checked(|| {
            self.lease.capability().is_some_and(|session| {
                self.sink()
                    .is_some_and(|sink| session.with_sink(&sink, || ()).is_ok())
            })
        })
        .unwrap_or(false)
    }

    pub fn checked<T>(&self, operation: impl FnOnce() -> T) -> Option<T> {
        match &self.feed {
            Some(feed) => feed.with_ready(self.generation, operation),
            None => Some(operation()),
        }
    }

    /// A missing explicit route requires the normal handover, not a reuse
    /// acknowledgement based on coverage alone. Check the current observation
    /// under the same feed lock as acknowledgement.
    pub fn reuse(
        &self,
        required_route: Option<IpNetwork>,
        acknowledge: impl FnOnce() -> Result<(), AttachmentError>,
    ) -> Option<Result<(), AttachmentError>> {
        self.checked(|| {
            if required_route.is_some_and(|route| !self.observes_explicit_route(route)) {
                return None;
            }
            Some(acknowledge())
        })
        .unwrap_or(Some(Err(AttachmentError::CaptureUnready)))
    }

    // Called only under `checked`, which serializes this epoch's Ready sample
    // with publication and prevents a successor from satisfying the check.
    fn observes_explicit_route(&self, route: IpNetwork) -> bool {
        let expected = self.requested_routes.iter().find(|expected| {
            expected.destination.address == route.network()
                && expected.destination.prefix_length == i16::from(route.prefix())
        });
        let Some((expected, updates)) = expected.zip(self.updates.as_ref()) else {
            return false;
        };
        match &*updates.borrow() {
            CaptureNetworkState::Ready(observed) => observed.routes.contains(expected),
            _ => false,
        }
    }

    pub fn sink(&self) -> Option<RelaySink> {
        self.sink.lock().expect("capture sink").clone()
    }
    pub fn retire(&self) {
        if let Some(feed) = &self.feed {
            feed.invalidate(self.generation);
        }
        if let Some((feed, _)) = &self.watched {
            feed.invalidate(self.generation);
        }
        if let Some((handle, network, interface)) =
            self.lifecycle.lock().expect("capture lifecycle").take()
        {
            log::info!(
                "capture-lost generation={} handle={handle} network={network} interface={interface} requested_routes={:?} last_ready_routes={:?}",
                self.generation,
                self.requested_routes,
                self.requested_routes
            );
        }
    }
}
impl Drop for Observation {
    fn drop(&mut self) {
        self.retire();
    }
}
