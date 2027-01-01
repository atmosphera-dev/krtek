use futures::{Stream, StreamExt, channel::mpsc::UnboundedSender};
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    sync::Arc,
};
use talpid_error::ErrorExt;
use talpid_routing::{LONGEST_WITHOUT_ADDRESS, LOOK_AGAIN_FOR_ADDRESS, RouteManagerHandle, Source};
use talpid_types::net::Connectivity;
use tokio::{
    sync::watch,
    time::{Instant, timeout},
};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("The route manager returned an error")]
    RouteManagerError(#[source] talpid_routing::Error),
}

pub struct MonitorHandle {
    connectivity: watch::Receiver<Connectivity>,
    _notify_tx: Arc<UnboundedSender<Connectivity>>,
}

/// A non-local IPv4 address.
const PUBLIC_INTERNET_ADDRESS_V4: IpAddr = IpAddr::V4(Ipv4Addr::new(193, 138, 218, 78));
/// A non-local IPv6 address.
const PUBLIC_INTERNET_ADDRESS_V6: IpAddr =
    IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0x1, 0x2, 0x3, 0x4, 0x5, 0x6));

impl MonitorHandle {
    #[expect(clippy::unused_async)]
    pub async fn connectivity(&self) -> Connectivity {
        *self.connectivity.borrow()
    }
}

pub async fn spawn_monitor(
    notify_tx: UnboundedSender<Connectivity>,
    route_manager: RouteManagerHandle,
    fwmark: Option<u32>,
) -> Result<MonitorHandle> {
    let mut listener = route_manager
        .change_listener()
        .await
        .map_err(Error::RouteManagerError)?;
    let mut check = Check::default();
    let first = check.connectivity(&route_manager, fwmark).await;
    let (connectivity_tx, connectivity) = watch::channel(first);

    let notify_tx = Arc::new(notify_tx);
    let sender = Arc::downgrade(&notify_tx);
    let monitor_handle = MonitorHandle {
        connectivity,
        _notify_tx: notify_tx,
    };

    tokio::spawn(async move {
        while may_have_changed(&mut listener, check.is_waiting()).await {
            match sender.upgrade() {
                Some(sender) => {
                    let new_connectivity = check.connectivity(&route_manager, fwmark).await;
                    if new_connectivity != *connectivity_tx.borrow() {
                        connectivity_tx.send_replace(new_connectivity);
                        let _ = sender.unbounded_send(new_connectivity);
                    }
                }
                None => return,
            }
        }
    });

    Ok(monitor_handle)
}

/// Krtek's addition: wait until it is time to look again. `false` if nobody tells about changes any more.
async fn may_have_changed(changes: &mut (impl Stream + Unpin), is_waiting: bool) -> bool {
    if is_waiting {
        let change = timeout(LOOK_AGAIN_FOR_ADDRESS, changes.next()).await;
        change.map_or(true, |change| change.is_some())
    } else {
        changes.next().await.is_some()
    }
}

/// Krtek's addition: what is known about the way to the internet, for each version of IP.
#[derive(Default)]
struct Check {
    ipv4: Version,
    ipv6: Version,
}

impl Check {
    async fn connectivity(
        &mut self,
        handle: &RouteManagerHandle,
        fwmark: Option<u32>,
    ) -> Connectivity {
        let ipv4 = way_to(handle, PUBLIC_INTERNET_ADDRESS_V4, fwmark).await;
        let ipv6 = way_to(handle, PUBLIC_INTERNET_ADDRESS_V6, fwmark).await;
        let now = Instant::now();

        match (ipv4, ipv6) {
            (Ok(ipv4), Ok(ipv6)) => {
                Connectivity::new(self.ipv4.counts(ipv4, now), self.ipv6.counts(ipv6, now))
            }
            // If we fail to retrieve the IPv4 route, always assume we're connected
            (Err(err), _) => {
                log::error!(
                    "Failed to verify offline state: {}. Presuming connectivity",
                    err
                );
                Connectivity::PresumeOnline
            }
            // Errors for IPv6 likely mean it's disabled, so assume it's unavailable
            (Ok(ipv4), Err(err)) => {
                log::trace!(
                    "{}",
                    err.display_chain_with_msg(
                        "Failed to infer offline state for IPv6. Assuming it's unavailable"
                    )
                );
                Connectivity::new(
                    self.ipv4.counts(ipv4, now),
                    self.ipv6.counts(Way::None, now),
                )
            }
        }
    }

    /// Whether the answer can become another one by itself.
    fn is_waiting(&self) -> bool {
        self.ipv4.without_address_since.is_some() || self.ipv6.without_address_since.is_some()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Way {
    None,
    /// What is sent now gets an address that the answer can't come back to, or the link never has one of
    /// its own. Nobody can tell which.
    WithoutAddress,
    Ready,
}

async fn way_to(
    handle: &RouteManagerHandle,
    destination: IpAddr,
    fwmark: Option<u32>,
) -> std::result::Result<Way, talpid_routing::Error> {
    let source = handle.get_source(destination, fwmark).await?;
    Ok(match source {
        None => Way::None,
        Some(Source::NotOfInterface) => Way::WithoutAddress,
        Some(Source::OfInterface) => Way::Ready,
    })
}

#[derive(Default)]
struct Version {
    is_online: bool,
    without_address_since: Option<Instant>,
}

impl Version {
    /// Whether `way` counts as online. What is online stays so without an address: a network that loses
    /// it for a moment is no reason to end a connection.
    fn counts(&mut self, way: Way, now: Instant) -> bool {
        self.is_online = match way {
            Way::None => false,
            Way::Ready => true,
            Way::WithoutAddress => {
                let since = *self.without_address_since.get_or_insert(now);
                self.is_online || now.duration_since(since) >= LONGEST_WITHOUT_ADDRESS
            }
        };
        if self.is_online || way == Way::None {
            self.without_address_since = None;
        }
        self.is_online
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::channel::mpsc::{self, UnboundedReceiver};
    use std::{process::Command, time::Duration};

    #[test]
    fn a_new_network_counts_once_it_has_an_address() {
        let (mut version, start) = (Version::default(), Instant::now());
        let after = |milliseconds| start + Duration::from_millis(milliseconds);
        assert!(!version.counts(Way::None, after(0)));
        assert!(!version.counts(Way::WithoutAddress, after(10)));
        assert!(version.without_address_since.is_some());
        assert!(!version.counts(Way::WithoutAddress, after(150)));
        assert!(version.counts(Way::Ready, after(160)));
        assert!(version.without_address_since.is_none());
    }

    #[test]
    fn a_link_that_never_gets_an_address_counts_all_the_same() {
        let (mut version, start) = (Version::default(), Instant::now());
        assert!(!version.counts(Way::WithoutAddress, start));
        assert!(version.counts(Way::WithoutAddress, start + LONGEST_WITHOUT_ADDRESS));
        // And from then on nobody has to look again and again.
        assert!(version.without_address_since.is_none());
        assert!(version.counts(Way::WithoutAddress, start + 2 * LONGEST_WITHOUT_ADDRESS));
    }

    #[test]
    fn what_is_online_only_ends_with_its_route() {
        let (mut version, start) = (Version::default(), Instant::now());
        assert!(version.counts(Way::Ready, start));
        assert!(version.counts(Way::WithoutAddress, start));
        assert!(!version.counts(Way::None, start));
        // The next network has the whole time again.
        let later = start + 2 * LONGEST_WITHOUT_ADDRESS;
        assert!(!version.counts(Way::WithoutAddress, later));
    }

    #[tokio::test(start_paused = true)]
    async fn it_only_looks_again_by_itself_while_an_address_is_missing() {
        let (sender, mut changes) = mpsc::unbounded();
        assert!(may_have_changed(&mut changes, true).await);
        let other = may_have_changed(&mut changes, false);
        assert!(timeout(100 * LOOK_AGAIN_FOR_ADDRESS, other).await.is_err());
        sender.unbounded_send(()).unwrap();
        assert!(may_have_changed(&mut changes, false).await);
        drop(sender);
        assert!(!may_have_changed(&mut changes, true).await);
        assert!(!may_have_changed(&mut changes, false).await);
    }

    fn ip(arguments: &str) {
        let done = Command::new("ip").args(arguments.split(' ')).status();
        assert!(done.unwrap().success(), "ip {arguments}");
    }

    /// A computer without a network. It has another link with an address, as Krtek's own one for DNS or
    /// Docker's.
    fn offline_computer<F: Future<Output = ()>>(
        test: impl FnOnce(MonitorHandle, UnboundedReceiver<Connectivity>) -> F,
    ) {
        nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNET).expect("needs root");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            for link in ["other", "lan"] {
                ip(&format!("link add {link} type dummy"));
                ip(&format!("link set {link} up"));
            }
            ip("addr add 192.0.0.54/32 dev other");
            let routes = RouteManagerHandle::spawn(0x6d6f, 0x6d6f).await.unwrap();
            let (sender, changes) = mpsc::unbounded();
            let monitor = spawn_monitor(sender, routes, Some(0x6d6f)).await.unwrap();
            assert!(monitor.connectivity().await.is_offline());
            test(monitor, changes).await;
        });
    }

    async fn next(changes: &mut UnboundedReceiver<Connectivity>) -> Connectivity {
        let change = timeout(Duration::from_secs(60), changes.next()).await;
        change.expect("nothing was told").unwrap()
    }

    /// As NetworkManager does it. Whoever sends in between has the other link's address, and no answer.
    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn a_network_is_online_when_it_has_its_address() {
        offline_computer(async |monitor, mut changes| {
            ip("route add 10.4.10.1 dev lan scope link");
            ip("route add default via 10.4.10.1 dev lan");
            let early = timeout(LONGEST_WITHOUT_ADDRESS / 4, changes.next()).await;
            assert!(early.is_err(), "online before it has an address: {early:?}");
            ip("addr add 10.4.10.104/24 dev lan noprefixroute");
            assert!(next(&mut changes).await.has_ipv4());
            assert!(monitor.connectivity().await.has_ipv4());
            ip("route del default");
            assert!(next(&mut changes).await.is_offline());
        });
    }

    /// Modems and PPP can have no address of their own.
    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn a_link_that_borrows_its_address_is_online() {
        offline_computer(async |_monitor, mut changes| {
            ip("route add default dev lan");
            assert!(next(&mut changes).await.has_ipv4());
            let more = timeout(2 * LONGEST_WITHOUT_ADDRESS, changes.next()).await;
            assert!(more.is_err(), "it stays online: {more:?}");
        });
    }

    /// As before Krtek looked at addresses.
    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn a_link_is_online_where_nobody_has_an_address() {
        offline_computer(async |_monitor, mut changes| {
            ip("addr flush dev other");
            ip("route add default dev lan");
            assert!(next(&mut changes).await.has_ipv4());
        });
    }

    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn an_ipv6_network_is_online_when_its_address_is_checked() {
        offline_computer(async |_monitor, mut changes| {
            ip("-6 route add default via fe80::1 dev lan");
            let early = timeout(LONGEST_WITHOUT_ADDRESS / 4, changes.next()).await;
            assert!(early.is_err(), "online before it has an address: {early:?}");
            ip("-6 addr add 2001:db8:1::2/64 dev lan nodad");
            assert!(next(&mut changes).await.has_ipv6());
        });
    }
}
