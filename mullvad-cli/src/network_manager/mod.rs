//! Krtek as VPN entries of NetworkManager, so that every network menu can show and switch it.
//!
//! An entry is a switch and a lamp. NetworkManager gets no interface, address, route or DNS server,
//! and Krtek does without all of this. This is a process of its own, so that no fault in it can
//! reach the service. `rules` decides everything, the rest here only carries it out.

use self::{
    bus::{Activation, Bus, NetworkManager, News},
    entries::{Key, Repair, Saved, Settings, Stay, Wanted, repairs, settings, wanted},
    orders::{Order, carry_out},
    rules::{Ending, Entry, Id, Input, Output, pause_after},
    writers::{Writers, Writing},
};
use crate::cmds::status::connections::{self, Line};
use anyhow::{Result, bail};
use std::{
    collections::{HashMap, HashSet},
    env, fs, io,
    os::{
        linux::net::SocketAddrExt,
        unix::{
            fs::PermissionsExt,
            net::{SocketAddr, UnixDatagram},
        },
    },
    path::Path,
    time::Duration,
};
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::{
        mpsc::{UnboundedSender, unbounded_channel},
        watch,
    },
    time::{interval, sleep, timeout},
};
use uuid::Uuid;
use zbus::{Connection, message::Sequence, zvariant::OwnedObjectPath};

mod bus;
mod entries;
mod orders;
mod rules;
mod writers;

/// systemd is told this often that the loop still goes round.
const ALIVE: Duration = Duration::from_secs(20);
/// Without an answer of the service for so long, nobody knows what the entries should show.
const LONGEST_SILENCE: Duration = Duration::from_secs(60);
/// NetworkManager may take this long to end the entries when this program stops.
const LAST_ENDS: Duration = Duration::from_secs(3);

/// Everything that happens, in one line.
#[derive(Debug)]
enum Event {
    Krtek(Option<Vec<Wanted>>),
    /// The part that follows the service can't go on.
    KrtekLost(anyhow::Error),
    /// The service has been silent since the line with this number.
    TooLong(u32),
    News(News, Sequence),
    /// All activations in the NetworkManager with this number, as it has answered at the start.
    ActiveRead(u32, Vec<OwnedObjectPath>, Sequence),
    BusLost,
    /// What is saved in the NetworkManager with this number.
    Saved(u32, Vec<Saved>),
    /// Whose activation this is.
    Active(Id, Uuid),
    Repaired(u32, Vec<(Key, Settings)>),
    MayRepair,
    /// For the entry with this number.
    Entry(Key, u32, Input),
    /// This program should end.
    Stop,
    StopNow,
}

/// One entry, and what belongs to it.
struct Slot {
    /// An entry that comes back is another one. What was on its way to the earlier one is not for it.
    number: u32,
    name: String,
    rules: Entry,
    stay: Stay,
    /// Where NetworkManager has it.
    saved: Option<OwnedObjectPath>,
    activations: HashMap<Id, Activation>,
}

struct Program {
    events: UnboundedSender<Event>,
    bus: Bus,
    connection: Connection,
    network_manager: Option<NetworkManager>,
    owner_said: Newest<Sequence>,
    /// How many there have been.
    runs: u32,
    slots: HashMap<Key, Slot>,
    /// How many there have been.
    slot_count: u32,
    /// They stay when an entry goes. Otherwise an order of one that comes back could overtake an old
    /// one.
    orders: HashMap<Key, watch::Sender<Option<Order>>>,
    /// All that there are, also of others.
    active: HashMap<Id, Option<Uuid>>,
    active_said: Newest<Sequence>,
    /// NetworkManager has answered which ones there are.
    is_active_read: bool,
    /// They were there before this program, or can have been.
    before: HashSet<Id>,
    network: Option<OwnedObjectPath>,
    saved: Vec<Saved>,
    /// How NetworkManager has understood what this program wrote.
    written: HashMap<Key, Settings>,
    look: Look,
    writers: Writers,
    is_repairing: bool,
    is_repair_paused: bool,
    repair_tries: u32,
    lines: u32,
    is_silent: bool,
    is_stopping: bool,
}

/// One question after the other, or an old answer could come last.
#[derive(Default)]
struct Look {
    is_running: bool,
    is_old: bool,
}

/// An answer and a signal come here on different ways. What was said earlier doesn't count any more
/// when something later is known.
struct Newest<T>(Option<T>);

impl<T: Copy + PartialOrd> Newest<T> {
    fn is_it(&mut self, said: T) -> bool {
        let is_newest = self.0.is_none_or(|newest| said > newest);
        if is_newest {
            self.0 = Some(said);
        }
        is_newest
    }
}

pub async fn run() -> Result<()> {
    let (events, mut queue) = unbounded_channel();
    let systemd = Systemd::from_environment();
    let mut alive = interval(ALIVE);
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;

    let bus = Bus::default();
    let connection = bus::follow(&bus, events.clone()).await?;
    let to_krtek = events.clone();
    tokio::spawn(async move {
        let tell = |line: &Line| {
            let _ = to_krtek.send(Event::Krtek(entries_for_all(line)));
        };
        let error = connections::follow(tell).await;
        let _ = to_krtek.send(Event::KrtekLost(error));
    });

    let mut program = Program::new(events, bus, connection);
    while !program.is_done() {
        tokio::select! {
            event = queue.recv() => match event {
                Some(event) => program.take(event)?,
                None => bail!("Nothing more can happen"),
            },
            _ = alive.tick() => systemd.iter().for_each(Systemd::tell),
            _ = terminate.recv() => program.take(Event::Stop)?,
            _ = interrupt.recv() => program.take(Event::Stop)?,
        }
    }
    program.delete_all().await;
    Ok(())
}

/// None if only a group may use the service. A menu would be a way around that.
fn entries_for_all(line: &Line) -> Option<Vec<Wanted>> {
    let entries = wanted(line)?;
    match is_service_for_all() {
        Ok(true) => Some(entries),
        _ => Some(vec![]),
    }
}

/// An error if it is not there.
fn is_service_for_all() -> io::Result<bool> {
    may_everybody_write(&mullvad_paths::get_rpc_socket_path())
}

fn may_everybody_write(socket: &Path) -> io::Result<bool> {
    const WRITE_BY_OTHERS: u32 = 0o002;
    Ok(fs::metadata(socket)?.permissions().mode() & WRITE_BY_OTHERS != 0)
}

impl Program {
    fn new(events: UnboundedSender<Event>, bus: Bus, connection: Connection) -> Self {
        Program {
            events,
            bus,
            connection,
            network_manager: None,
            owner_said: Newest(None),
            runs: 0,
            slots: HashMap::new(),
            slot_count: 0,
            orders: HashMap::new(),
            active: HashMap::new(),
            active_said: Newest(None),
            is_active_read: false,
            before: HashSet::new(),
            network: None,
            saved: vec![],
            written: HashMap::new(),
            look: Look::default(),
            writers: Writers::default(),
            is_repairing: false,
            is_repair_paused: false,
            repair_tries: 0,
            lines: 0,
            is_silent: false,
            is_stopping: false,
        }
    }

    fn is_done(&self) -> bool {
        self.is_stopping && (self.slots.is_empty() || self.network_manager.is_none())
    }

    fn take(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Krtek(entries) => self.krtek(entries),
            Event::KrtekLost(error) => return Err(error),
            Event::TooLong(line) => {
                if self.is_silent && self.lines == line {
                    self.retire_all();
                }
            }
            Event::News(news, said) => self.news(news, said),
            Event::ActiveRead(run, paths, said) => {
                if self.is_present(run) {
                    self.active(&paths, said);
                    self.is_active_read = true;
                }
            }
            Event::BusLost => bail!("The connection to the system bus is lost"),
            Event::Saved(run, saved) => {
                if self.is_present(run) {
                    self.saved(saved);
                }
            }
            Event::Active(id, uuid) => {
                if let Some(active) = self.active.get_mut(&id) {
                    *active = Some(uuid);
                    self.seen(id, uuid);
                }
            }
            Event::Repaired(run, written) => {
                self.is_repairing = false;
                if self.is_present(run) {
                    self.written.extend(written);
                    self.look();
                }
            }
            Event::MayRepair => {
                self.is_repair_paused = false;
                if self.needed_repairs().is_empty() {
                    self.repair_tries = 0;
                }
                self.repair();
            }
            Event::Entry(key, number, input) => {
                let slot = self.slots.get(&key);
                if slot.is_some_and(|slot| slot.number == number) {
                    self.step(&key, input);
                }
            }
            Event::Stop => {
                self.is_stopping = true;
                self.retire_all();
                self.later(LAST_ENDS, Event::StopNow);
            }
            Event::StopNow => self.slots.clear(),
        }
        Ok(())
    }

    fn later(&self, pause: Duration, event: Event) {
        let events = self.events.clone();
        tokio::spawn(async move {
            sleep(pause).await;
            let _ = events.send(event);
        });
    }

    fn is_present(&self, run: u32) -> bool {
        (self.network_manager.as_ref()).is_some_and(|present| present.run == run)
    }

    /// While the service is away, the entries stay as they are. It is back soon, mostly.
    fn krtek(&mut self, entries: Option<Vec<Wanted>>) {
        if self.is_stopping {
            return;
        }
        let Some(entries) = entries else {
            if !self.is_silent {
                self.is_silent = true;
                self.later(LONGEST_SILENCE, Event::TooLong(self.lines));
            }
            return;
        };
        self.is_silent = false;
        self.lines = self.lines.wrapping_add(1);
        let keys: HashSet<_> = entries.iter().map(|entry| entry.key.clone()).collect();
        for entry in entries {
            self.is_wanted(entry);
        }
        self.retire(|key| !keys.contains(key));
        self.repair();
    }

    fn is_wanted(&mut self, wanted: Wanted) {
        let Wanted { key, name, krtek } = wanted;
        let is_new = !self.slots.contains_key(&key);
        self.slot_count += u32::from(is_new);
        let number = self.slot_count;
        let slot = (self.slots.entry(key.clone())).or_insert_with(|| Slot {
            number,
            name: String::new(),
            rules: Entry::default(),
            stay: Stay::Wanted,
            saved: None,
            activations: HashMap::new(),
        });
        slot.name = name;
        slot.stay = Stay::Wanted;
        self.step(&key, Input::Krtek(krtek));
        if is_new {
            self.find_saved(&key);
            let uuid = key.uuid();
            let active = self.active.iter();
            let mut active: Vec<_> = active
                .filter(|(_, other)| **other == Some(uuid))
                .map(|(id, _)| *id)
                .collect();
            active.sort();
            for id in active {
                self.seen(id, uuid);
            }
        }
    }

    fn retire_all(&mut self) {
        self.retire(|_| true);
    }

    fn retire(&mut self, is_old: impl Fn(&Key) -> bool) {
        let keys: Vec<_> = self
            .slots
            .keys()
            .filter(|key| is_old(key))
            .cloned()
            .collect();
        for key in keys {
            if let Some(slot) = self.slots.get_mut(&key) {
                slot.stay = Stay::Ending;
            }
            self.take_back_order(&key);
            self.step(&key, Input::Retire);
        }
    }

    fn give_order(&mut self, key: &Key, order: Order) {
        let events = &self.events;
        let sender = self.orders.entry(key.clone()).or_insert_with(|| {
            let (sender, orders) = watch::channel(None);
            let (events, answered) = (events.clone(), key.clone());
            let done = move |order: Order, result| {
                let input = Input::Ordered(order.number, result);
                let _ = events.send(Event::Entry(answered.clone(), order.slot, input));
            };
            tokio::spawn(carry_out(key.clone(), orders, done));
            sender
        });
        sender.send_replace(Some(order));
    }

    fn take_back_order(&self, key: &Key) {
        if let Some(sender) = self.orders.get(key) {
            sender.send_if_modified(|order| order.take().is_some());
        }
    }

    fn news(&mut self, news: News, said: Sequence) {
        match news {
            News::Owner(owner) => {
                if self.owner_said.is_it(said) {
                    self.owner(owner);
                }
            }
            News::Active(sender, paths) => {
                if self.is_owner(&sender) {
                    self.active(&paths, said);
                }
            }
            News::SavedChanged(sender) => {
                if self.is_owner(&sender) {
                    self.look();
                }
            }
            News::Network(sender, network) => {
                if self.is_owner(&sender) {
                    let is_there = network.as_str() != "/";
                    let is_new = self.network.replace(network.clone()) != Some(network);
                    if is_there && is_new {
                        self.step_all(Input::NetworkAppeared);
                    }
                }
            }
        }
    }

    fn is_owner(&self, sender: &str) -> bool {
        (self.network_manager.as_ref()).is_some_and(|present| present.owner == sender)
    }

    fn owner(&mut self, owner: Option<String>) {
        let present = self.network_manager.as_ref();
        if present.map(|present| &present.owner) == owner.as_ref() {
            return;
        }
        if self.network_manager.take().is_some() {
            println!("NetworkManager has ended. Krtek stays as it is.");
            self.active.clear();
            self.saved.clear();
            self.written.clear();
            self.network = None;
            for slot in self.slots.values_mut() {
                slot.saved = None;
            }
            self.step_all(Input::NetworkManagerGone);
        }
        let Some(owner) = owner else {
            return;
        };
        self.runs += 1;
        let network_manager = NetworkManager {
            connection: self.connection.clone(),
            owner,
            run: self.runs,
        };
        self.network_manager = Some(network_manager.clone());
        self.look = Look::default();
        self.look();
        let events = self.events.clone();
        tokio::spawn(async move {
            match network_manager.active().await {
                Ok((paths, said)) => {
                    let _ = events.send(Event::ActiveRead(network_manager.run, paths, said));
                }
                Err(error) => eprintln!("NetworkManager doesn't say what is active: {error}"),
            }
        });
    }

    /// Only the ones that are new have to be asked whose they are.
    fn active(&mut self, paths: &[OwnedObjectPath], said: Sequence) {
        let Some(network_manager) = self.network_manager.clone() else {
            return;
        };
        if !self.active_said.is_it(said) {
            return;
        }
        let run = network_manager.run;
        let ids: HashSet<_> = paths.iter().filter_map(|path| bus::id(run, path)).collect();
        self.active.retain(|id, _| ids.contains(id));
        for id in ids {
            if self.active.contains_key(&id) {
                continue;
            }
            self.active.insert(id, None);
            // An earlier run of the program can have started what is there at the start, and without
            // any word of Krtek yet, this one has started nothing.
            if run == 1 && (self.lines == 0 || !self.is_active_read) {
                self.before.insert(id);
            }
            let (events, network_manager) = (self.events.clone(), network_manager.clone());
            tokio::spawn(async move {
                if let Some(uuid) = network_manager.uuid_of_active(id).await {
                    let _ = events.send(Event::Active(id, uuid));
                }
            });
        }
    }

    fn seen(&mut self, id: Id, uuid: Uuid) {
        let key = self.slots.keys().find(|key| key.uuid() == uuid).cloned();
        if let Some(key) = key {
            let is_certain = !self.before.contains(&id);
            self.step(&key, Input::Seen { id, is_certain });
        }
    }

    /// At what is saved in NetworkManager.
    fn look(&mut self) {
        let Some(network_manager) = self.network_manager.clone() else {
            return;
        };
        if self.look.is_running {
            self.look.is_old = true;
            return;
        }
        self.look.is_running = true;
        let events = self.events.clone();
        tokio::spawn(async move {
            let saved = network_manager.saved().await.unwrap_or_else(|error| {
                eprintln!("NetworkManager doesn't list its connections: {error}");
                vec![]
            });
            let _ = events.send(Event::Saved(network_manager.run, saved));
        });
    }

    fn saved(&mut self, saved: Vec<Saved>) {
        self.look.is_running = false;
        self.saved = saved;
        let keys: Vec<_> = self.slots.keys().cloned().collect();
        for key in keys {
            self.find_saved(&key);
        }
        if std::mem::take(&mut self.look.is_old) {
            self.look();
        } else {
            self.repair();
        }
    }

    fn find_saved(&mut self, key: &Key) {
        let uuid = Some(key.uuid());
        let saved = self.saved.iter().find(|saved| saved.uuid == uuid);
        let path = saved.map(|saved| saved.path.clone());
        if let Some(slot) = self.slots.get_mut(key) {
            slot.saved = path;
            let is_saved = slot.saved.is_some();
            self.step(key, Input::Saved(is_saved));
        }
    }

    fn needed_repairs(&self) -> Vec<Repair> {
        repairs(&self.saved, &self.names(), &self.written)
    }

    fn names(&self) -> HashMap<Key, (String, Stay)> {
        let slots = self.slots.iter();
        slots
            .map(|(key, slot)| (key.clone(), (slot.name.clone(), slot.stay)))
            .collect()
    }

    /// Brings the saved connections to what Krtek has. Not before Krtek has said what it has, and
    /// with growing pauses if somebody changes them again and again.
    fn repair(&mut self) {
        let Some(network_manager) = self.network_manager.clone() else {
            return;
        };
        // At the end all go. After a look and after a pause this is called again.
        let has_to_wait = self.is_repairing || self.is_repair_paused || self.look.is_running;
        if self.lines == 0 || self.is_stopping || has_to_wait {
            return;
        }
        let repairs = self.needed_repairs();
        if repairs.is_empty() {
            return;
        }
        self.is_repairing = true;
        self.is_repair_paused = true;
        self.later(pause_after(self.repair_tries), Event::MayRepair);
        self.repair_tries += 1;
        let (events, names) = (self.events.clone(), self.names());
        self.writers.start(|writing| async move {
            let run = network_manager.run;
            let written = repair_all(&network_manager, &writing, repairs, &names).await;
            let _ = events.send(Event::Repaired(run, written));
        });
    }

    fn step_all(&mut self, input: Input) {
        let keys: Vec<_> = self.slots.keys().cloned().collect();
        for key in keys {
            self.step(&key, input);
        }
    }

    fn step(&mut self, key: &Key, input: Input) {
        let Some(slot) = self.slots.get_mut(key) else {
            return;
        };
        for output in slot.rules.step(input) {
            self.carry_out(key, output);
        }
    }

    fn carry_out(&mut self, key: &Key, output: Output) {
        let Some(slot) = self.slots.get_mut(key) else {
            return;
        };
        let number = slot.number;
        let (events, answered) = (self.events.clone(), key.clone());
        let answer = move |input| {
            let _ = events.send(Event::Entry(answered.clone(), number, input));
        };
        match output {
            Output::Adopt(id) => {
                if let Some(present) = &self.network_manager {
                    let (bus, owner) = (self.bus.clone(), present.owner.clone());
                    let activation = Activation::new(bus, id, owner, answer);
                    slot.activations.insert(id, activation);
                }
            }
            Output::Drop(id) => {
                slot.activations.remove(&id);
            }
            Output::Show(id, show) => {
                if let Some(activation) = slot.activations.get(&id) {
                    activation.show(show);
                }
            }
            Output::Start(start) => {
                let present = self.network_manager.clone();
                let saved = slot.saved.clone();
                let name = key.describe();
                tokio::spawn(async move {
                    let started = match present.zip(saved) {
                        Some((present, saved)) => present.start(&saved).await,
                        None => Err(anyhow::anyhow!("it is not there")),
                    };
                    let started = started.map_err(|error| {
                        println!("The entry for {name} can't be started now: {error}");
                    });
                    answer(Input::StartAnswered(start, started));
                });
            }
            Output::End(id) => {
                let present = self.network_manager.clone();
                tokio::spawn(async move {
                    if let Some(present) = present
                        && present.end(id).await.is_err()
                    {
                        answer(Input::EndRefused(id));
                    }
                });
            }
            Output::Switch { number: order, on } => {
                let what = if on { "on" } else { "off" };
                println!("Switched {what} in a menu: {}", key.describe());
                self.give_order(key, Order::new(number, order, on));
            }
            Output::Wait(timer, pause) => {
                let event = Event::Entry(key.clone(), number, Input::Timer(timer));
                self.later(pause, event);
            }
            Output::KeptOn(ending) => {
                let how = match ending {
                    Some(Ending::Signal { state, reason }) => format!("{state}, {reason}"),
                    Some(Ending::Missed) => "missed".to_owned(),
                    None => "none".to_owned(),
                };
                let name = key.describe();
                println!("NetworkManager has ended the entry for {name} ({how}). Krtek stays on.");
            }
            Output::Delete => {
                self.slots.remove(key);
                self.repair();
            }
        }
    }

    /// Nobody would keep the entries up to date any more.
    async fn delete_all(self) {
        let Some(network_manager) = self.network_manager else {
            return;
        };
        let delete = async {
            let writing = self.writers.finish().await;
            for saved in network_manager.saved().await.unwrap_or_default() {
                let _ = network_manager.delete(&writing, &saved.path).await;
            }
        };
        if timeout(LAST_ENDS, delete).await.is_err() {
            eprintln!("NetworkManager doesn't answer. It keeps the entries.");
        }
    }
}

/// What NetworkManager made of the settings that were written.
async fn repair_all(
    network_manager: &NetworkManager,
    writing: &Writing,
    repairs: Vec<Repair>,
    names: &HashMap<Key, (String, Stay)>,
) -> Vec<(Key, Settings)> {
    let right = |key: &Key| {
        let name = names.get(key).map(|(name, _)| name.as_str());
        settings(name.unwrap_or_default(), key.uuid())
    };
    let mut changed = vec![];
    for repair in repairs {
        let result = match repair {
            Repair::Add(key) => {
                let added = network_manager.add(writing, &right(&key)).await;
                added.map(|_| changed.push(key))
            }
            Repair::Update(key, path) => {
                let updated = network_manager.update(writing, &path, &right(&key)).await;
                updated.map(|()| changed.push(key))
            }
            Repair::Delete(path) => network_manager.delete(writing, &path).await,
        };
        if let Err(error) = result {
            eprintln!("NetworkManager refuses a change of an entry: {error}");
        }
    }
    let saved = network_manager.saved().await.unwrap_or_default();
    let written = saved.into_iter().filter_map(|saved| {
        let key = changed.iter().find(|key| saved.uuid == Some(key.uuid()))?;
        Some((key.clone(), saved.settings))
    });
    written.collect()
}

/// Tells systemd that this program doesn't hang. A click would be lost then.
struct Systemd(UnixDatagram);

impl Systemd {
    fn from_environment() -> Option<Self> {
        let systemd = Self::at(&env::var("NOTIFY_SOCKET").ok()?);
        let failed = |error: &io::Error| eprintln!("systemd can't be told anything: {error}");
        systemd.inspect_err(failed).ok()
    }

    /// `address` is a path, or a name after `@`.
    fn at(address: &str) -> io::Result<Self> {
        let address = match address.strip_prefix('@') {
            Some(name) => SocketAddr::from_abstract_name(name)?,
            None => SocketAddr::from_pathname(address)?,
        };
        let socket = UnixDatagram::unbound()?;
        socket.connect_addr(&address)?;
        socket.set_nonblocking(true)?;
        Ok(Systemd(socket))
    }

    fn tell(&self) {
        let _ = self.0.send(b"WATCHDOG=1");
    }
}

#[cfg(test)]
mod tests;
