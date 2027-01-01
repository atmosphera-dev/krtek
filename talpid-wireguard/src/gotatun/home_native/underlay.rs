//! What carries the outer packets of the Home tunnel.

use std::{io, net::IpAddr};

use super::own::{Look, Seen};
use futures::TryStreamExt;
use libc::ENODEV;
use netlink_packet_route::{
    address::{AddressAttribute, AddressMessage},
    link::{LinkAttribute, LinkFlags, LinkMessage},
    route::{RouteAddress, RouteAttribute},
};
use rtnetlink::{Error, Handle, RouteMessageBuilder};
use talpid_routing::{LONGEST_WITHOUT_ADDRESS, LOOK_AGAIN_FOR_ADDRESS, Source, source_towards};
use tokio::time::{sleep, timeout};

/// How packets reach the server. Any difference is another network, or the same one again after
/// it was gone.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Underlay {
    interface: u32,
    gateway: Option<RouteAddress>,
    source: Option<RouteAddress>,
    /// Counts in the kernel how often the link came up. A Wi-Fi interface keeps its name and
    /// often its addresses when it moves to another network, but not this number.
    connections: Option<u32>,
    pub mtu: Option<u32>,
}

/// Asks the kernel. Looking once in a while misses nothing, since a connection that came and
/// went in between has changed the count.
pub(super) struct Underlays(Handle);

impl Underlays {
    pub(super) fn new() -> io::Result<Self> {
        let (connection, handle, _) = rtnetlink::new_connection()?;
        // Ends together with the handle.
        tokio::spawn(connection);
        Ok(Self(handle))
    }

    /// The way to `destination` for packets with `mark`. `None` if there is none.
    pub(super) async fn towards(&self, destination: IpAddr, mark: u32) -> Option<Underlay> {
        let prefix = if destination.is_ipv4() { 32 } else { 128 };
        let request = RouteMessageBuilder::<IpAddr>::new()
            .destination_prefix(destination, prefix)
            .ok()?
            .mark(mark)
            .build();
        let route = self.0.route().get(request).execute().try_next().await;
        let mut underlay = from_route(&route.ok()??.attributes)?;
        let link = self.0.link().get().match_index(underlay.interface);
        let link = link.execute().try_next().await.ok()??;
        add_link(&mut underlay, &link.attributes);
        Some(underlay)
    }

    /// Wait until the answer to something that is sent to `destination` can come back. A new network can have
    /// its route before its address.
    pub(super) async fn wait_for_address(&self, destination: IpAddr, mark: u32) {
        let has_none = async {
            while let Ok(Some(Source::NotOfInterface)) =
                source_towards(&self.0, destination, Some(mark)).await
            {
                sleep(LOOK_AGAIN_FOR_ADDRESS).await;
            }
        };
        // A link that borrows its address never gets one.
        let _ = timeout(LONGEST_WITHOUT_ADDRESS, has_none).await;
    }

    /// The interface with this name. `None` if there is none.
    pub(super) async fn interface(&self, name: &str) -> Option<Underlay> {
        self.link(name).await.ok()?.as_ref().map(from_link)
    }

    /// The interface with this name and all that another program could take from it.
    pub(super) async fn look(&self, name: &str) -> Look {
        let link = match self.link(name).await {
            Err(error) if is_missing(&error) => return Look::Gone,
            Err(_) | Ok(None) => return Look::Unknown,
            Ok(Some(link)) => link,
        };
        let index = link.header.index;
        let addresses = self.0.address().get().set_link_index_filter(index);
        match addresses.execute().try_collect::<Vec<_>>().await {
            Err(_) => Look::Unknown,
            Ok(addresses) => Look::There(Seen {
                link: from_link(&link),
                is_up: link.header.flags.contains(LinkFlags::Up),
                addresses: addresses.iter().filter_map(own_address).collect(),
            }),
        }
    }

    async fn link(&self, name: &str) -> Result<Option<LinkMessage>, Error> {
        let link = self.0.link().get().match_name(name.to_owned());
        link.execute().try_next().await
    }
}

fn is_missing(error: &Error) -> bool {
    matches!(error, Error::NetlinkError(error) if error.raw_code() == -ENODEV)
}

/// With another end, `Address` is that one.
fn own_address(message: &AddressMessage) -> Option<IpAddr> {
    let attributes = || message.attributes.iter();
    let local = attributes().find_map(|attribute| match attribute {
        AddressAttribute::Local(address) => Some(*address),
        _ => None,
    });
    local.or_else(|| {
        attributes().find_map(|attribute| match attribute {
            AddressAttribute::Address(address) => Some(*address),
            _ => None,
        })
    })
}

fn from_link(link: &LinkMessage) -> Underlay {
    let mut underlay = Underlay {
        interface: link.header.index,
        ..Default::default()
    };
    add_link(&mut underlay, &link.attributes);
    underlay
}

fn from_route(attributes: &[RouteAttribute]) -> Option<Underlay> {
    let mut underlay = Underlay::default();
    for attribute in attributes {
        match attribute {
            RouteAttribute::Oif(index) => underlay.interface = *index,
            RouteAttribute::Gateway(gateway) => underlay.gateway = Some(gateway.clone()),
            RouteAttribute::PrefSource(source) => underlay.source = Some(source.clone()),
            _ => (),
        }
    }
    (underlay.interface != 0).then_some(underlay)
}

fn add_link(underlay: &mut Underlay, attributes: &[LinkAttribute]) {
    for attribute in attributes {
        match attribute {
            LinkAttribute::CarrierUpCount(count) => underlay.connections = Some(*count),
            LinkAttribute::Mtu(mtu) => underlay.mtu = Some(*mtu),
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(gateway: [u8; 4]) -> Vec<RouteAttribute> {
        vec![
            RouteAttribute::Oif(3),
            RouteAttribute::Gateway(IpAddr::from(gateway).into()),
            RouteAttribute::PrefSource(IpAddr::from([192, 168, 1, 100]).into()),
        ]
    }

    #[test]
    fn the_same_addresses_after_a_reconnect_are_another_network() {
        let seen = |connections| {
            let mut underlay = from_route(&route([192, 168, 1, 1])).unwrap();
            add_link(
                &mut underlay,
                &[
                    LinkAttribute::Mtu(1492),
                    LinkAttribute::CarrierUpCount(connections),
                ],
            );
            underlay
        };
        assert_eq!(seen(1), seen(1));
        assert_ne!(seen(1), seen(2));
        assert_eq!(seen(1).mtu, Some(1492));
    }

    #[test]
    fn another_gateway_is_another_network_and_no_interface_is_none() {
        assert_ne!(
            from_route(&route([192, 168, 1, 1])),
            from_route(&route([192, 168, 1, 2]))
        );
        assert_eq!(from_route(&route([192, 168, 1, 1])[1..]), None);
    }
}
