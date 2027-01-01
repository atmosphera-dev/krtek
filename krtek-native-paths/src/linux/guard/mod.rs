//! Closes local networks inside the kernel, before a packet can get into the next one.
//!
//! Whoever notices a change by the kernel's messages is told after it has happened. So the kernel
//! counts each step towards another connection itself, before anything is sent there. Another
//! program looks at each packet that leaves over the interface: to a local range it only passes
//! while the count is the one that was approved. Krtek reads the count first, and then finds out
//! which network it is. A connection that nobody has looked at is never open.

mod bpf;
mod btf;
mod program;

use crate::{
    Confirmed, InterfaceIndex,
    names::{DIRECT_CARRIER_MARK, DNS_DIRECT_MARK, EXCLUDED_MARK},
};
use bpf::{Links, Map, MapKind, ModuleTypes, Place};
use btf::{Function, Kernel, Types};
use ipnetwork::IpNetwork;
use nix::{
    sys::socket::{AddressFamily, SockFlag, SockType, socket},
    time::{ClockId, clock_gettime},
};
use program::{
    Counts, DeviceKey, Interface, LICENSE, Namespace, Offsets, RangeKey, Tables, counter, gate,
    learner,
};
use std::{
    collections::BTreeMap,
    ffi::CString,
    io,
    net::IpAddr,
    os::fd::{AsFd, AsRawFd, OwnedFd},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};
use tokio::sync::watch;

const WIFI_MODULE: &str = "cfg80211";
/// The machine asks to authenticate or associate, which is before anything is sent to the new
/// access point. Then: the old connection ends, or the card has moved by itself.
const WIFI_FUNCTIONS: [&str; 7] = [
    "cfg80211_mlme_auth",
    "cfg80211_mlme_assoc",
    "cfg80211_connect",
    "cfg80211_rx_mlme_mgmt",
    "cfg80211_disconnected",
    "cfg80211_connect_done",
    "cfg80211_roamed",
];
/// A cable is unplugged. Drivers call it for every kind of link.
const CARRIER_FUNCTION: &str = "netif_carrier_off";
/// A device has told its hardware address.
const NEIGHBOUR_FUNCTION: &str = "neigh_update";
/// It has asked this machine for one over IPv4, and told its own with that. The kernel does not call
/// the other function then, or not in a way that anybody can follow.
const QUESTION_FUNCTION: &str = "neigh_event_ns";

/// Interfaces that are followed at the same time.
const INTERFACES: u32 = 1024;
const RANGES: u32 = 1 << 16;
const DEVICES: u32 = 1 << 12;

/// Loads nothing into the kernel until somebody needs it.
#[derive(Clone, Default)]
pub struct Guard(Arc<Shared>);

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    is_needed: watch::Sender<bool>,
}

#[derive(Default)]
struct State {
    programs: Option<Programs>,
    /// It did not work, and will not work later either.
    has_failed: bool,
}

/// Everything ends when this is dropped.
struct Programs {
    /// The link whose count stands for an interface.
    links: Map<u32, u32>,
    counts: Map<u32, u64>,
    approved: Map<u32, u64>,
    ranges: Map<RangeKey, u32>,
    devices: Map<DeviceKey, u64>,
    dropped: Map<u32, u64>,
    gate: OwnedFd,
    /// On which interfaces it is.
    gates: BTreeMap<InterfaceIndex, OwnedFd>,
    /// The ranges that it looks at.
    guarded: Vec<(InterfaceIndex, IpNetwork)>,
    /// The connections it lets packets through for.
    open: BTreeMap<InterfaceIndex, Confirmed>,
    /// What counts lost carriers and remembers devices, as far as this kernel can.
    #[expect(dead_code, reason = "the programs run until it is dropped")]
    functions: Option<Links>,
    /// Lost carriers are counted.
    has_carrier: bool,
    /// Devices are remembered. If not, it has to be told.
    has_learner: bool,
    wifi: Wifi,
}

enum Wifi {
    /// There is no Wi-Fi interface. While somebody counts there, the kernel can't unload the module.
    Unused,
    Counting(#[expect(dead_code, reason = "the programs run until it is dropped")] Links),
    /// It does not work with the module that has these types.
    Failed {
        module: u32,
    },
}

/// An interface that may lead into a local network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    pub interface: InterfaceIndex,
    pub is_wifi: bool,
    /// The link whose carrier counts. `None`: a change can go unnoticed by all of them.
    pub counted: Option<InterfaceIndex>,
}

impl Guard {
    /// Whether there are rules for local networks. Without them there is nothing in the kernel.
    /// What is open now stays guarded until it is closed.
    pub fn set_needed(&self, is_needed: bool) {
        self.0.is_needed.send_if_modified(|current| {
            let changed = *current != is_needed;
            *current = is_needed;
            changed
        });
        if !is_needed {
            self.lock().unload_unused();
        }
    }

    /// How many packets it has stopped on this interface. `None` while it is not there.
    pub fn dropped(&self, interface: InterfaceIndex) -> Option<u64> {
        let state = self.lock();
        state.programs.as_ref()?.dropped.get(interface.0).ok()?
    }

    pub(super) fn is_needed(&self) -> bool {
        *self.0.is_needed.borrow()
    }

    pub(super) fn needed(&self) -> watch::Receiver<bool> {
        self.0.is_needed.subscribe()
    }

    /// The kernel's counts, to be read before looking at which networks these are. An interface
    /// that is missing is not counted by the kernel. Those that are not among `candidates` are
    /// forgotten.
    pub(super) fn counts(&self, candidates: &[Candidate]) -> BTreeMap<InterfaceIndex, u64> {
        let mut state = self.lock();
        if !self.is_needed() {
            return BTreeMap::new();
        }
        let Some(programs) = state.load() else {
            return BTreeMap::new();
        };
        programs.follow(candidates)
    }

    /// Whether this is still the same connection, as far as the kernel counts.
    pub(super) fn is_current(&self, connection: &Confirmed) -> bool {
        let Some(count) = connection.count else {
            return true;
        };
        let state = self.lock();
        let programs = state.programs.as_ref();
        programs.is_some_and(|programs| programs.count(connection.interface) == Some(count))
    }

    /// Let packets for `ranges` through while their connections last, and stop them from then on.
    /// Returns whether the kernel guards all of them. After an error one of them may be blocked.
    pub(super) fn open(&self, ranges: &[(Confirmed, IpNetwork)]) -> io::Result<bool> {
        let mut state = self.lock();
        let Some(programs) = &mut state.programs else {
            return Ok(ranges.is_empty());
        };
        let mut is_guarded = true;
        for (connection, range) in ranges {
            let opened = programs.open(connection, *range);
            if let Err(error) = &opened {
                log::error!("The kernel does not guard a local network: {error}");
                programs.give_up(connection.interface, *range)?;
            }
            is_guarded &= opened.is_ok() && connection.count.is_some();
        }
        Ok(is_guarded)
    }

    /// Stop every packet for the ranges of all other connections, at once.
    pub(super) fn close_all_but(&self, connections: &[Confirmed]) {
        let mut state = self.lock();
        if let Some(programs) = &mut state.programs {
            programs.close_all_but(connections);
        }
    }

    /// The firewall blocks all ranges but these again, so nothing else has to be stopped here.
    pub(super) fn release_all_but(&self, ranges: &[(InterfaceIndex, IpNetwork)]) {
        let mut state = self.lock();
        if let Some(programs) = &mut state.programs {
            programs.release_all_but(ranges);
        }
        if !self.is_needed() {
            state.unload_unused();
        }
    }

    /// Whether a device has told this address during the connection that lasts now.
    pub(super) fn knows(&self, interface: InterfaceIndex, address: [u8; 6]) -> bool {
        let state = self.lock();
        let programs = state.programs.as_ref();
        programs.is_none_or(|programs| programs.knows(interface, address))
    }

    /// Whether [`Self::learn`] has to be called for every device that tells its address.
    pub(super) fn has_to_be_told(&self) -> bool {
        let state = self.lock();
        let programs = state.programs.as_ref();
        programs.is_some_and(|programs| !programs.has_learner)
    }

    /// A device of the connection that is open now has this address.
    pub(super) fn learn(&self, interface: InterfaceIndex, address: [u8; 6]) {
        let state = self.lock();
        if let Some(programs) = &state.programs {
            programs.learn(interface, address);
        }
    }

    /// Every change is complete, so a panic elsewhere is no reason to stop guarding.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn load(&mut self) -> Option<&mut Programs> {
        if self.programs.is_none() && !self.has_failed {
            match Programs::load() {
                Ok(programs) => self.programs = Some(programs),
                Err(error) => {
                    log::warn!("This kernel can't guard local networks: {error}");
                    self.has_failed = true;
                }
            }
        }
        self.programs.as_mut()
    }

    fn unload_unused(&mut self) {
        let is_unused = |programs: &mut Programs| programs.guarded.is_empty();
        self.programs.take_if(is_unused);
    }
}

impl Programs {
    fn load() -> io::Result<Self> {
        let links = Map::new(MapKind::Hash, INTERFACES, "krtek_links")?;
        let counts = Map::new(MapKind::Hash, INTERFACES, "krtek_counts")?;
        let approved = Map::new(MapKind::Hash, INTERFACES, "krtek_approved")?;
        let ranges = Map::new(MapKind::Prefixes, RANGES, "krtek_ranges")?;
        let devices = Map::new(MapKind::Recent, DEVICES, "krtek_devices")?;
        let dropped = Map::new(MapKind::Hash, INTERFACES, "krtek_dropped")?;
        let counted = Counts {
            links: links.descriptor(),
            counts: counts.descriptor(),
        };
        let tables = Tables {
            counts: counted,
            approved: approved.descriptor(),
            ranges: ranges.descriptor(),
            devices: devices.descriptor(),
            dropped: dropped.descriptor(),
        };
        // What the firewall permits them does not depend on the network.
        let free = [DIRECT_CARRIER_MARK, DNS_DIRECT_MARK, EXCLUDED_MARK];
        let gate = gate(tables, free);
        let gate = bpf::load(Place::Leaving, &gate, "krtek_gate", LICENSE)?;

        // The gate needs nothing of this. Without it, Krtek has to tell when it closes.
        let types = kernel_types().unwrap_or_else(|error| {
            log::warn!("This kernel does not describe itself: {error}");
            None
        });
        let kernel = types.as_ref().map(|types| Kernel::new(types, None));
        let explain = |error| log::warn!("This kernel can't guard every local network: {error}");
        let functions = Links::new().map_err(explain).ok();
        let attach = |program: &dyn Fn(Attachment<'_>) -> io::Result<()>| {
            let (Some(kernel), Some(functions)) = (&kernel, &functions) else {
                return false;
            };
            let place = Attachment::new(kernel, None, functions);
            place.and_then(program).map_err(explain).is_ok()
        };
        let has_carrier = attach(&|place| place.count(CARRIER_FUNCTION, &counts));
        let has_learner = attach(&|place| place.learn(NEIGHBOUR_FUNCTION, counted, &devices));
        // The same for devices that ask. Without it they are only known once this machine has asked
        // them, which can take the kernel some seconds.
        attach(&|place| place.learn(QUESTION_FUNCTION, counted, &devices));
        Ok(Programs {
            links,
            counts,
            approved,
            ranges,
            devices,
            dropped,
            gate,
            gates: BTreeMap::new(),
            guarded: vec![],
            open: BTreeMap::new(),
            functions,
            has_carrier,
            has_learner,
            wifi: Wifi::Unused,
        })
    }

    fn follow(&mut self, candidates: &[Candidate]) -> BTreeMap<InterfaceIndex, u64> {
        self.forget_all_but(candidates);
        let counts_wifi = self.follow_wifi(candidates.iter().any(|one| one.is_wifi));
        let mut counts = BTreeMap::new();
        for candidate in candidates {
            let interface = candidate.interface;
            if self
                .open
                .get(&interface)
                .is_some_and(|open| open.count.is_none())
            {
                // It keeps the count of its own until it is closed.
                continue;
            }
            let link = candidate.counted.unwrap_or(interface);
            if let Err(error) = self.start_counting(interface, link) {
                log::warn!(
                    "The kernel does not follow interface {}: {error}",
                    interface.0
                );
                continue;
            }
            let is_counted = match candidate.is_wifi {
                true => counts_wifi,
                false => self.has_carrier && candidate.counted.is_some(),
            };
            if let Some(count) = self.count(interface).filter(|_| is_counted) {
                counts.insert(interface, count);
            }
        }
        counts
    }

    /// Returns whether the kernel counts what happens to Wi-Fi.
    fn follow_wifi(&mut self, is_there: bool) -> bool {
        if !is_there {
            self.wifi = Wifi::Unused;
            return false;
        }
        if matches!(self.wifi, Wifi::Counting(_)) {
            return true;
        }
        let module = bpf::types_of_module(WIFI_MODULE).unwrap_or_else(|error| {
            log::warn!("The types of the kernel's modules can't be read: {error}");
            None
        });
        // Zero: Wi-Fi is not a module, or has no types.
        let id = module.as_ref().map_or(0, |module| module.id);
        if matches!(self.wifi, Wifi::Failed { module } if module == id) {
            return false;
        }
        match count_wifi(module.as_ref(), &self.counts) {
            Ok(functions) => self.wifi = Wifi::Counting(functions),
            Err(error) => {
                log::warn!("This kernel can't guard Wi-Fi networks: {error}");
                self.wifi = Wifi::Failed { module: id };
            }
        }
        matches!(self.wifi, Wifi::Counting(_))
    }

    /// A number is not used again for another interface.
    fn forget_all_but(&mut self, candidates: &[Candidate]) {
        let guarded = &self.guarded;
        let is_used = |interface: u32| {
            // Something is open there. It is closed first.
            guarded.iter().any(|(one, _)| one.0 == interface)
                || candidates.iter().any(|one| one.interface.0 == interface)
        };
        let interfaces = self.links.keys().unwrap_or_default();
        for interface in interfaces.into_iter().filter(|one| !is_used(*one)) {
            self.gates.remove(&InterfaceIndex(interface));
            let _ = self.links.remove(interface);
            for map in [&self.approved, &self.dropped] {
                let _ = map.remove(interface);
            }
        }
        let interfaces = self.links.keys().unwrap_or_default().into_iter();
        let counted: Vec<_> = interfaces.map(|one| self.links.get(one).ok()?).collect();
        let links = self.counts.keys().unwrap_or_default();
        for link in links
            .into_iter()
            .filter(|one| !counted.contains(&Some(*one)))
        {
            let _ = self.counts.remove(link);
        }
    }

    fn count(&self, interface: InterfaceIndex) -> Option<u64> {
        let link = self.links.get(interface.0).ok()??;
        self.counts.get(link).ok()?
    }

    /// The approval comes last, and what is not approved is stopped.
    fn open(&mut self, connection: &Confirmed, range: IpNetwork) -> io::Result<()> {
        let interface = connection.interface;
        if self.count(interface).is_none() {
            self.start_counting(interface, interface)?;
        }
        self.ranges.set(range_key(interface, range), 1)?;
        if !self.guarded.contains(&(interface, range)) {
            self.guarded.push((interface, range));
        }
        if !self.gates.contains_key(&interface) {
            let gate = bpf::attach_to_interface(&self.gate, interface.0)?;
            self.gates.insert(interface, gate);
        }
        if self.open.get(&interface) == Some(connection) {
            return Ok(());
        }
        let count = match connection.count {
            Some(count) => count,
            // The kernel does not notice every change. So at least the devices of the last
            // connection are not known any more. The count is one of its own, because another
            // connection may be counted by the same link.
            None => {
                let count = new_count()?;
                self.links.set(interface.0, interface.0)?;
                self.counts.set(interface.0, count)?;
                count
            }
        };
        self.approved.set(interface.0, count)?;
        self.open.insert(interface, *connection);
        Ok(())
    }

    /// Leave this range to the firewall. A range that the gate knows without an approval is blocked.
    fn give_up(&mut self, interface: InterfaceIndex, range: IpNetwork) -> io::Result<()> {
        self.ranges.remove(range_key(interface, range))?;
        self.guarded
            .retain(|guarded| *guarded != (interface, range));
        Ok(())
    }

    fn start_counting(&self, interface: InterfaceIndex, link: InterfaceIndex) -> io::Result<()> {
        self.counts.set_new(link.0, new_count()?)?;
        self.links.set(interface.0, link.0)?;
        self.dropped.set_new(interface.0, 0)
    }

    fn close_all_but(&mut self, connections: &[Confirmed]) {
        self.open.retain(|interface, connection| {
            if connections.contains(connection) {
                return true;
            }
            if let Err(error) = self.approved.remove(interface.0) {
                log::error!("The kernel does not close a local network: {error}");
            }
            false
        });
    }

    fn release_all_but(&mut self, ranges: &[(InterfaceIndex, IpNetwork)]) {
        self.guarded.retain(|guarded| {
            let key = range_key(guarded.0, guarded.1);
            ranges.contains(guarded) || self.ranges.remove(key).is_err()
        });
    }

    fn knows(&self, interface: InterfaceIndex, address: [u8; 6]) -> bool {
        let known = self.devices.get(device_key(interface, address));
        let count = self.count(interface);
        matches!(known, Ok(Some(known)) if Some(known) == count)
    }

    fn learn(&self, interface: InterfaceIndex, address: [u8; 6]) {
        if let Some(count) = self.count(interface) {
            let _ = self.devices.set(device_key(interface, address), count);
        }
    }
}

fn count_wifi(module: Option<&ModuleTypes>, counts: &Map<u32, u64>) -> io::Result<Links> {
    let types = kernel_types()?.ok_or_else(|| io::Error::other("it does not describe itself"))?;
    let module_types = match module {
        Some(_) => Some(Types::read_module(
            format!("/sys/kernel/btf/{WIFI_MODULE}"),
            &types,
        )?),
        None => None,
    };
    let kernel = Kernel::new(&types, module_types.as_ref());
    let functions = Links::new()?;
    let place = Attachment::new(&kernel, module, &functions)?;
    for name in WIFI_FUNCTIONS {
        place.count(name, counts)?;
    }
    Ok(functions)
}

/// `None` if the kernel was built without them.
fn kernel_types() -> io::Result<Option<Types>> {
    match Types::read("/sys/kernel/btf/vmlinux") {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        types => types.map(Some),
    }
}

/// What it takes to attach a program to a function of this kernel.
struct Attachment<'a> {
    kernel: &'a Kernel<'a>,
    module: Option<&'a ModuleTypes>,
    links: &'a Links,
    offsets: Offsets,
    own: Namespace,
}

impl<'a> Attachment<'a> {
    fn new(
        kernel: &'a Kernel<'a>,
        module: Option<&'a ModuleTypes>,
        links: &'a Links,
    ) -> io::Result<Self> {
        let offset = |structure: &str, field: &str| {
            let offset = kernel.field(structure, field);
            let offset = offset.and_then(|offset| i16::try_from(offset).ok());
            offset.ok_or_else(|| io::Error::other(format!("it has no {structure}.{field}")))
        };
        Ok(Attachment {
            kernel,
            module,
            links,
            offsets: Offsets {
                interface_number: offset("net_device", "ifindex")?,
                interface_namespace: offset("net_device", "nd_net.net")?,
                namespace_cookie: offset("net", "net_cookie")?,
                neighbour_interface: offset("neighbour", "dev")?,
            },
            own: own_namespace()?,
        })
    }

    fn count(&self, name: &str, counts: &Map<u32, u64>) -> io::Result<()> {
        let function = self.kernel.function(name, "net_device");
        let function = function.ok_or_else(|| no_function(name))?;
        let descriptor = counts.descriptor();
        let program = counter(function.argument, self.offsets, self.own, descriptor);
        self.attach(function, name, &program, "krtek_count")
    }

    fn learn(&self, name: &str, counts: Counts, devices: &Map<DeviceKey, u64>) -> io::Result<()> {
        let neighbour = self.kernel.function(name, "neighbour");
        let neighbour = neighbour.map(|one| (one, Interface::OfNeighbour(one.argument)));
        let device = || {
            let device = self.kernel.function(name, "net_device")?;
            Some((device, Interface::OfDevice(device.argument)))
        };
        let address = self.kernel.function_with_argument(name, "lladdr");
        let found = neighbour.or_else(device).zip(address);
        let ((function, interface), address) = found.ok_or_else(|| no_function(name))?;
        let program = learner(
            interface,
            address.argument,
            self.offsets,
            self.own,
            counts,
            devices.descriptor(),
        );
        self.attach(function, name, &program, "krtek_learn")
    }

    fn attach(
        &self,
        function: Function,
        name: &str,
        program: &[bpf::Instruction],
        program_name: &str,
    ) -> io::Result<()> {
        let module = self.module.filter(|_| function.is_in_module);
        let place = Place::Function {
            number: function.number,
            module: module.map(|module| module.descriptor.as_fd()),
        };
        let file = CString::new(name)?;
        let attached = bpf::load(place, program, program_name, LICENSE)
            .and_then(|program| self.links.attach(&program, &file));
        attached.map_err(|error| io::Error::new(error.kind(), format!("{name}: {error}")))
    }
}

fn no_function(name: &str) -> io::Error {
    io::Error::other(format!(
        "it has no function {name} with the expected arguments"
    ))
}

/// The time since boot: a number that was never there before, also not in an earlier life of the guard.
/// Otherwise an old approval or an old device could fit again.
fn new_count() -> io::Result<u64> {
    let since_boot = clock_gettime(ClockId::CLOCK_BOOTTIME)?;
    Ok(Duration::from(since_boot).as_nanos() as u64)
}

/// `SO_NETNS_COOKIE`, since Linux 5.14.
fn own_namespace() -> io::Result<Namespace> {
    const NAMESPACE_COOKIE: libc::c_int = 71;
    let any = socket(
        AddressFamily::Inet,
        SockType::Datagram,
        SockFlag::SOCK_CLOEXEC,
        None,
    )?;
    let mut cookie = 0u64;
    let mut length = size_of::<u64>() as libc::socklen_t;
    // SAFETY: The kernel writes at most `length` bytes to `cookie`.
    let result = unsafe {
        libc::getsockopt(
            any.as_raw_fd(),
            libc::SOL_SOCKET,
            NAMESPACE_COOKIE,
            std::ptr::from_mut(&mut cookie).cast(),
            &raw mut length,
        )
    };
    match result {
        0 => Ok(Namespace(cookie)),
        _ => Err(io::Error::last_os_error()),
    }
}

fn device_key(interface: InterfaceIndex, address: [u8; 6]) -> DeviceKey {
    DeviceKey {
        interface: interface.0,
        address,
        unused: [0; 2],
    }
}

fn range_key(interface: InterfaceIndex, range: IpNetwork) -> RangeKey {
    let mut address = [0; 16];
    let family = match range.network() {
        IpAddr::V4(network) => {
            address[..4].copy_from_slice(&network.octets());
            RangeKey::IPV4
        }
        IpAddr::V6(network) => {
            address = network.octets();
            RangeKey::IPV6
        }
    };
    RangeKey {
        length: RangeKey::BEFORE_ADDRESS + u32::from(range.prefix()),
        interface: interface.0,
        family,
        address,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_written_as_the_program_looks_it_up() {
        let key = |range: &str| range_key(InterfaceIndex(3), range.parse().unwrap());
        let ipv4 = key("192.168.7.0/24");
        assert_eq!((ipv4.length, ipv4.interface), (64 + 24, 3));
        assert_eq!(ipv4.address[..5], [192, 168, 7, 0, 0]);
        let ipv6 = key("fd07::/64");
        assert_eq!(ipv6.length, 64 + 64);
        assert_eq!(ipv6.address[..3], [0xfd, 0x07, 0]);
        // A wide range of one family says nothing about the other.
        assert_ne!(key("0.0.0.0/1").family, key("::/1").family);
    }

    #[test]
    fn nothing_is_loaded_before_it_is_needed() {
        let guard = Guard::default();
        let candidate = Candidate {
            interface: InterfaceIndex(3),
            is_wifi: false,
            counted: Some(InterfaceIndex(3)),
        };
        assert!(guard.counts(&[candidate]).is_empty());
        assert!(guard.lock().programs.is_none() && !guard.lock().has_failed);
        assert_eq!(guard.dropped(InterfaceIndex(3)), None);
    }

    /// Without the kernel's count nobody but Krtek can say that it has ended.
    #[test]
    fn a_counted_connection_ends_with_the_guard() {
        let guard = Guard::default();
        let mut connection = Confirmed {
            interface: InterfaceIndex(3),
            count: None,
            connection: Default::default(),
        };
        let range = "192.168.7.0/24".parse().unwrap();
        assert!(guard.is_current(&connection));
        assert!(!guard.open(&[(connection, range)]).unwrap());
        connection.count = Some(5);
        assert!(!guard.is_current(&connection));
        assert!(guard.open(&[]).unwrap());
    }
}
