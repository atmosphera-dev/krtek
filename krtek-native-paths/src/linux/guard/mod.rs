//! Closes local networks inside the kernel, before a packet can get into the next one.
//!
//! Whoever notices a change by the kernel's messages is told after it has happened. So the kernel
//! counts each step towards another connection itself, before anything is sent there. Another
//! program looks at each packet that leaves over the interface: to a local range it only passes
//! while the count is the one that was approved. Krtek reads the count first, and then finds out
//! which network it is. A connection that nobody has looked at is never open.
//!
//! Attaching a program to a function of the kernel can take minutes, and so can taking it off: see
//! [`Links`]. So a thread of its own attaches them, while nobody holds the lock, and they stay when
//! nobody needs them for a while. What the kernel does not count yet stays closed.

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
    Counts, DeviceKey, IS_ON, Interface, LICENSE, Namespace, Offsets, RangeKey, Tables, counter,
    gate, learner,
};
use std::{
    collections::BTreeMap,
    ffi::CString,
    io,
    net::IpAddr,
    os::fd::{AsFd, AsRawFd, OwnedFd},
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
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
    demand: watch::Sender<Demand>,
}

/// What a look at the networks depends on. Whenever it is another one, it is time for a new look.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Demand {
    is_needed: bool,
    /// How often a thread has finished attaching something.
    attached: u64,
}

#[derive(Default)]
enum State {
    /// Nobody has needed them yet.
    #[default]
    Unused,
    /// A thread is at it.
    Loading,
    /// They stay, also while nobody needs them: then they have nothing to look at.
    Loaded(Box<Programs>),
    /// It did not work, and will not work later either.
    Failed,
}

/// What the kernel has counted when a look at the networks began.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Counted {
    counts: BTreeMap<InterfaceIndex, u64>,
    awaited: Vec<InterfaceIndex>,
}

impl Counted {
    /// `None`: the kernel does not count there, or not yet.
    pub(super) fn count(&self, interface: InterfaceIndex) -> Option<u64> {
        self.counts.get(&interface).copied()
    }

    /// It is not known yet whether the kernel can count there.
    pub(super) fn is_awaited(&self, interface: InterfaceIndex) -> bool {
        self.awaited.contains(&interface)
    }
}

/// Everything ends when this is dropped.
struct Programs {
    /// The link whose count stands for an interface.
    links: Map<u32, u32>,
    counts: Arc<Map<u32, u64>>,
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
    /// A thread is at it.
    Attaching,
    Counting(#[expect(dead_code, reason = "the programs run until it is dropped")] Switched),
    /// It does not work with the module that has these types.
    Failed {
        module: u32,
    },
}

/// Programs that count nothing any more from the moment when this is dropped. The kernel can take them off
/// much later. If one of them can't be attached, the others would go on counting until then, and close a
/// network that is open without a count.
struct Switched {
    functions: Links,
    is_on: Map<u32, u32>,
}

impl Switched {
    fn new() -> io::Result<Self> {
        let is_on = Map::new(MapKind::Hash, 1, "krtek_is_on")?;
        is_on.set(IS_ON, 1)?;
        Ok(Switched {
            functions: Links::new()?,
            is_on,
        })
    }
}

impl Drop for Switched {
    fn drop(&mut self) {
        if let Err(error) = self.is_on.remove(IS_ON) {
            log::error!("The kernel goes on counting for a while: {error}");
        }
    }
}

/// What to do about the programs for Wi-Fi.
#[derive(Debug, PartialEq, Eq)]
enum WifiStep {
    Nothing,
    Attach,
    TakeOff,
}

impl Wifi {
    /// `has_interfaces`: also those that are not connected. Otherwise each new connection would have
    /// to wait for the programs of its own. `module`: the one with the types, zero if there is none.
    fn next_step(
        &self,
        is_needed: bool,
        has_interfaces: bool,
        module: impl FnOnce() -> u32,
    ) -> WifiStep {
        match self {
            // What a thread is attaching is looked at when it is done.
            Self::Attaching => WifiStep::Nothing,
            Self::Unused | Self::Failed { .. } if !is_needed => WifiStep::Nothing,
            Self::Unused if has_interfaces => WifiStep::Attach,
            Self::Failed { module: failed } if has_interfaces && *failed != module() => {
                WifiStep::Attach
            }
            Self::Counting(_) | Self::Failed { .. } if !has_interfaces => WifiStep::TakeOff,
            Self::Unused | Self::Counting(_) | Self::Failed { .. } => WifiStep::Nothing,
        }
    }

    /// `None`: that is not known yet.
    fn can_count(&self) -> Option<bool> {
        match self {
            Self::Unused | Self::Attaching => None,
            Self::Counting(_) => Some(true),
            Self::Failed { .. } => Some(false),
        }
    }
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
    /// Whether there are rules for local networks. Before that there is nothing in the kernel, and
    /// afterwards no interface is followed. What is open now stays guarded until it is closed.
    pub fn set_needed(&self, is_needed: bool) {
        self.0.demand.send_if_modified(|current| {
            let changed = current.is_needed != is_needed;
            current.is_needed = is_needed;
            changed
        });
        if !is_needed {
            self.lock().rest_if_unused();
        }
    }

    /// How many packets it has stopped on this interface. `None` while it is not there.
    pub fn dropped(&self, interface: InterfaceIndex) -> Option<u64> {
        let state = self.lock();
        state.programs()?.dropped.get(interface.0).ok()?
    }

    pub(super) fn is_needed(&self) -> bool {
        self.0.demand.borrow().is_needed
    }

    pub(super) fn demand(&self) -> watch::Receiver<Demand> {
        self.0.demand.subscribe()
    }

    /// The kernel's counts, to be read before looking at which networks these are. Those that are not
    /// among `candidates` are forgotten.
    ///
    /// `None` while nobody needs them, or while the programs are still being loaded. This does not wait
    /// for that: [`Self::demand`] changes then.
    pub(super) fn counts(&self, candidates: &[Candidate], has_wifi: bool) -> Option<Counted> {
        let mut state = self.lock();
        let is_needed = self.is_needed();
        if is_needed && matches!(*state, State::Unused) && self.load() {
            *state = State::Loading;
        }
        if let State::Loaded(programs) = &mut *state {
            self.follow_wifi(programs, is_needed, has_wifi);
        }
        match &mut *state {
            _ if !is_needed => None,
            State::Unused | State::Loading => None,
            State::Loaded(programs) => Some(programs.follow(candidates)),
            State::Failed => Some(Counted::default()),
        }
    }

    /// Returns whether a thread does it now.
    fn load(&self) -> bool {
        self.in_a_thread(Programs::load, |state, loaded| {
            *state = match loaded {
                Ok(programs) => State::Loaded(Box::new(programs)),
                Err(error) => {
                    log::warn!("This kernel can't guard local networks: {error}");
                    State::Failed
                }
            };
        })
    }

    fn follow_wifi(&self, programs: &mut Programs, is_needed: bool, has_interfaces: bool) {
        let module = || number_of(types_of_wifi().as_ref());
        match programs.wifi.next_step(is_needed, has_interfaces, module) {
            WifiStep::Nothing => (),
            WifiStep::TakeOff => programs.wifi = Wifi::Unused,
            WifiStep::Attach => {
                let counts = programs.counts.clone();
                let is_started = self.in_a_thread(
                    move || attach_to_wifi(&counts),
                    |state, wifi| {
                        if let State::Loaded(programs) = state {
                            programs.wifi = wifi;
                        }
                    },
                );
                if is_started {
                    programs.wifi = Wifi::Attaching;
                }
            }
        }
    }

    /// Do `work`, which may wait in the kernel for minutes, while nobody holds the lock. Nobody waits
    /// for it either, so the runtime can end before it.
    fn in_a_thread<T>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
        finish: impl FnOnce(&mut State, T) + Send + 'static,
    ) -> bool {
        let shared = Arc::downgrade(&self.0);
        let run = move || {
            let done = work();
            if let Some(shared) = Weak::upgrade(&shared) {
                let guard = Guard(shared);
                finish(&mut guard.lock(), done);
                guard.0.demand.send_modify(|demand| demand.attached += 1);
            }
        };
        let thread = std::thread::Builder::new().name("krtek-guard".into());
        let started = thread.spawn(run);
        if let Err(error) = &started {
            log::error!("Local networks stay closed, there is no thread to guard them: {error}");
        }
        started.is_ok()
    }

    /// Whether this is still the same connection, as far as the kernel counts.
    pub(super) fn is_current(&self, connection: &Confirmed) -> bool {
        let Some(count) = connection.count else {
            return true;
        };
        let state = self.lock();
        let programs = state.programs();
        programs.is_some_and(|programs| programs.count(connection.interface) == Some(count))
    }

    /// Let packets for `ranges` through while their connections last, and stop them from then on.
    /// Returns whether the kernel guards all of them. After an error one of them may be blocked.
    pub(super) fn open(&self, ranges: &[(Confirmed, IpNetwork)]) -> io::Result<bool> {
        let mut state = self.lock();
        let programs = match &mut *state {
            State::Loaded(programs) => programs,
            // Nobody can say yet that it will be unguarded.
            State::Loading if !ranges.is_empty() => {
                return Err(io::Error::other("the kernel is not ready to guard it"));
            }
            State::Unused | State::Loading | State::Failed => return Ok(ranges.is_empty()),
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
        if let State::Loaded(programs) = &mut *self.lock() {
            programs.close_all_but(connections);
        }
    }

    /// The firewall blocks all ranges but these again, so nothing else has to be stopped here.
    pub(super) fn release_all_but(&self, ranges: &[(InterfaceIndex, IpNetwork)]) {
        let mut state = self.lock();
        if let State::Loaded(programs) = &mut *state {
            programs.release_all_but(ranges);
        }
        if !self.is_needed() {
            state.rest_if_unused();
        }
    }

    /// Whether a device has told this address during the connection that lasts now.
    pub(super) fn knows(&self, interface: InterfaceIndex, address: [u8; 6]) -> bool {
        let state = self.lock();
        let programs = state.programs();
        programs.is_none_or(|programs| programs.knows(interface, address))
    }

    /// Whether [`Self::learn`] has to be called for every device that tells its address.
    pub(super) fn has_to_be_told(&self) -> bool {
        let state = self.lock();
        let programs = state.programs();
        programs.is_some_and(|programs| !programs.has_learner)
    }

    /// A device of the connection that is open now has this address.
    pub(super) fn learn(&self, interface: InterfaceIndex, address: [u8; 6]) {
        let state = self.lock();
        if let Some(programs) = state.programs() {
            programs.learn(interface, address);
        }
    }

    /// Every change is complete, so a panic elsewhere is no reason to stop guarding.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn programs(&self) -> Option<&Programs> {
        match self {
            Self::Loaded(programs) => Some(programs),
            Self::Unused | Self::Loading | Self::Failed => None,
        }
    }

    /// Follow nothing any more, unless something is still open. The programs at the kernel's functions
    /// stay: taking them off and attaching them again is what takes long.
    fn rest_if_unused(&mut self) {
        if let Self::Loaded(programs) = self
            && programs.guarded.is_empty()
        {
            programs.close_all_but(&[]);
            programs.forget_all_but(&[]);
        }
    }
}

impl Programs {
    fn load() -> io::Result<Self> {
        let links = Map::new(MapKind::Hash, INTERFACES, "krtek_links")?;
        let counts = Arc::new(Map::new(MapKind::Hash, INTERFACES, "krtek_counts")?);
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
        let has_carrier = attach(&|place| place.count(CARRIER_FUNCTION, &counts, None));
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

    fn follow(&mut self, candidates: &[Candidate]) -> Counted {
        self.forget_all_but(candidates);
        let counts_wifi = self.wifi.can_count();
        let mut counted = Counted::default();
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
                false => Some(self.has_carrier && candidate.counted.is_some()),
            };
            match is_counted {
                None => counted.awaited.push(interface),
                Some(true) => counted
                    .counts
                    .extend(self.count(interface).map(|count| (interface, count))),
                Some(false) => (),
            }
        }
        counted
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

fn types_of_wifi() -> Option<ModuleTypes> {
    bpf::types_of_module(WIFI_MODULE).unwrap_or_else(|error| {
        log::warn!("The types of the kernel's modules can't be read: {error}");
        None
    })
}

/// Zero: Wi-Fi is not a module, or has no types.
fn number_of(module: Option<&ModuleTypes>) -> u32 {
    module.map_or(0, |module| module.id)
}

fn attach_to_wifi(counts: &Map<u32, u64>) -> Wifi {
    let module = types_of_wifi();
    match count_wifi(module.as_ref(), counts) {
        Ok(functions) => Wifi::Counting(functions),
        Err(error) => {
            log::warn!("This kernel can't guard Wi-Fi networks: {error}");
            Wifi::Failed {
                module: number_of(module.as_ref()),
            }
        }
    }
}

fn count_wifi(module: Option<&ModuleTypes>, counts: &Map<u32, u64>) -> io::Result<Switched> {
    let types = kernel_types()?.ok_or_else(|| io::Error::other("it does not describe itself"))?;
    let module_types = match module {
        Some(_) => Some(Types::read_module(
            format!("/sys/kernel/btf/{WIFI_MODULE}"),
            &types,
        )?),
        None => None,
    };
    let kernel = Kernel::new(&types, module_types.as_ref());
    let programs = Switched::new()?;
    let place = Attachment::new(&kernel, module, &programs.functions)?;
    for name in WIFI_FUNCTIONS {
        place.count(name, counts, Some(&programs.is_on))?;
    }
    Ok(programs)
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

    fn count(
        &self,
        name: &str,
        counts: &Map<u32, u64>,
        is_on: Option<&Map<u32, u32>>,
    ) -> io::Result<()> {
        let function = self.kernel.function(name, "net_device");
        let function = function.ok_or_else(|| no_function(name))?;
        let descriptor = counts.descriptor();
        let is_on = is_on.map(Map::descriptor);
        let program = counter(function.argument, self.offsets, self.own, descriptor, is_on);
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
        assert_eq!(guard.counts(&[candidate], true), None);
        assert!(matches!(*guard.lock(), State::Unused));
        assert_eq!(guard.dropped(InterfaceIndex(3)), None);
    }

    /// Taking programs off and attaching them again is what can take the kernel minutes.
    #[test]
    fn programs_for_wifi_stay_as_long_as_there_is_an_interface() {
        use WifiStep::{Attach, Nothing, TakeOff};
        let nothing = || std::fs::File::open("/dev/null").unwrap().into();
        let programs = || Switched {
            functions: Links { files: nothing() },
            is_on: Map::of(nothing()),
        };
        let failed = || Wifi::Failed { module: 7 };
        for (wifi, is_needed, has_interfaces, module, expected) in [
            (Wifi::Unused, true, false, 7, Nothing),
            (Wifi::Unused, true, true, 7, Attach),
            (Wifi::Unused, false, true, 7, Nothing),
            (Wifi::Attaching, true, true, 7, Nothing),
            (Wifi::Attaching, true, false, 7, Nothing),
            (Wifi::Counting(programs()), true, true, 7, Nothing),
            (Wifi::Counting(programs()), false, true, 7, Nothing),
            (Wifi::Counting(programs()), true, false, 7, TakeOff),
            (Wifi::Counting(programs()), false, false, 7, TakeOff),
            (failed(), true, true, 7, Nothing),
            (failed(), true, true, 8, Attach),
            (failed(), false, true, 8, Nothing),
            (failed(), true, false, 7, TakeOff),
        ] {
            let step = wifi.next_step(is_needed, has_interfaces, || module);
            assert_eq!(step, expected, "{is_needed} {has_interfaces} {module}");
        }
        // Nobody may take it for a network that the kernel can't guard.
        assert_eq!(Wifi::Unused.can_count(), None);
        assert_eq!(Wifi::Attaching.can_count(), None);
        assert_eq!(Wifi::Counting(programs()).can_count(), Some(true));
        assert_eq!(failed().can_count(), Some(false));
    }

    #[test]
    fn nothing_is_opened_and_nobody_waits_while_the_programs_are_loaded() {
        let guard = Guard::default();
        guard.set_needed(true);
        *guard.lock() = State::Loading;
        let connection = Confirmed {
            interface: InterfaceIndex(3),
            count: None,
            connection: Default::default(),
        };
        assert_eq!(guard.counts(&[], true), None);
        let range = "192.168.7.0/24".parse().unwrap();
        assert!(guard.open(&[(connection, range)]).is_err());
        assert!(guard.open(&[]).unwrap());
    }

    fn ip(arguments: &str) {
        let done = std::process::Command::new("ip")
            .args(arguments.split(' '))
            .status();
        assert!(done.unwrap().success(), "ip {arguments}");
    }

    /// The kernel can take them off much later.
    #[test]
    #[ignore = "needs root in a disposable machine"]
    fn programs_that_were_given_up_count_nothing_any_more() {
        nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNET).expect("needs root");
        ip("link add one type veth peer name other");
        ip("link set one up");
        ip("link set other up");
        let link = nix::net::if_::if_nametoindex("one").unwrap();
        let counts = Map::new(MapKind::Hash, 1, "krtek_counts").unwrap();
        counts.set(link, 0u64).unwrap();
        let lose_carrier = || {
            ip("link set other down");
            ip("link set other up");
            counts.get(link).unwrap().unwrap()
        };

        let types = kernel_types().unwrap().unwrap();
        let kernel = Kernel::new(&types, None);
        let programs = Switched::new().unwrap();
        let place = Attachment::new(&kernel, None, &programs.functions).unwrap();
        let attach = |name| place.count(name, &counts, Some(&programs.is_on));
        attach(CARRIER_FUNCTION).unwrap();
        assert!(attach("no_such_function").is_err());
        assert_eq!(lose_carrier(), 1);

        // As long as this is there, the kernel leaves them on.
        let _files = programs.functions.files.try_clone().unwrap();
        drop(programs);
        assert_eq!(lose_carrier(), 1);
    }

    /// The lock is free meanwhile, and whoever follows the networks is told at the end.
    #[test]
    fn a_thread_that_works_for_long_keeps_nobody_waiting() {
        let guard = Guard::default();
        let mut demand = guard.demand();
        let (end, is_to_end) = std::sync::mpsc::channel::<()>();
        let has_started = guard.in_a_thread(
            move || is_to_end.recv().is_ok(),
            |state, was_told| {
                assert!(was_told);
                *state = State::Failed;
            },
        );
        assert!(has_started);
        assert!(matches!(*guard.lock(), State::Unused));
        assert!(!demand.has_changed().unwrap());
        end.send(()).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread().build();
        runtime.unwrap().block_on(demand.changed()).unwrap();
        assert!(matches!(*guard.lock(), State::Failed));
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
