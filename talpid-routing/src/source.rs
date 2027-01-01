//! Krtek's addition: whose address a packet would have.
//!
//! NetworkManager sets the route of a new network up to 0.2 s before its address. What is sent in between
//! gets the address of any other link, such as Krtek's own one for DNS or Docker's, or none at all. Nothing
//! can come back to that, and a handshake is only repeated seconds later. So whoever sends something as soon
//! as there is a route looks at this first.
//!
//! Links such as modems and PPP can borrow an address for good. Nobody can tell that from a network that is
//! about to get one, so nobody waits for longer than [`LONGEST_WITHOUT_ADDRESS`].

use futures::TryStreamExt;
use krtek_netlink::answer;
use netlink_packet_route::{
    address::{AddressAttribute, AddressMessage},
    route::{RouteAddress, RouteAttribute, RouteMessage},
};
use rtnetlink::{Error, Handle, RouteMessageBuilder};
use std::{net::IpAddr, time::Duration};

/// From then on a network without an address counts like any other.
pub const LONGEST_WITHOUT_ADDRESS: Duration = Duration::from_secs(2);

/// When to look again meanwhile. Not every address comes with a change of the routes: IPv6 first checks
/// whether somebody else has it.
pub const LOOK_AGAIN_FOR_ADDRESS: Duration = Duration::from_millis(50);

/// Whose address a packet would have.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    /// The one of the interface that it leaves through.
    OfInterface,
    /// The one of another interface, or none that gets further than the link.
    NotOfInterface,
}

/// What a packet to `destination` with the firewall mark `mark` would have now. `None` if there is no route.
pub async fn source_towards(
    handle: &Handle,
    destination: IpAddr,
    mark: Option<u32>,
) -> Result<Option<Source>, Error> {
    let prefix = if destination.is_ipv4() { 32 } else { 128 };
    let request = RouteMessageBuilder::<IpAddr>::new()
        .destination_prefix(destination, prefix)
        .expect("the longest prefix of this version")
        .mark(mark.unwrap_or(0))
        .build();
    let route = match answer(handle.route().get(request).execute().try_next()).await {
        Ok(route) => route,
        Err(Error::NetlinkError(error)) if error.raw_code() == -libc::ENETUNREACH => None,
        Err(error) => return Err(error),
    };
    let Some(route) = route else {
        return Ok(None);
    };
    let is_of_interface = match interface_and_source(&route) {
        Some((interface, address)) if !is_link_local(&address) => {
            has_address(handle, interface, address).await?
        }
        _ => false,
    };
    Ok(Some(match is_of_interface {
        true => Source::OfInterface,
        false => Source::NotOfInterface,
    }))
}

/// The interface that a packet would leave through, and the address it would have. `None` if the kernel
/// has no address for it.
fn interface_and_source(route: &RouteMessage) -> Option<(u32, IpAddr)> {
    let attributes = || route.attributes.iter();
    let interface = attributes().find_map(|attribute| match attribute {
        RouteAttribute::Oif(index) => Some(*index),
        _ => None,
    })?;
    let source = attributes().find_map(|attribute| match attribute {
        RouteAttribute::PrefSource(RouteAddress::Inet(address)) => Some(IpAddr::from(*address)),
        RouteAttribute::PrefSource(RouteAddress::Inet6(address)) => Some(IpAddr::from(*address)),
        _ => None,
    })?;
    Some((interface, source))
}

async fn has_address(handle: &Handle, interface: u32, address: IpAddr) -> Result<bool, Error> {
    let addresses = handle.address().get().set_link_index_filter(interface);
    let mut addresses = addresses.execute();
    while let Some(found) = answer(addresses.try_next()).await? {
        if is_address(&found, address) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// IPv6 only has the second attribute, and with another end of the link that one is the other end's.
fn is_address(message: &AddressMessage, address: IpAddr) -> bool {
    let attributes = || message.attributes.iter();
    let local = attributes().find_map(|attribute| match attribute {
        AddressAttribute::Local(own) => Some(*own),
        _ => None,
    });
    let only = attributes().find_map(|attribute| match attribute {
        AddressAttribute::Address(own) => Some(*own),
        _ => None,
    });
    local.or(only) == Some(address)
}

/// IPv6 has one on every link, before a network gives any.
fn is_link_local(address: &IpAddr) -> bool {
    matches!(address, IpAddr::V6(address) if address.is_unicast_link_local())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_source_is_told_with_its_interface() {
        let message = |attributes| {
            let mut route = RouteMessage::default();
            route.attributes = attributes;
            route
        };
        let way = vec![
            RouteAttribute::Oif(3),
            RouteAttribute::Gateway(RouteAddress::Inet([10, 4, 10, 1].into())),
        ];
        // This is how the kernel says that it has none.
        assert_eq!(interface_and_source(&message(way.clone())), None);
        let source = RouteAttribute::PrefSource(RouteAddress::Inet([10, 4, 10, 104].into()));
        let with_source = message([way, vec![source]].concat());
        let own = IpAddr::from([10, 4, 10, 104]);
        assert_eq!(interface_and_source(&with_source), Some((3, own)));
    }

    #[test]
    fn an_address_is_found_as_the_kernel_lists_it() {
        let message = |attributes| {
            let mut address = AddressMessage::default();
            address.attributes = attributes;
            address
        };
        let (own, end) = (IpAddr::from([10, 9, 0, 2]), IpAddr::from([10, 9, 0, 1]));
        let to_one_end = message(vec![
            AddressAttribute::Address(end),
            AddressAttribute::Local(own),
        ]);
        assert!(is_address(&to_one_end, own));
        assert!(
            !is_address(&to_one_end, end),
            "another interface can have it"
        );
        let ipv6 = "2001:db8::2".parse().unwrap();
        let over_ipv6 = message(vec![AddressAttribute::Address(ipv6)]);
        assert!(is_address(&over_ipv6, ipv6));
        assert!(!is_address(&to_one_end, ipv6));
    }

    #[test]
    fn a_link_local_address_gets_no_further() {
        assert!(is_link_local(&"fe80::1".parse().unwrap()));
        assert!(!is_link_local(&"2001:db8::1".parse().unwrap()));
        assert!(!is_link_local(&"192.168.1.2".parse().unwrap()));
    }
}
