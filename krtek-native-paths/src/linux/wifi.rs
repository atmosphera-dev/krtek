//! Which Wi-Fi network each interface is connected to, from the kernel (nl80211). No network
//! manager is asked.

use super::netlink::{Answers, Connection};
use crate::networks::{BootTime, InterfaceIndex, MacAddress, WifiConnection};
use netlink_packet_core::{
    NLM_F_ACK, NLM_F_DUMP, NetlinkDeserializable, NetlinkHeader, NetlinkSerializable,
};
use netlink_sys::protocols::NETLINK_GENERIC;
use std::{collections::BTreeMap, convert::Infallible, io, time::Duration};

/// Numbers of `linux/genetlink.h`.
mod control {
    pub const FAMILY: u16 = 0x10;
    pub const GET_FAMILY: u8 = 3;
    pub const FAMILY_ID: u16 = 1;
    pub const FAMILY_NAME: u16 = 2;
    pub const GROUPS: u16 = 7;
    pub const GROUP_NAME: u16 = 1;
    pub const GROUP_ID: u16 = 2;
}

/// Numbers of `linux/nl80211.h`.
mod nl80211 {
    pub const GET_INTERFACE: u8 = 5;
    pub const GET_STATION: u8 = 17;
    pub const GET_SCAN: u8 = 32;

    pub const INTERFACE: u16 = 3;
    pub const INTERFACE_TYPE: u16 = 5;
    pub const MAC: u16 = 6;
    pub const STATION_INFO: u16 = 21;
    pub const BSS: u16 = 47;
    pub const SSID: u16 = 52;

    /// Of `INTERFACE_TYPE`: a client of an access point.
    pub const TYPE_STATION: u32 = 2;

    /// Inside `STATION_INFO`.
    pub const STATION_FLAGS: u16 = 17;
    pub const ASSOCIATED_SINCE: u16 = 42;
    /// Bits of `STATION_FLAGS`.
    pub const AUTHORIZED: u32 = 1 << 1;
    pub const DIRECT_LINK_PEER: u32 = 1 << 6;

    /// Inside `BSS`.
    pub const ELEMENTS: u16 = 6;
    pub const STATUS: u16 = 9;
    pub const BEACON_ELEMENTS: u16 = 11;
    /// Of `STATUS`.
    pub const ASSOCIATED: u32 = 1;
}

/// The longest name there is.
const LONGEST_SSID: usize = 32;

/// What a Wi-Fi interface is used for.
#[derive(Clone, PartialEq, Eq)]
pub enum WifiUse {
    /// To be a client of an access point. `None` if there is none, if it has not proved yet that
    /// it knows the password, or if the name can't be read.
    Client(Option<WifiConnection>),
    /// An access point of this machine, a direct connection to a device, and others.
    Other,
}

pub type WifiInterfaces = BTreeMap<InterfaceIndex, WifiUse>;

/// The part of [`WifiUse`] that says whether it is still the same connection.
#[derive(Clone, PartialEq, Eq)]
enum Association {
    Client {
        /// What the interface itself says. Only when the kernel did the connecting, as with iwd.
        name: Option<Vec<u8>>,
        access_point: Option<AccessPoint>,
    },
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct AccessPoint {
    address: MacAddress,
    since: Option<BootTime>,
}

pub struct Wifi {
    kernel: Connection,
}

/// The numbers under which the kernel offers nl80211 at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Family {
    id: u16,
    /// The multicast group for connecting, roaming and disconnecting.
    pub connection_events: u32,
}

impl Wifi {
    pub fn new() -> io::Result<Self> {
        let kernel = Connection::new(NETLINK_GENERIC)?;
        Ok(Wifi { kernel })
    }

    /// `None` while the kernel has no Wi-Fi. Its modules can be loaded later, and again.
    pub fn family(&mut self) -> io::Result<Option<Family>> {
        let request = Message {
            family: control::FAMILY,
            command: control::GET_FAMILY,
            attributes: attribute(control::FAMILY_NAME, b"nl80211\0"),
        };
        match self.kernel.request(request, NLM_F_ACK) {
            Ok(answers) => Ok(answers.messages.first().and_then(parse_family)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Every Wi-Fi interface.
    ///
    /// An error of the kind `Interrupted` means that something changed meanwhile.
    pub fn interfaces(&mut self, family: Family) -> io::Result<WifiInterfaces> {
        let before = self.associations(family)?;
        let mut interfaces = WifiInterfaces::new();
        for (interface, association) in &before {
            let wifi_use = match association {
                Association::Other => WifiUse::Other,
                Association::Client {
                    access_point: None, ..
                } => WifiUse::Client(None),
                Association::Client {
                    name,
                    access_point: Some(access_point),
                } => {
                    let scanned = self.scanned_names(family, *interface)?;
                    let ssid = one_name(name.iter().chain(&scanned));
                    WifiUse::Client(ssid.map(|ssid| WifiConnection {
                        ssid,
                        access_point: access_point.address,
                        since: access_point.since,
                    }))
                }
            };
            interfaces.insert(*interface, wifi_use);
        }
        // Otherwise a name could belong to another access point.
        match self.associations(family)? == before {
            true => Ok(interfaces),
            false => Err(io::ErrorKind::Interrupted.into()),
        }
    }

    fn associations(
        &mut self,
        family: Family,
    ) -> io::Result<BTreeMap<InterfaceIndex, Association>> {
        let listed = self.list(family, nl80211::GET_INTERFACE, vec![])?;
        let mut associations = BTreeMap::new();
        for message in &listed {
            // One without a number is no network interface.
            let Some((interface, name)) = parse_interface(message) else {
                continue;
            };
            let association = match name {
                None => Association::Other,
                Some(name) => Association::Client {
                    name,
                    access_point: self.access_point(family, interface)?,
                },
            };
            associations.insert(interface, association);
        }
        Ok(associations)
    }

    /// The access point that `interface` is connected to, once it has proved that it knows the
    /// password.
    fn access_point(
        &mut self,
        family: Family,
        interface: InterfaceIndex,
    ) -> io::Result<Option<AccessPoint>> {
        let of_interface = attribute(nl80211::INTERFACE, &interface.0.to_ne_bytes());
        let stations = self.list(family, nl80211::GET_STATION, of_interface);
        // Without them nothing is proved.
        Ok(authorized_access_point(&unless_refused(stations)?))
    }

    /// The names that the access points in use announce. With wpa_supplicant only these exist.
    fn scanned_names(
        &mut self,
        family: Family,
        interface: InterfaceIndex,
    ) -> io::Result<Vec<Vec<u8>>> {
        let of_interface = attribute(nl80211::INTERFACE, &interface.0.to_ne_bytes());
        let entries = unless_refused(self.list(family, nl80211::GET_SCAN, of_interface))?;
        Ok(entries.iter().filter_map(associated_name).collect())
    }

    fn list(
        &mut self,
        family: Family,
        command: u8,
        attributes: Vec<u8>,
    ) -> io::Result<Vec<Message>> {
        let request = Message {
            family: family.id,
            command,
            attributes,
        };
        match self.kernel.request(request, NLM_F_DUMP) {
            Ok(Answers {
                messages,
                is_consistent: true,
                ..
            }) => Ok(messages),
            Ok(_) => Err(io::ErrorKind::Interrupted.into()),
            // The interface, or all of Wi-Fi, has just gone.
            Err(error) if matches!(error.raw_os_error(), Some(libc::ENODEV | libc::ENOENT)) => {
                Err(io::ErrorKind::Interrupted.into())
            }
            Err(error) => Err(error),
        }
    }
}

/// Nothing if the driver does not tell, or not now. That must not hide the other interfaces.
fn unless_refused(listed: io::Result<Vec<Message>>) -> io::Result<Vec<Message>> {
    match listed {
        Err(error) if error.kind() != io::ErrorKind::Interrupted => Ok(vec![]),
        listed => listed,
    }
}

fn parse_family(message: &Message) -> Option<Family> {
    let id = message.find(control::FAMILY_ID)?;
    let groups = message.find(control::GROUPS)?;
    let connection_events = attributes(groups).find_map(|(_, group)| {
        let is_wanted = find(group, control::GROUP_NAME) == Some(b"mlme\0");
        is_wanted.then(|| number(find(group, control::GROUP_ID)?))?
    });
    Some(Family {
        id: u16::from_ne_bytes(id.try_into().ok()?),
        connection_events: connection_events?,
    })
}

/// The interface and, if it is a client, the name that it has itself.
fn parse_interface(message: &Message) -> Option<(InterfaceIndex, Option<Option<Vec<u8>>>)> {
    let interface = number(message.find(nl80211::INTERFACE)?)?;
    let kind = message.find(nl80211::INTERFACE_TYPE).and_then(number);
    let name = || message.find(nl80211::SSID).and_then(real_name);
    let name = (kind == Some(nl80211::TYPE_STATION)).then(name);
    Some((InterfaceIndex(interface), name))
}

/// A client has one access point. Other devices it talks to directly don't count, and if it is
/// still not clear which one it is, there is none.
fn authorized_access_point(stations: &[Message]) -> Option<AccessPoint> {
    let mut others = stations.iter().filter_map(|station| {
        let info = station.find(nl80211::STATION_INFO)?;
        let flags = station_flags(info);
        (flags & nl80211::DIRECT_LINK_PEER == 0).then_some((station, info, flags))
    });
    let (station, info, flags) = others.next()?;
    if others.next().is_some() || flags & nl80211::AUTHORIZED == 0 {
        return None;
    }
    let address = station.find(nl80211::MAC)?.try_into().ok()?;
    let since = find(info, nl80211::ASSOCIATED_SINCE)
        .and_then(|since| Some(u64::from_ne_bytes(since.try_into().ok()?)))
        .filter(|since| *since != 0);
    Some(AccessPoint {
        address: MacAddress(address),
        since: since.map(|since| BootTime(Duration::from_nanos(since))),
    })
}

/// The flags that are set, of those that the driver knows.
fn station_flags(info: &[u8]) -> u32 {
    let flags = find(info, nl80211::STATION_FLAGS).unwrap_or_default();
    let part = |at: usize| flags.get(at..at + 4).and_then(number).unwrap_or(0);
    part(0) & part(4)
}

/// The name in a scan entry, if it is of an access point that the interface is connected to.
fn associated_name(entry: &Message) -> Option<Vec<u8>> {
    let bss = entry.find(nl80211::BSS)?;
    let status = find(bss, nl80211::STATUS).and_then(number);
    if status != Some(nl80211::ASSOCIATED) {
        return None;
    }
    // A hidden network leaves its name out of one of them.
    [nl80211::ELEMENTS, nl80211::BEACON_ELEMENTS]
        .into_iter()
        .find_map(|kind| ssid_element(find(bss, kind)?))
}

/// The name among the elements that an access point sends: number, length and content of each.
fn ssid_element(mut elements: &[u8]) -> Option<Vec<u8>> {
    const SSID: u8 = 0;
    while let [kind, length, rest @ ..] = elements {
        let (content, rest) = rest.split_at_checked(usize::from(*length))?;
        if *kind == SSID {
            return real_name(content);
        }
        elements = rest;
    }
    None
}

/// Hidden networks send nothing, or as many zeros as the name is long.
fn real_name(ssid: &[u8]) -> Option<Vec<u8>> {
    let is_real = ssid.len() <= LONGEST_SSID && ssid.iter().any(|byte| *byte != 0);
    is_real.then(|| ssid.to_vec())
}

/// The name that all sources agree on.
fn one_name<'a>(mut names: impl Iterator<Item = &'a Vec<u8>>) -> Option<Vec<u8>> {
    let first = names.next()?;
    names.all(|name| name == first).then(|| first.clone())
}

/// A message of generic netlink, with its attributes as they are sent.
#[derive(Default)]
struct Message {
    family: u16,
    command: u8,
    attributes: Vec<u8>,
}

/// Command, version and two unused bytes.
const MESSAGE_HEADER: usize = 4;

impl Message {
    fn find(&self, wanted: u16) -> Option<&[u8]> {
        find(&self.attributes, wanted)
    }
}

impl NetlinkSerializable for Message {
    fn message_type(&self) -> u16 {
        self.family
    }

    fn buffer_len(&self) -> usize {
        MESSAGE_HEADER + self.attributes.len()
    }

    fn serialize(&self, buffer: &mut [u8]) {
        const VERSION: u8 = 1;
        buffer[..MESSAGE_HEADER].copy_from_slice(&[self.command, VERSION, 0, 0]);
        buffer[MESSAGE_HEADER..].copy_from_slice(&self.attributes);
    }
}

impl NetlinkDeserializable for Message {
    type Error = Infallible;

    fn deserialize(header: &NetlinkHeader, payload: &[u8]) -> Result<Self, Infallible> {
        Ok(Message {
            family: header.message_type,
            command: payload.first().copied().unwrap_or_default(),
            attributes: payload.get(MESSAGE_HEADER..).unwrap_or_default().to_vec(),
        })
    }
}

pub fn attribute(kind: u16, value: &[u8]) -> Vec<u8> {
    let length = u16::try_from(4 + value.len()).expect("a short attribute");
    let mut bytes = [length.to_ne_bytes(), kind.to_ne_bytes()].concat();
    bytes.extend(value);
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
}

/// The number and the value of each attribute. Ends where they can't be read.
pub fn attributes(mut bytes: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    /// Without the two bits that say how the value is written.
    const KIND: u16 = 0x3fff;
    std::iter::from_fn(move || {
        let [a, b, c, d, ..] = *bytes else {
            return None;
        };
        let length = usize::from(u16::from_ne_bytes([a, b]));
        let kind = u16::from_ne_bytes([c, d]) & KIND;
        let value = bytes.get(4..length)?;
        bytes = bytes.get(length.next_multiple_of(4)..).unwrap_or_default();
        Some((kind, value))
    })
}

fn find(bytes: &[u8], wanted: u16) -> Option<&[u8]> {
    attributes(bytes).find_map(|(kind, value)| (kind == wanted).then_some(value))
}

fn number(value: &[u8]) -> Option<u32> {
    Some(u32::from_ne_bytes(value.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: [u8; 6] = [2, 0, 0, 0, 0, 1];
    const AUTHORIZED: [u32; 2] = [nl80211::AUTHORIZED, nl80211::AUTHORIZED];

    fn message(attributes: &[Vec<u8>]) -> Message {
        Message {
            attributes: attributes.concat(),
            ..Default::default()
        }
    }

    fn flags(flags: [u32; 2]) -> Vec<u8> {
        let bytes = flags.map(u32::to_ne_bytes).concat();
        attribute(nl80211::STATION_FLAGS, &bytes)
    }

    fn station(address: &[u8], info: &[Vec<u8>]) -> Message {
        message(&[
            attribute(nl80211::MAC, address),
            attribute(nl80211::STATION_INFO, &info.concat()),
        ])
    }

    fn since(nanoseconds: u64) -> Vec<u8> {
        attribute(nl80211::ASSOCIATED_SINCE, &nanoseconds.to_ne_bytes())
    }

    #[test]
    fn an_access_point_counts_once_it_has_proved_the_password() {
        let both = nl80211::AUTHORIZED;
        for ([mask, set], expected) in
            [([both, both], true), ([both, 0], false), ([0, both], false)]
        {
            let station = station(&HOME, &[flags([mask, set]), since(5)]);
            let found = authorized_access_point(&[station]);
            assert_eq!(found.is_some(), expected, "{mask} {set}");
        }
        assert!(authorized_access_point(&[]).is_none());
        assert!(authorized_access_point(&[station(&HOME, &[])]).is_none());
        let short = station(&HOME[..4], &[flags(AUTHORIZED)]);
        assert!(authorized_access_point(&[short]).is_none());
    }

    #[test]
    fn the_time_tells_connections_to_one_access_point_apart() {
        let at = |time: &[Vec<u8>]| {
            let info = [&[flags(AUTHORIZED)], time].concat();
            let found = authorized_access_point(&[station(&HOME, &info)]).unwrap();
            assert_eq!(found.address, MacAddress(HOME));
            found.since
        };
        assert_eq!(at(&[since(5)]), Some(BootTime(Duration::from_nanos(5))));
        assert_eq!(at(&[since(0)]), None);
        assert_eq!(at(&[]), None);
    }

    #[test]
    fn a_device_that_is_talked_to_directly_is_no_access_point() {
        let peer_flag = nl80211::AUTHORIZED | nl80211::DIRECT_LINK_PEER;
        let peer = || station(&[2, 0, 0, 0, 0, 9], &[flags([peer_flag, peer_flag])]);
        let home = || station(&HOME, &[flags(AUTHORIZED)]);
        assert!(authorized_access_point(&[peer()]).is_none());
        for stations in [[peer(), home()], [home(), peer()]] {
            let found = authorized_access_point(&stations).unwrap();
            assert_eq!(found.address, MacAddress(HOME));
        }
        assert!(authorized_access_point(&[home(), home()]).is_none());
    }

    fn scan_entry(status: Option<u32>, elements: &[u8], beacon: &[u8]) -> Message {
        let status = status.map(|status| attribute(nl80211::STATUS, &status.to_ne_bytes()));
        let bss = [
            attribute(nl80211::ELEMENTS, elements),
            attribute(nl80211::BEACON_ELEMENTS, beacon),
            status.unwrap_or_default(),
        ];
        message(&[attribute(nl80211::BSS, &bss.concat())])
    }

    #[test]
    fn only_the_access_point_in_use_gives_its_name() {
        // Supported rates, then the name.
        let elements = b"\x01\x02\x82\x84\x00\x04home";
        let connected = Some(nl80211::ASSOCIATED);
        let name = |status| associated_name(&scan_entry(status, elements, &[]));
        assert_eq!(name(connected).as_deref(), Some(&b"home"[..]));
        assert_eq!(name(Some(0)), None);
        assert_eq!(name(None), None);

        // Hidden in one of the two, in both ways of hiding.
        for hidden in [&b"\x00\x00"[..], b"\x00\x04\0\0\0\0"] {
            for (one, other) in [(hidden, &elements[..]), (elements, hidden)] {
                let entry = scan_entry(connected, one, other);
                assert_eq!(associated_name(&entry).as_deref(), Some(&b"home"[..]));
            }
            assert_eq!(
                associated_name(&scan_entry(connected, hidden, hidden)),
                None
            );
        }
    }

    #[test]
    fn a_name_is_bytes_and_at_most_32_of_them() {
        let element = |name: &[u8]| {
            let length = u8::try_from(name.len()).unwrap();
            ssid_element(&[&[0, length], name].concat())
        };
        assert_eq!(element(b"\xff\0 \n").unwrap(), b"\xff\0 \n");
        assert_eq!(element(&[7; 32]).unwrap(), [7; 32]);
        assert_eq!(element(&[7; 33]), None);
        // Cut off.
        assert_eq!(ssid_element(b"\x00\x05home"), None);
        assert_eq!(ssid_element(b"\x01"), None);
    }

    #[test]
    fn sources_that_disagree_give_no_name() {
        let names = |names: &[&str]| -> Option<Vec<u8>> {
            let names: Vec<_> = names.iter().map(|name| name.as_bytes().to_vec()).collect();
            one_name(names.iter())
        };
        assert_eq!(names(&[]), None);
        assert_eq!(names(&["home"]).unwrap(), b"home");
        assert_eq!(names(&["home", "home"]).unwrap(), b"home");
        assert_eq!(names(&["home", "cafe"]), None);
    }

    #[test]
    fn only_a_client_can_be_on_a_network() {
        let interface = |kind: u32, name: &[u8]| {
            parse_interface(&message(&[
                attribute(nl80211::INTERFACE, &7_u32.to_ne_bytes()),
                attribute(nl80211::INTERFACE_TYPE, &kind.to_ne_bytes()),
                attribute(nl80211::SSID, name),
            ]))
        };
        const ACCESS_POINT: u32 = 3;
        let client = nl80211::TYPE_STATION;
        let seven = InterfaceIndex(7);
        let named = Some((seven, Some(Some(b"home".to_vec()))));
        assert_eq!(interface(client, b"home"), named);
        assert_eq!(interface(client, b""), Some((seven, Some(None))));
        assert_eq!(interface(ACCESS_POINT, b"home"), Some((seven, None)));
        assert_eq!(parse_interface(&message(&[])), None);
    }

    #[test]
    fn the_group_for_connections_is_found_by_its_name() {
        let group = |place: u16, name: &[u8], id: u32| {
            let group = [
                attribute(control::GROUP_NAME, name),
                attribute(control::GROUP_ID, &id.to_ne_bytes()),
            ];
            attribute(place, &group.concat())
        };
        let family = |groups: &[Vec<u8>]| {
            parse_family(&message(&[
                attribute(control::FAMILY_ID, &0x1c_u16.to_ne_bytes()),
                attribute(control::GROUPS, &groups.concat()),
            ]))
        };
        let found = family(&[group(1, b"scan\0", 4), group(2, b"mlme\0", 6)]);
        let expected = Family {
            id: 0x1c,
            connection_events: 6,
        };
        assert_eq!(found, Some(expected));
        assert_eq!(family(&[group(1, b"scan\0", 4)]), None);
    }

    #[test]
    fn broken_attributes_end_the_list() {
        let good = attribute(3, &[1, 2, 3, 4, 5]);
        let nested = attribute(4 | 0x8000, &[6]);
        let read: Vec<_> = attributes(&[&good[..], &nested].concat())
            .map(|(kind, value)| (kind, value.to_vec()))
            .collect();
        assert_eq!(read, [(3, vec![1, 2, 3, 4, 5]), (4, vec![6])]);
        for broken in [&[3, 0, 1, 0][..], &[9, 0, 1, 0, 1], &[4, 0, 1]] {
            assert_eq!(attributes(broken).count(), 0);
            assert_eq!(attributes(&[&good, broken].concat()).count(), 1);
        }
    }
}
