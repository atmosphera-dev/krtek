//! NetworkManager on the bus.
//!
//! It tells by a signal why an activation ends, and then calls "Disconnect", which has no reason in
//! it. So both have to be read in the order in which they were sent: from one stream of messages,
//! by one reader that waits for nothing but the next message.

use super::{
    Event,
    entries::{SERVICE, Saved, Settings, forget_use},
    rules::{Call, Id, Input, Refusal, Show},
    writers::Writing,
};
use anyhow::{Context, Result, bail, ensure};
use futures::StreamExt;
use std::{collections::HashMap, time::Duration};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use uuid::Uuid;
use zbus::{
    Connection, Message, MessageStream,
    connection::Builder,
    message::{Flags, Sequence, Type},
    zvariant::{DynamicType, ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

const NETWORK_MANAGER: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const SAVED: &str = "/org/freedesktop/NetworkManager/Settings";
const SAVED_ALL: &str = "org.freedesktop.NetworkManager.Settings";
const SAVED_ONE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const ACTIVE_PATH: &str = "/org/freedesktop/NetworkManager/ActiveConnection/";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const BUS: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";

/// Where NetworkManager calls the program behind a VPN.
const PLUGIN: &str = "org.freedesktop.NetworkManager.VPN.Plugin";
const PLUGIN_PATH: &str = "/org/freedesktop/NetworkManager/VPN/Plugin";

/// States of `NMVpnServiceState`.
const STARTING: u32 = 3;
const STARTED: u32 = 4;
const STOPPED: u32 = 6;
/// Of `NMVpnPluginFailure`.
const LOGIN_FAILED: u32 = 0;
const CONNECT_FAILED: u32 = 1;

/// Flags of `AddConnection2` and `Update2`: only in memory, and a file on the disk goes.
const ADD_IN_MEMORY: u32 = 0x2;
const KEEP_ONLY_IN_MEMORY: u32 = 0x8;

/// NetworkManager still looks at the name after the last call.
const LINGER: Duration = Duration::from_secs(1);

/// What the bus says about NetworkManager as a whole.
#[derive(Debug)]
pub(super) enum News {
    /// Who has its name now. It is never started by this program: calls only go to that owner.
    Owner(Option<String>),
    /// All activations that there are. With the owner, as all of these.
    Active(String, Vec<OwnedObjectPath>),
    SavedChanged(String),
    /// The network that is used for the internet.
    Network(String, OwnedObjectPath),
}

/// An activation has the number that NetworkManager gave it. It counts from 1 after each start, so
/// `run` makes the later one the higher one.
pub(super) fn id(run: u32, path: &str) -> Option<Id> {
    let number: u32 = path.strip_prefix(ACTIVE_PATH)?.parse().ok()?;
    Some(Id((u64::from(run) << 32) | u64::from(number)))
}

fn active_path(id: Id) -> String {
    format!("{ACTIVE_PATH}{}", id.0 & u64::from(u32::MAX))
}

/// The bus of the system, or one with this address.
#[derive(Clone, Default)]
pub(super) struct Bus(Option<String>);

impl Bus {
    async fn connect(&self) -> zbus::Result<Connection> {
        match &self.0 {
            Some(address) => Builder::address(address.as_str())?.build().await,
            None => Connection::system().await,
        }
    }
}

/// Everything about NetworkManager as a whole comes from this connection. Each word has its place among
/// the messages, because an answer and a signal can overtake each other on the way to the program.
pub(super) async fn follow(bus: &Bus, events: UnboundedSender<Event>) -> Result<Connection> {
    let connection = bus.connect().await;
    let connection = connection.context("The system bus can't be reached")?;
    be_the_only_one(&connection).await?;
    let mut messages = MessageStream::from(&connection);
    let news = events.clone();
    tokio::spawn(async move {
        while let Some(Ok(message)) = messages.next().await {
            for what in news_of(&message) {
                let _ = news.send(Event::News(what, message.recv_position()));
            }
        }
        let _ = news.send(Event::BusLost);
    });
    for rule in [
        owner_rule(),
        format!(
            "type='signal',sender='{NETWORK_MANAGER}',path='{ROOT}',interface='{PROPERTIES}',\
             member='PropertiesChanged',arg0='{NETWORK_MANAGER}'"
        ),
        format!("type='signal',sender='{NETWORK_MANAGER}',path='{SAVED}',interface='{SAVED_ALL}'"),
        updated_rule(),
    ] {
        let subscribed = connection
            .call_method(Some(BUS), BUS_PATH, Some(BUS), "AddMatch", &rule)
            .await;
        subscribed.context("The bus refuses a subscription")?;
    }
    let owner = connection
        .call_method(
            Some(BUS),
            BUS_PATH,
            Some(BUS),
            "GetNameOwner",
            &NETWORK_MANAGER,
        )
        .await;
    let (owner, at) = match owner {
        Ok(answer) => (answer.body().deserialize().ok(), answer.recv_position()),
        // It is not running.
        Err(zbus::Error::MethodError(_, _, answer)) => (None, answer.recv_position()),
        Err(error) => bail!("The system bus doesn't answer: {error}"),
    };
    let _ = events.send(Event::News(News::Owner(owner), at));
    Ok(connection)
}

/// Two of these would fight over the entries. Only root can have the name.
async fn be_the_only_one(connection: &Connection) -> Result<()> {
    const DO_NOT_QUEUE: u32 = 4;
    const IS_OWNER: u32 = 1;
    let body = (SERVICE, DO_NOT_QUEUE);
    let answer = connection
        .call_method(Some(BUS), BUS_PATH, Some(BUS), "RequestName", &body)
        .await;
    let answer = answer.context("Only krtek-network-manager.service can do this")?;
    let answer: u32 = answer.body().deserialize()?;
    ensure!(
        answer == IS_OWNER,
        "krtek-network-manager.service runs already"
    );
    Ok(())
}

fn owner_rule() -> String {
    format!(
        "type='signal',sender='{BUS}',path='{BUS_PATH}',interface='{BUS}',\
         member='NameOwnerChanged',arg0='{NETWORK_MANAGER}'"
    )
}

/// `Conversation` needs it, too.
fn updated_rule() -> String {
    format!(
        "type='signal',sender='{NETWORK_MANAGER}',path_namespace='{SAVED}',\
         interface='{SAVED_ONE}',member='Updated'"
    )
}

/// The new owner of NetworkManager's name, if this message is about that.
fn new_owner(message: &Message) -> Option<Option<String>> {
    let header = message.header();
    if message.message_type() != Type::Signal
        || header.sender()?.as_str() != BUS
        || header.member()?.as_str() != "NameOwnerChanged"
    {
        return None;
    }
    let body = message.body();
    let (name, _, owner): (&str, &str, &str) = body.deserialize().ok()?;
    (name == NETWORK_MANAGER).then(|| Some(owner.to_owned()).filter(|owner| !owner.is_empty()))
}

fn news_of(message: &Message) -> Vec<News> {
    if let Some(owner) = new_owner(message) {
        return vec![News::Owner(owner)];
    }
    match message.message_type() {
        Type::Signal => news_of_signal(message).unwrap_or_default(),
        _ => vec![],
    }
}

fn news_of_signal(message: &Message) -> Option<Vec<News>> {
    let header = message.header();
    let sender = header.sender()?.to_string();
    let news = match (header.interface()?.as_str(), header.member()?.as_str()) {
        (SAVED_ALL, "NewConnection" | "ConnectionRemoved") | (SAVED_ONE, "Updated") => {
            vec![News::SavedChanged(sender)]
        }
        (PROPERTIES, "PropertiesChanged") => {
            let body = message.body();
            let (_, mut changed, _): (&str, HashMap<String, OwnedValue>, Vec<&str>) =
                body.deserialize().ok()?;
            let active = changed.remove("ActiveConnections");
            let active = active.and_then(|paths| paths.try_into().ok());
            let network = changed.remove("PrimaryConnection");
            let network = network.and_then(|path| path.try_into().ok());
            let active = active.map(|paths| News::Active(sender.clone(), paths));
            let network = network.map(|path| News::Network(sender, path));
            active.into_iter().chain(network).collect()
        }
        _ => vec![],
    };
    Some(news)
}

/// The NetworkManager that runs now. After its end every call fails, and none starts it again.
#[derive(Clone)]
pub(super) struct NetworkManager {
    pub connection: Connection,
    pub owner: String,
    pub run: u32,
}

impl NetworkManager {
    /// Without a limit of time: one that is stopped would carry it out later, and nobody would know
    /// any more whose activation that is. If it ends, the bus answers.
    async fn call<B: serde::Serialize + DynamicType>(
        &self,
        path: &str,
        interface: &str,
        method: &str,
        body: &B,
    ) -> zbus::Result<Message> {
        let owner = Some(self.owner.as_str());
        let call = (self.connection).call_method(owner, path, Some(interface), method, body);
        call.await
    }

    async fn property(&self, path: &str, interface: &str, name: &str) -> zbus::Result<OwnedValue> {
        let question = (interface, name);
        let answer = self.call(path, PROPERTIES, "Get", &question).await?;
        answer.body().deserialize()
    }

    /// All activations, and when NetworkManager said so.
    pub(super) async fn active(&self) -> zbus::Result<(Vec<OwnedObjectPath>, Sequence)> {
        let question = (NETWORK_MANAGER, "ActiveConnections");
        let answer = self.call(ROOT, PROPERTIES, "Get", &question).await?;
        let paths: OwnedValue = answer.body().deserialize()?;
        Ok((paths.try_into()?, answer.recv_position()))
    }

    pub(super) async fn uuid_of_active(&self, id: Id) -> Option<Uuid> {
        let uuid = self.property(&active_path(id), ACTIVE, "Uuid").await.ok()?;
        uuid.downcast_ref::<&str>().ok()?.parse().ok()
    }

    /// The saved connections of these entries.
    pub(super) async fn saved(&self) -> zbus::Result<Vec<Saved>> {
        let answer = self.call(SAVED, SAVED_ALL, "ListConnections", &()).await?;
        let paths: Vec<OwnedObjectPath> = answer.body().deserialize()?;
        let mut saved = vec![];
        for path in paths {
            // One that was deleted meanwhile is an error.
            let answer = self.call(&path, SAVED_ONE, "GetSettings", &()).await;
            let settings = answer.and_then(|answer| answer.body().deserialize::<Settings>());
            let file = self.property(&path, SAVED_ONE, "Filename").await;
            if let (Ok(settings), Ok(file)) = (settings, file) {
                let file = file.downcast_ref::<&str>().unwrap_or_default();
                saved.extend(Saved::new(path, settings, file));
            }
        }
        Ok(saved)
    }

    /// Like `update`.
    pub(super) async fn add(
        &self,
        _: &Writing,
        settings: &Settings,
    ) -> zbus::Result<Option<Settings>> {
        let more = HashMap::<&str, Value<'_>>::new();
        let body = (settings, ADD_IN_MEMORY, more);
        let mut conversation = Conversation::new(self);
        let question = conversation.ask(SAVED, SAVED_ALL, "AddConnection2", &body);
        let answer = question.await?.body();
        let (path, _): (OwnedObjectPath, HashMap<String, OwnedValue>) = answer.deserialize()?;
        conversation.what_was_written(&path).await
    }

    /// Says what NetworkManager has made of the settings, or nothing if somebody has changed them
    /// before that could be read.
    pub(super) async fn update(
        &self,
        _: &Writing,
        path: &str,
        settings: &Settings,
    ) -> zbus::Result<Option<Settings>> {
        let more = HashMap::<&str, Value<'_>>::new();
        let body = (settings, KEEP_ONLY_IN_MEMORY, more);
        let mut conversation = Conversation::new(self);
        let question = conversation.ask(path, SAVED_ONE, "Update2", &body);
        question.await?;
        conversation.what_was_written(path).await
    }

    pub(super) async fn delete(&self, _: &Writing, path: &str) -> zbus::Result<()> {
        self.call(path, SAVED_ONE, "Delete", &()).await?;
        Ok(())
    }

    /// With the number of the activation that comes of it.
    pub(super) async fn start(&self, saved: &OwnedObjectPath) -> Result<Id> {
        let any = ObjectPath::from_static_str_unchecked("/");
        let body = (saved, &any, &any);
        let answer = self
            .call(ROOT, NETWORK_MANAGER, "ActivateConnection", &body)
            .await?;
        let path: OwnedObjectPath = answer.body().deserialize()?;
        id(self.run, &path).context("NetworkManager gave no number")
    }

    pub(super) async fn end(&self, id: Id) -> zbus::Result<()> {
        let path = ObjectPath::try_from(active_path(id))?;
        self.call(ROOT, NETWORK_MANAGER, "DeactivateConnection", &path)
            .await?;
        Ok(())
    }
}

/// Questions to NetworkManager, with everything that it says before each answer. It tells of a change
/// before it answers whoever has made it, and all of that comes in the order in which it was sent.
struct Conversation<'a> {
    network_manager: &'a NetworkManager,
    messages: MessageStream,
    /// The saved connections that were changed between the last two answers.
    updated: Vec<String>,
}

impl<'a> Conversation<'a> {
    fn new(network_manager: &'a NetworkManager) -> Self {
        Conversation {
            network_manager,
            messages: MessageStream::from(&network_manager.connection),
            updated: vec![],
        }
    }

    async fn ask<B: serde::Serialize + DynamicType>(
        &mut self,
        path: &str,
        interface: &str,
        method: &str,
        body: &B,
    ) -> zbus::Result<Message> {
        let NetworkManager {
            connection, owner, ..
        } = self.network_manager;
        let question = Message::method_call(path, method)?
            .destination(owner.as_str())?
            .interface(interface)?
            .build(body)?;
        let serial = question.primary_header().serial_num();
        self.updated.clear();
        connection.send(&question).await?;
        while let Some(message) = self.messages.next().await {
            let message = message?;
            if message.header().reply_serial() == Some(serial) {
                return match message.message_type() {
                    Type::Error => Err(message.into()),
                    _ => Ok(message),
                };
            }
            self.updated.extend(updated(&message, owner));
        }
        Err(zbus::Error::InvalidReply)
    }

    /// For the question after the one that has written it.
    async fn what_was_written(mut self, path: &str) -> zbus::Result<Option<Settings>> {
        let answer = self.ask(path, SAVED_ONE, "GetSettings", &()).await?;
        if self.updated.iter().any(|updated| updated == path) {
            return Ok(None);
        }
        let mut settings = answer.body().deserialize()?;
        forget_use(&mut settings);
        Ok(Some(settings))
    }
}

/// The saved connection that NetworkManager has changed, if this message is about that.
fn updated(message: &Message, owner: &str) -> Option<String> {
    let header = message.header();
    let is_it = message.message_type() == Type::Signal
        && header.sender()?.as_str() == owner
        && header.interface()?.as_str() == SAVED_ONE
        && header.member()?.as_str() == "Updated";
    is_it.then(|| header.path().map(|path| path.to_string()))?
}

/// This program's side of one activation. NetworkManager calls it on a bus connection that belongs
/// to this activation alone.
pub(super) struct Activation {
    messages: UnboundedSender<Message>,
}

impl Activation {
    /// What happens comes as events for the rules.
    pub(super) fn new(
        bus: Bus,
        id: Id,
        owner: String,
        take: impl Fn(Input) + Send + Sync + 'static,
    ) -> Self {
        let (messages, to_send) = unbounded_channel();
        let answers = messages.downgrade();
        tokio::spawn(async move {
            if let Ok(connection) = bus.connect().await {
                let mut listener = Listener {
                    id,
                    path: active_path(id),
                    owner,
                    stream: MessageStream::from(&connection),
                    messages: answers,
                    take: &take,
                };
                tokio::spawn(send_all(connection.clone(), to_send));
                listener.listen().await;
                // At once, or the next NetworkManager calls a name that nobody listens to.
                let _ = connection.close().await;
            }
            take(Input::Lost(id));
        });
        Activation { messages }
    }

    pub(super) fn show(&self, show: Show) {
        for message in show_messages(show).expect("they are always the same") {
            let _ = self.messages.send(message);
        }
    }
}

/// In the order in which they were given, and after the last one the connection ends.
async fn send_all(connection: Connection, mut messages: UnboundedReceiver<Message>) {
    while let Some(message) = messages.recv().await {
        if connection.send(&message).await.is_err() {
            break;
        }
    }
    tokio::time::sleep(LINGER).await;
    let _ = connection.close().await;
}

fn show_messages(show: Show) -> zbus::Result<Vec<Message>> {
    fn signal(name: &str, body: &(impl serde::Serialize + DynamicType)) -> zbus::Result<Message> {
        Message::signal(PLUGIN_PATH, PLUGIN, name)?.build(body)
    }
    Ok(match show {
        Show::Connecting => vec![signal("StateChanged", &STARTING)?],
        Show::On => {
            // It insists on a gateway. Without an interface it does nothing with it.
            let gateway = u32::from_ne_bytes([127, 0, 0, 1]);
            let config: HashMap<&str, Value<'_>> = HashMap::from([
                ("gateway", gateway.into()),
                ("has-ip4", false.into()),
                ("has-ip6", false.into()),
                ("can-persist", true.into()),
            ]);
            vec![
                signal("Config", &config)?,
                signal("StateChanged", &STARTED)?,
            ]
        }
        Show::Failed(refusal) => {
            let reason = match refusal {
                Refusal::Login => LOGIN_FAILED,
                Refusal::Other => CONNECT_FAILED,
            };
            vec![
                signal("Failure", &reason)?,
                signal("StateChanged", &STOPPED)?,
            ]
        }
        Show::Stopped => vec![signal("StateChanged", &STOPPED)?],
    })
}

struct Listener<'a, F> {
    id: Id,
    path: String,
    /// The NetworkManager that has this activation. Another one has other activations with the
    /// same numbers.
    owner: String,
    stream: MessageStream,
    messages: tokio::sync::mpsc::WeakUnboundedSender<Message>,
    take: &'a F,
}

impl<F: Fn(Input)> Listener<'_, F> {
    /// NetworkManager calls nothing before the name is there. By then its signals are subscribed
    /// to.
    async fn listen(&mut self) -> Option<()> {
        let rule = format!(
            "type='signal',sender='{NETWORK_MANAGER}',path='{}',interface='{ACTIVE}',\
             member='StateChanged'",
            self.path
        );
        self.ask_bus("AddMatch", &owner_rule()).await?;
        self.ask_bus("AddMatch", &rule).await?;
        let owner = self.ask_bus("GetNameOwner", &NETWORK_MANAGER).await?;
        let owner: String = owner.body().deserialize().ok()?;
        if self.owner != owner {
            return None;
        }
        let question = Message::method_call(self.path.as_str(), "Get").ok()?;
        let question = question.destination(owner).ok()?.interface(PROPERTIES);
        let state = self.answer(question.ok()?.build(&(ACTIVE, "State")).ok()?);
        let state: OwnedValue = state.await?.body().deserialize().ok()?;
        (self.take)(Input::StateRead(self.id, state.try_into().ok()?));

        let number = self.path.strip_prefix(ACTIVE_PATH)?;
        let name = format!("{SERVICE}.Connection_{number}");
        // It waits in line if the one of an earlier NetworkManager is still there.
        self.ask_bus("RequestName", &(name, 0_u32)).await?;
        loop {
            let message = self.stream.next().await?.ok()?;
            self.read(&message)?;
        }
    }

    async fn ask_bus(
        &mut self,
        method: &str,
        body: &(impl serde::Serialize + DynamicType),
    ) -> Option<Message> {
        let question = Message::method_call(BUS_PATH, method).ok()?;
        let question = question.destination(BUS).ok()?.interface(BUS).ok()?;
        self.answer(question.build(body).ok()?).await
    }

    /// The answer has its place among the other messages, too.
    async fn answer(&mut self, question: Message) -> Option<Message> {
        let serial = question.primary_header().serial_num();
        self.messages.upgrade()?.send(question).ok()?;
        loop {
            let message = self.stream.next().await?.ok()?;
            if message.header().reply_serial() != Some(serial) {
                self.read(&message)?;
            } else if message.message_type() == Type::MethodReturn {
                return Some(message);
            } else {
                return None;
            }
        }
    }

    /// Nothing once there is another NetworkManager, or none.
    fn read(&self, message: &Message) -> Option<()> {
        if let Some(owner) = new_owner(message) {
            return (owner.as_ref() == Some(&self.owner)).then_some(());
        }
        if message.message_type() == Type::MethodCall {
            self.read_call(message);
        } else if message.message_type() == Type::Signal
            && self.is_from_network_manager(message)
            && let Some((state, reason)) = self.state_changed(message)
        {
            let id = self.id;
            (self.take)(Input::Signal { id, state, reason });
        }
        Some(())
    }

    fn is_from_network_manager(&self, message: &Message) -> bool {
        let header = message.header();
        header.sender().map(|sender| sender.as_str()) == Some(self.owner.as_str())
    }

    fn state_changed(&self, message: &Message) -> Option<(u32, u32)> {
        let header = message.header();
        let is_it = header.path()?.as_str() == self.path
            && header.interface()?.as_str() == ACTIVE
            && header.member()?.as_str() == "StateChanged";
        is_it.then(|| message.body().deserialize().ok()).flatten()
    }

    fn read_call(&self, message: &Message) {
        let by_network_manager = self.is_from_network_manager(message);
        let header = message.header();
        let interface = header.interface().map(|interface| interface.as_str());
        let method = header.member().map(|method| method.as_str());
        let method = method.filter(|_| interface.is_none_or(|interface| interface == PLUGIN));
        let call = match method {
            Some("Connect" | "ConnectInteractive") => Some(Call::Connect),
            Some("Disconnect") => Some(Call::Disconnect),
            _ => None,
        };
        let is_known = call.is_some() || matches!(method, Some("NeedSecrets" | "NewSecrets"));
        let answer = if !by_network_manager {
            let name = "org.freedesktop.DBus.Error.AccessDenied";
            Message::error(&header, name).and_then(|error| error.build(&"Only for NetworkManager"))
        } else if !is_known {
            let name = "org.freedesktop.DBus.Error.UnknownMethod";
            Message::error(&header, name).and_then(|error| error.build(&"No such method"))
        } else if method == Some("NeedSecrets") {
            // None are needed.
            Message::method_return(&header).and_then(|answer| answer.build(&""))
        } else {
            Message::method_return(&header).and_then(|answer| answer.build(&()))
        };
        let is_answer_expected = !header.primary().flags().contains(Flags::NoReplyExpected);
        if let (true, Ok(answer), Some(messages)) =
            (is_answer_expected, answer, self.messages.upgrade())
        {
            let _ = messages.send(answer);
        }
        if let Some(call) = call {
            let id = self.id;
            (self.take)(Input::Called {
                id,
                call,
                by_network_manager,
            });
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
