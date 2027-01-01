//! The state of Mullvad and of the user's own tunnels for other programs, as one line of JSON for
//! each change.
//! `docs/status-json.md` describes the format.

use crate::cmds::{
    wireguard::{is_damaged, wifi_name},
    with_settings::with_settings,
};
use anyhow::{Result, anyhow};
use futures::{Stream, StreamExt};
use mullvad_management_interface::{
    Code, Error as RpcError, MullvadProxyClient,
    client::{DaemonEvent, Result as RpcResult},
    types::{LocalPolicyRead, SettingsRead},
};
use mullvad_types::{
    device::DeviceState,
    location::GeoIpLocation,
    settings::local_network_access::{
        home_tunnel::{
            GroupNetwork, HomeConditionGroup, HomePauseReason, HomeTunnelProblem, HomeTunnelState,
            HomeTunnelStatus,
        },
        status::{LocalNetworkStatus, MullvadTableProblem},
    },
    states::TunnelState,
};
use serde::Serialize;
use std::{
    io::{self, Write},
    pin::pin,
    time::Duration,
};
use talpid_types::tunnel::{ActionAfterDisconnect, ErrorStateCause};
use tokio::time::{Instant, sleep, sleep_until, timeout};

/// Goes up when a field is removed or gets another meaning, not when one is added.
const FORMAT: u32 = 1;

/// The service is asked this often, as the app does, because one that hangs keeps its connections open.
/// A line comes this often, too, so that whoever listens notices if this program itself hangs.
const EVERY: Duration = Duration::from_secs(10);
/// It can be busy for ten seconds, for example with one encrypted DNS question.
const SILENT_AFTER: Duration = Duration::from_secs(30);
/// Then a new connection is tried, if there was nothing to say yet.
const FIRST_ANSWER: Duration = Duration::from_secs(10);
const RETRY: Duration = Duration::from_secs(3);
/// Then it ends, so that an old program doesn't wait for a new service.
const LONGEST_ABSENCE: Duration = Duration::from_secs(5 * 60);

/// Never holds keys, account numbers, addresses of servers or whole settings.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct Line {
    pub(crate) format: u32,
    pub(crate) service: Contact,
    pub(crate) service_version: Option<String>,
    pub(crate) same_version: Option<bool>,
    pub(crate) login: Option<Login>,
    pub(crate) lockdown_mode: Option<bool>,
    pub(crate) nothing_blocked: Option<NothingBlocked>,
    pub(crate) mullvad: Option<Mullvad>,
    /// Every one that is saved.
    pub(crate) tunnels: Option<Vec<OwnTunnel>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Contact {
    Connected,
    /// Nobody is there.
    Away,
    /// Somebody is there and doesn't answer.
    Silent,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Login {
    LoggedIn,
    LoggedOut,
    Revoked,
}

/// Why nothing is blocked, although the state of Mullvad can say so.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum NothingBlocked {
    Refused,
    OwnedByAnother,
}

#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct Mullvad {
    pub(crate) state: MullvadState,
    pub(crate) reason: Option<&'static str>,
    pub(crate) internet_blocked: bool,
    pub(crate) country: Option<String>,
    pub(crate) city: Option<String>,
    pub(crate) hostname: Option<String>,
    pub(crate) can_connect: bool,
    pub(crate) can_disconnect: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MullvadState {
    Disconnected,
    Connecting,
    Connected,
    Disconnecting,
    Reconnecting,
    Blocking,
    /// An error. Traffic is blocked.
    Blocked,
    /// An error, and not even blocking has worked.
    Failed,
}

#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct OwnTunnel {
    pub(crate) id: String,
    /// The one that the user has given it. The service has none yet.
    pub(crate) name: Option<String>,
    pub(crate) protocol: Protocol,
    pub(crate) enabled: bool,
    pub(crate) state: OwnTunnelState,
    pub(crate) problem: Option<Problem>,
    pub(crate) ranges: Ranges,
    pub(crate) paused_on: Option<PausedOn>,
    pub(crate) can_connect: bool,
    pub(crate) can_disconnect: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Protocol {
    WireGuard,
    AmneziaWg,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OwnTunnelState {
    /// The service has not said it.
    Unknown,
    Off,
    Connecting,
    Connected,
    Paused,
    WaitingForMullvad,
    WaitingForNetwork,
    NoKeys,
    Failed,
    Damaged,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Problem {
    KeysUnreadable,
    ServerNotFound,
    NoNetwork,
    NoAnswer,
    SystemRefused,
    ConfigurationUnusable,
    MullvadNotConnected,
}

/// Where packets for the ranges of the tunnel go.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Ranges {
    /// The service has not said it.
    Unknown,
    Tunnel,
    Direct,
    Blocked,
    Unprotected,
}

/// The group of the conditions that pauses the tunnel.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct PausedOn {
    pub(crate) network: Network,
    pub(crate) wifi_name: Option<String>,
    pub(crate) range: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Network {
    Any,
    Wifi,
    Ethernet,
}

/// What the service has said so far. Nothing else of its answers is kept.
#[derive(Default)]
struct Reading {
    version: Option<String>,
    tunnel: Option<TunnelState>,
    login: Option<Login>,
    settings: Option<Settings>,
    home_tunnel: Option<HomeTunnelStatus>,
    local: Option<LocalNetworkStatus>,
}

#[derive(Debug, PartialEq)]
struct Settings {
    lockdown_mode: bool,
    tunnels: Vec<SavedTunnel>,
    /// Not if this version can't read all that is saved about them.
    can_change_tunnels: bool,
}

#[derive(Debug, PartialEq)]
struct SavedTunnel {
    id: String,
    protocol: Protocol,
    enabled: bool,
    is_damaged: bool,
}

/// The answers to the questions that are asked once.
struct Answers {
    version: String,
    tunnel: TunnelState,
    device: DeviceState,
    settings: Settings,
    home_tunnel: HomeTunnelStatus,
    local: LocalNetworkStatus,
}

/// Nothing if the service is there and not everything has been read. Without the service nothing that
/// it has said counts any more.
fn connections_line(contact: Contact, reading: &Reading) -> Option<Line> {
    if contact != Contact::Connected {
        return Some(Line {
            format: FORMAT,
            service: contact,
            service_version: None,
            same_version: None,
            login: None,
            lockdown_mode: None,
            nothing_blocked: None,
            mullvad: None,
            tunnels: None,
        });
    }
    let version = reading.version.as_ref()?;
    let login = reading.login?;
    let settings = reading.settings.as_ref()?;
    let local = reading.local.as_ref()?;
    let home_tunnel = reading.home_tunnel.as_ref()?;
    Some(Line {
        format: FORMAT,
        service: contact,
        service_version: Some(version.clone()),
        same_version: Some(version == mullvad_version::VERSION),
        login: Some(login),
        lockdown_mode: Some(settings.lockdown_mode),
        nothing_blocked: local.mullvad_table.map(|problem| match problem {
            MullvadTableProblem::Refused => NothingBlocked::Refused,
            MullvadTableProblem::OwnedByAnother => NothingBlocked::OwnedByAnother,
        }),
        mullvad: Some(mullvad(reading.tunnel.as_ref()?, login)),
        tunnels: Some(own_tunnels(settings, home_tunnel, local)),
    })
}

fn mullvad(tunnel: &TunnelState, login: Login) -> Mullvad {
    let state = mullvad_state(tunnel);
    // Without Mullvad, the service says where this computer is.
    let server = match tunnel {
        TunnelState::Connecting { location, .. } | TunnelState::Connected { location, .. } => {
            location.as_ref()
        }
        _ => None,
    };
    let reason = match tunnel {
        TunnelState::Error(error) => Some(reason(error.cause())),
        _ => None,
    };
    let is_locked_down = matches!(
        tunnel,
        TunnelState::Disconnected {
            locked_down: true,
            ..
        }
    );
    Mullvad {
        state,
        reason,
        internet_blocked: is_locked_down || state == MullvadState::Blocked,
        country: server.map(|server| server.country.clone()),
        city: server.and_then(|server| server.city.clone()),
        hostname: server.and_then(|server: &GeoIpLocation| server.hostname.clone()),
        can_connect: can_connect(state, login),
        can_disconnect: can_disconnect(state),
    }
}

fn mullvad_state(tunnel: &TunnelState) -> MullvadState {
    match tunnel {
        TunnelState::Disconnected { .. } => MullvadState::Disconnected,
        TunnelState::Connecting { .. } => MullvadState::Connecting,
        TunnelState::Connected { .. } => MullvadState::Connected,
        TunnelState::Disconnecting(ActionAfterDisconnect::Nothing) => MullvadState::Disconnecting,
        TunnelState::Disconnecting(ActionAfterDisconnect::Reconnect) => MullvadState::Reconnecting,
        TunnelState::Disconnecting(ActionAfterDisconnect::Block) => MullvadState::Blocking,
        TunnelState::Error(error) if error.is_blocking() => MullvadState::Blocked,
        TunnelState::Error(_) => MullvadState::Failed,
    }
}

/// The rule of the app. Without a login, connecting would only block the internet.
fn can_connect(state: MullvadState, login: Login) -> bool {
    use MullvadState::*;
    let is_off = match state {
        Disconnected | Disconnecting | Blocking | Blocked | Failed => true,
        Connecting | Connected | Reconnecting => false,
    };
    is_off && login == Login::LoggedIn
}

/// The rule of the app. It needs no login, because an error can block the internet without one.
fn can_disconnect(state: MullvadState) -> bool {
    use MullvadState::*;
    match state {
        Connecting | Connected | Reconnecting | Blocked | Failed => true,
        Disconnected | Disconnecting | Blocking => false,
    }
}

/// Only the kind of error. Its details can name programs and addresses.
fn reason(cause: &ErrorStateCause) -> &'static str {
    match cause {
        ErrorStateCause::AuthFailed(_) => "auth_failed",
        ErrorStateCause::Ipv6Unavailable => "ipv6_unavailable",
        ErrorStateCause::SetFirewallPolicyError(_) => "set_firewall_policy_error",
        ErrorStateCause::SetDnsError => "set_dns_error",
        #[cfg(windows)]
        ErrorStateCause::CreateTunnelDevice { .. } => "create_tunnel_device",
        ErrorStateCause::StartTunnelError => "start_tunnel_error",
        ErrorStateCause::TunnelParameterError(_) => "tunnel_parameter_error",
        ErrorStateCause::IsOffline => "is_offline",
        #[cfg(any(windows, target_os = "macos"))]
        ErrorStateCause::SplitTunnelError => "split_tunnel_error",
        #[cfg(target_os = "macos")]
        ErrorStateCause::NeedFullDiskPermissions => "need_full_disk_permissions",
    }
}

/// The service reports one state, and doesn't say whose. The commands don't take the id of a tunnel yet
/// either. So both are only for a tunnel that is the only one.
fn own_tunnels(
    settings: &Settings,
    status: &HomeTunnelStatus,
    local: &LocalNetworkStatus,
) -> Vec<OwnTunnel> {
    let is_only_one = settings.tunnels.len() == 1;
    let status = is_only_one.then_some(status);
    let can_change = is_only_one && settings.can_change_tunnels;
    let tunnels = settings.tunnels.iter();
    tunnels
        .map(|tunnel| own_tunnel(tunnel, status, local, can_change))
        .collect()
}

fn own_tunnel(
    tunnel: &SavedTunnel,
    status: Option<&HomeTunnelStatus>,
    local: &LocalNetworkStatus,
    can_change: bool,
) -> OwnTunnel {
    let state = own_tunnel_state(tunnel, status);
    let is_trying = matches!(state, OwnTunnelState::Connecting | OwnTunnelState::Failed);
    let problem = status.and_then(|status| status.problem);
    let paused_on = match status.map(|status| &status.state) {
        Some(HomeTunnelState::PausedByCondition {
            reason: HomePauseReason::MatchingGroup(group),
        }) if state == OwnTunnelState::Paused => Some(paused_on(group)),
        _ => None,
    };
    let can_run = !matches!(state, OwnTunnelState::NoKeys | OwnTunnelState::Damaged);
    OwnTunnel {
        id: tunnel.id.clone(),
        name: None,
        protocol: tunnel.protocol,
        enabled: tunnel.enabled,
        state,
        problem: problem.filter(|_| is_trying).map(problem_word),
        ranges: ranges(state, local),
        paused_on,
        // The rule of the app. The service refuses to turn a damaged one on.
        can_connect: can_change && !tunnel.enabled && can_run,
        can_disconnect: can_change && tunnel.enabled,
    }
}

/// A tunnel that was just switched off can still report what it did last. That its keys are gone is
/// said for one that is off, too.
fn own_tunnel_state(tunnel: &SavedTunnel, status: Option<&HomeTunnelStatus>) -> OwnTunnelState {
    if tunnel.is_damaged {
        return OwnTunnelState::Damaged;
    }
    let Some(status) = status else {
        return OwnTunnelState::Unknown;
    };
    match status.state {
        HomeTunnelState::CredentialsUnavailable => OwnTunnelState::NoKeys,
        _ if !tunnel.enabled => OwnTunnelState::Off,
        HomeTunnelState::Inactive => OwnTunnelState::Off,
        HomeTunnelState::Connecting => OwnTunnelState::Connecting,
        HomeTunnelState::Connected { .. } => OwnTunnelState::Connected,
        HomeTunnelState::CarrierFailed => OwnTunnelState::Failed,
        HomeTunnelState::WaitingForMullvad => OwnTunnelState::WaitingForMullvad,
        HomeTunnelState::WaitingForNetwork => OwnTunnelState::WaitingForNetwork,
        HomeTunnelState::PausedByCondition { .. } => OwnTunnelState::Paused,
    }
}

/// In doubt the one that protects less.
fn ranges(state: OwnTunnelState, local: &LocalNetworkStatus) -> Ranges {
    if local.unprotected.is_some() {
        Ranges::Unprotected
    } else if state == OwnTunnelState::Unknown {
        Ranges::Unknown
    } else if local.ranges_direct {
        Ranges::Direct
    } else if state == OwnTunnelState::Connected {
        Ranges::Tunnel
    } else {
        Ranges::Blocked
    }
}

fn problem_word(problem: HomeTunnelProblem) -> Problem {
    match problem {
        HomeTunnelProblem::KeysUnreadable => Problem::KeysUnreadable,
        HomeTunnelProblem::ServerNotFound => Problem::ServerNotFound,
        HomeTunnelProblem::NoNetwork => Problem::NoNetwork,
        HomeTunnelProblem::NoAnswer => Problem::NoAnswer,
        HomeTunnelProblem::SystemRefused => Problem::SystemRefused,
        HomeTunnelProblem::ConfigurationUnusable => Problem::ConfigurationUnusable,
        HomeTunnelProblem::MullvadNotConnected => Problem::MullvadNotConnected,
    }
}

fn paused_on(group: &HomeConditionGroup) -> PausedOn {
    let (network, name) = match &group.network {
        GroupNetwork::Any => (Network::Any, None),
        GroupNetwork::AnyWifi => (Network::Wifi, None),
        GroupNetwork::Wifi(name) => (Network::Wifi, Some(wifi_name(name))),
        GroupNetwork::Ethernet => (Network::Ethernet, None),
    };
    PausedOn {
        network,
        wifi_name: name,
        range: group.cidr.map(|range| range.to_string()),
    }
}

impl From<&DeviceState> for Login {
    fn from(device: &DeviceState) -> Self {
        match device {
            DeviceState::LoggedIn(_) => Login::LoggedIn,
            DeviceState::LoggedOut => Login::LoggedOut,
            DeviceState::Revoked => Login::Revoked,
        }
    }
}

impl From<&SettingsRead> for Settings {
    fn from(settings: &SettingsRead) -> Self {
        let saved = &settings.local_network_access;
        Settings {
            lockdown_mode: settings.lockdown_mode,
            tunnels: saved_tunnels(saved),
            can_change_tunnels: saved.policy.is_some(),
        }
    }
}

fn saved_tunnels(saved: &LocalPolicyRead) -> Vec<SavedTunnel> {
    let protocol = |has_amnezia| match has_amnezia {
        true => Protocol::AmneziaWg,
        false => Protocol::WireGuard,
    };
    if let Some(policy) = &saved.policy {
        // Several are not damage of any of them.
        let is_damaged = policy.home_tunnels.len() == 1 && is_damaged(policy);
        let tunnels = policy.home_tunnels.iter().map(|tunnel| SavedTunnel {
            id: tunnel.id.to_string(),
            protocol: protocol(tunnel.amnezia.is_some()),
            enabled: tunnel.enabled,
            is_damaged,
        });
        return tunnels.collect();
    }
    let tunnels = saved.raw().map_or(&[][..], |raw| &raw.home_tunnels);
    let tunnels = tunnels.iter().map(|tunnel| SavedTunnel {
        id: tunnel.id.clone(),
        protocol: protocol(tunnel.amnezia.is_some()),
        enabled: tunnel.enabled,
        is_damaged: false,
    });
    tunnels.collect()
}

/// Why it ends.
#[derive(Debug)]
enum End {
    /// There is no service, or it has gone.
    Away,
    /// The service says something that this version doesn't know. The state before that is an old one.
    Unreadable(RpcError),
    NobodyReads,
    Output(io::Error),
}

impl From<RpcError> for End {
    fn from(error: RpcError) -> Self {
        match error {
            RpcError::InvalidResponse(_) | RpcError::MissingDaemonEvent => End::Unreadable(error),
            RpcError::Rpc(status) if status.code() == Code::Unimplemented => {
                End::Unreadable(RpcError::Rpc(status))
            }
            _ => End::Away,
        }
    }
}

impl Reading {
    /// Events and answers come on different ways, so either can be the newer one. Only the two states
    /// with a revision tell. For the others the event counts: a newer one is on its way then, and
    /// after one about the settings the service is asked for them again.
    fn take_answers(&mut self, answers: Answers) {
        self.version.get_or_insert(answers.version);
        self.tunnel.get_or_insert(answers.tunnel);
        self.login.get_or_insert(Login::from(&answers.device));
        self.settings.get_or_insert(answers.settings);
        let is_newer = |known: &LocalNetworkStatus| answers.local.revision > known.revision;
        if self.local.as_ref().is_none_or(is_newer) {
            self.local = Some(answers.local);
        }
        self.take_home_tunnel(answers.home_tunnel);
    }

    fn take_event(&mut self, event: DaemonEvent) -> Result<(), End> {
        match event {
            DaemonEvent::TunnelState(tunnel) => self.tunnel = Some(tunnel),
            DaemonEvent::Settings(settings) => self.settings = Some(Settings::from(&*settings)),
            DaemonEvent::Device(device) => self.login = Some(Login::from(&device.new_state)),
            DaemonEvent::HomeTunnelStatus(status) => self.take_home_tunnel(status),
            DaemonEvent::LocalNetworkStatus(status) => {
                // The service repeats a revision when only details have changed.
                let is_old = |known: &LocalNetworkStatus| status.revision < known.revision;
                if !self.local.as_ref().is_some_and(is_old) {
                    self.local = Some(status);
                }
            }
            DaemonEvent::HomeTunnelStatusUnavailable
            | DaemonEvent::LocalNetworkStatusUnavailable => {
                return Err(End::Unreadable(RpcError::MissingDaemonEvent));
            }
            DaemonEvent::RelayList(_)
            | DaemonEvent::AppVersionInfo(_)
            | DaemonEvent::RemoveDevice(_)
            | DaemonEvent::NewAccessMethod(_)
            | DaemonEvent::LeakDetected(_) => {}
        }
        Ok(())
    }

    /// Only for what was asked after the last event about the settings. So no event is newer.
    fn take_settings(&mut self, (settings, status): (Settings, HomeTunnelStatus)) {
        self.settings = Some(settings);
        self.take_home_tunnel(status);
    }

    fn take_home_tunnel(&mut self, status: HomeTunnelStatus) {
        if !self.knows(&status) {
            self.home_tunnel = Some(status);
        }
    }

    /// This one, or a newer one.
    fn knows(&self, status: &HomeTunnelStatus) -> bool {
        let known = self.home_tunnel.as_ref();
        known.is_some_and(|known| known.revision >= status.revision)
    }
}

/// The part of the service that this needs.
trait Service {
    type Events: Stream<Item = RpcResult<DaemonEvent>> + Unpin;

    async fn events(&mut self) -> RpcResult<Self::Events>;
    async fn version(&mut self) -> RpcResult<String>;
    async fn tunnel_state(&mut self) -> RpcResult<TunnelState>;
    async fn device(&mut self) -> RpcResult<DeviceState>;
    async fn settings(&mut self) -> RpcResult<SettingsRead>;
    /// This question goes through all of the service, and leaves nothing in its log.
    async fn home_tunnel_status(&mut self) -> RpcResult<HomeTunnelStatus>;
    async fn local_network_status(&mut self) -> RpcResult<LocalNetworkStatus>;
}

impl Service for MullvadProxyClient {
    type Events = futures::stream::BoxStream<'static, RpcResult<DaemonEvent>>;

    async fn events(&mut self) -> RpcResult<Self::Events> {
        Ok(self.events_listen().await?.boxed())
    }

    async fn version(&mut self) -> RpcResult<String> {
        self.get_current_version().await
    }

    async fn tunnel_state(&mut self) -> RpcResult<TunnelState> {
        self.get_tunnel_state().await
    }

    async fn device(&mut self) -> RpcResult<DeviceState> {
        self.get_device().await
    }

    async fn settings(&mut self) -> RpcResult<SettingsRead> {
        self.get_settings().await
    }

    async fn home_tunnel_status(&mut self) -> RpcResult<HomeTunnelStatus> {
        self.get_home_tunnel_status().await
    }

    async fn local_network_status(&mut self) -> RpcResult<LocalNetworkStatus> {
        self.get_local_network_status().await
    }
}

/// The report about the tunnel doesn't name it, so it is only right with these settings.
async fn settings_and_status<S: Service>(
    service: &mut S,
) -> RpcResult<(Settings, HomeTunnelStatus)> {
    let settings = async |service: &mut S| Ok(Settings::from(&service.settings().await?));
    with_settings(service, settings, S::home_tunnel_status).await
}

async fn answers<S: Service>(service: &mut S) -> RpcResult<Answers> {
    let version = service.version().await?;
    let tunnel = service.tunnel_state().await?;
    let device = service.device().await?;
    let (settings, home_tunnel) = settings_and_status(service).await?;
    Ok(Answers {
        version,
        tunnel,
        device,
        settings,
        home_tunnel,
        local: service.local_network_status().await?,
    })
}

async fn next_event(
    events: &mut (impl Stream<Item = RpcResult<DaemonEvent>> + Unpin),
) -> Result<DaemonEvent, End> {
    Ok(events.next().await.ok_or(End::Away)??)
}

/// Takes the events that come before the answer. Also says whether new settings were among them: then
/// the answer can be from before them.
async fn wait_for<T>(
    answer: impl Future<Output = RpcResult<T>>,
    events: &mut (impl Stream<Item = RpcResult<DaemonEvent>> + Unpin),
    reading: &mut Reading,
) -> Result<(T, bool), End> {
    let mut answer = pin!(answer);
    let mut has_new_settings = false;
    loop {
        tokio::select! {
            biased;
            event = next_event(events) => {
                let event = event?;
                has_new_settings |= matches!(event, DaemonEvent::Settings(_));
                reading.take_event(event)?;
            }
            answer = &mut answer => return Ok((answer?, has_new_settings)),
        }
    }
}

/// A connection, and what it has said. Subscribes first, so that no change is missed in between.
struct Connected<S: Service> {
    service: S,
    events: S::Events,
    reading: Reading,
}

impl<S: Service> Connected<S> {
    async fn new(connect: &impl AsyncFn() -> RpcResult<S>) -> Result<Self, End> {
        let mut service = connect().await?;
        let mut events = service.events().await?;
        let mut reading = Reading::default();
        let asked = answers(&mut service);
        let (answers, mut has_new_settings) = wait_for(asked, &mut events, &mut reading).await?;
        reading.take_answers(answers);
        // The answer about the tunnel can be from before them. They can change again meanwhile.
        while has_new_settings {
            let asked = settings_and_status(&mut service);
            let (answer, again) = wait_for(asked, &mut events, &mut reading).await?;
            reading.take_settings(answer);
            has_new_settings = again;
        }
        Ok(Connected {
            service,
            events,
            reading,
        })
    }

    fn line(&self) -> Option<Line> {
        connections_line(Contact::Connected, &self.reading)
    }

    /// Tells each change until the connection is lost. While the service is silent, events change
    /// nothing in that: only an answer shows that all of it is back.
    ///
    /// New settings can be about another tunnel than the last status, and a new status about another one
    /// than the last settings. So both are asked for at once, and nothing is said before the answer.
    async fn follow(mut self, teller: &mut Teller<impl Receiver>) -> Result<(), End> {
        loop {
            teller.tell(self.line())?;
            let mut silent_at = Instant::now() + SILENT_AFTER;
            let mut is_silent = false;
            let mut is_old = false;
            'answered: loop {
                let service = &mut self.service;
                let mut answer = pin!(async move {
                    if is_old {
                        return settings_and_status(service).await.map(Answer::Both);
                    }
                    sleep(EVERY).await;
                    service.home_tunnel_status().await.map(Answer::Status)
                });
                loop {
                    tokio::select! {
                        biased;
                        event = next_event(&mut self.events) => {
                            let event = event?;
                            let is_about_settings = matches!(event, DaemonEvent::Settings(_));
                            self.reading.take_event(event)?;
                            if is_about_settings {
                                is_old = true;
                                // A question that is on its way can get an answer from before them.
                                break;
                            }
                            if !is_silent && !is_old {
                                let line = connections_line(Contact::Connected, &self.reading);
                                teller.tell_change(line)?;
                            }
                        }
                        answer = &mut answer => match answer? {
                            Answer::Both(both) => {
                                self.reading.take_settings(both);
                                break 'answered;
                            }
                            Answer::Status(status) if self.reading.knows(&status) => break 'answered,
                            Answer::Status(_) => {
                                is_old = true;
                                break;
                            }
                        },
                        () = sleep_until(silent_at) => {
                            is_silent = true;
                            silent_at += EVERY;
                            teller.tell(connections_line(Contact::Silent, &self.reading))?;
                        }
                    }
                }
            }
        }
    }
}

enum Answer {
    Status(HomeTunnelStatus),
    Both((Settings, HomeTunnelStatus)),
}

/// How long there has been no connection, and what is said about it.
#[derive(Clone, Copy)]
struct Absence {
    contact: Contact,
    since: Instant,
    next_line: Instant,
}

impl Absence {
    fn silent(since: Instant) -> Self {
        Absence {
            contact: Contact::Silent,
            since,
            next_line: since + SILENT_AFTER,
        }
    }

    fn away(since: Instant) -> Self {
        Absence {
            contact: Contact::Away,
            since,
            next_line: since,
        }
    }

    /// After another try with this result. The same absence goes on.
    fn after(self, result: Self) -> Self {
        match self.contact == result.contact {
            true => self,
            false => result,
        }
    }

    fn is_too_long(&self) -> bool {
        self.contact == Contact::Away && self.since.elapsed() >= LONGEST_ABSENCE
    }
}

/// Tries until there is a connection, and says meanwhile that there is none. Nothing if the service has
/// been away for too long.
async fn wait_for_service<S: Service>(
    connect: &impl AsyncFn() -> RpcResult<S>,
    teller: &mut Teller<impl Receiver>,
) -> Result<Option<Connected<S>>, End> {
    let mut absence = Absence::silent(Instant::now());
    let mut next_try = Instant::now();
    while !absence.is_too_long() {
        let started = next_try;
        let mut attempt = pin!(async {
            sleep_until(started).await;
            timeout(FIRST_ANSWER, Connected::new(connect)).await
        });
        let result = loop {
            tokio::select! {
                biased;
                result = &mut attempt => break result,
                () = sleep_until(absence.next_line) => {
                    absence.next_line += EVERY;
                    teller.tell(connections_line(absence.contact, &Reading::default()))?;
                }
            }
        };
        let now = Instant::now();
        (absence, next_try) = match result {
            Ok(Ok(connected)) => return Ok(Some(connected)),
            Ok(Err(End::Away)) => (absence.after(Absence::away(now)), now + RETRY),
            Ok(Err(end)) => return Err(end),
            Err(_) => (absence.after(Absence::silent(started)), now),
        };
    }
    Ok(None)
}

/// Whoever gets the states, one after the other.
trait Receiver {
    fn receive(&mut self, line: &Line) -> Result<(), End>;
}

/// One line of JSON for each state.
struct Printer<W>(W);

impl<W: Write> Receiver for Printer<W> {
    fn receive(&mut self, line: &Line) -> Result<(), End> {
        let text = serde_json::to_string(line).map_err(|error| End::Output(error.into()))?;
        let written = writeln!(self.0, "{text}").and_then(|()| self.0.flush());
        written.map_err(|error| match error.kind() {
            io::ErrorKind::BrokenPipe => End::NobodyReads,
            _ => End::Output(error),
        })
    }
}

impl<F: FnMut(&Line)> Receiver for F {
    fn receive(&mut self, line: &Line) -> Result<(), End> {
        self(line);
        Ok(())
    }
}

struct Teller<R> {
    receiver: R,
    last: Option<Line>,
}

impl<R: Receiver> Teller<R> {
    fn new(receiver: R) -> Self {
        let last = None;
        Teller { receiver, last }
    }

    /// Not if it is the same line as before. Many events are about something else.
    fn tell_change(&mut self, line: Option<Line>) -> Result<(), End> {
        match line == self.last {
            true => Ok(()),
            false => self.tell(line),
        }
    }

    fn tell(&mut self, line: Option<Line>) -> Result<(), End> {
        match line {
            Some(line) => self.receiver.receive(self.last.insert(line)),
            None => Ok(()),
        }
    }
}

pub async fn handle(listen: bool) -> Result<()> {
    let connect = async || MullvadProxyClient::new().await;
    show(connect, listen, io::stdout()).await
}

/// For another part of this program that goes on, also when the service doesn't. Ends only when the
/// service says something that this version can't read.
#[cfg(target_os = "linux")]
pub(crate) async fn follow(receive: impl FnMut(&Line)) -> anyhow::Error {
    let connect = async || MullvadProxyClient::new().await;
    let mut teller = Teller::new(receive);
    loop {
        let mut end = tell_changes(&connect, &mut teller).await;
        if let Ok(()) | Err(End::Away) = end {
            end = teller.tell(connections_line(Contact::Away, &Reading::default()));
        }
        if let Err(end) = end {
            return explain(end);
        }
        sleep(RETRY).await;
    }
}

/// The present state, from a connection of its own.
#[cfg(target_os = "linux")]
pub(crate) async fn read_now() -> Result<Line> {
    let connect = async || MullvadProxyClient::new().await;
    let connected = Connected::new(&connect).await.map_err(explain)?;
    connected
        .line()
        .ok_or_else(|| anyhow!("The service has not said all"))
}

fn explain(end: End) -> anyhow::Error {
    match end {
        End::Away => anyhow!("The service is not there"),
        End::Unreadable(error) => {
            anyhow!(error).context("This version can't read what the service says")
        }
        End::NobodyReads => anyhow!("Nobody reads the state any more"),
        End::Output(error) => anyhow!(error).context("Failed to write the state"),
    }
}

async fn show<S: Service>(
    connect: impl AsyncFn() -> RpcResult<S>,
    listen: bool,
    output: impl Write,
) -> Result<()> {
    let mut teller = Teller::new(Printer(output));
    let mut end = match listen {
        true => tell_changes(&connect, &mut teller).await,
        false => tell_once(&connect, &mut teller).await,
    };
    if let Err(End::Away) = end {
        end = teller.tell(connections_line(Contact::Away, &Reading::default()));
    }
    match end {
        Ok(()) | Err(End::Away | End::NobodyReads) => Ok(()),
        Err(end) => Err(explain(end)),
    }
}

async fn tell_once<S: Service>(
    connect: &impl AsyncFn() -> RpcResult<S>,
    teller: &mut Teller<impl Receiver>,
) -> Result<(), End> {
    match timeout(FIRST_ANSWER, Connected::new(connect)).await {
        Ok(connected) => teller.tell(connected?.line()),
        Err(_) => teller.tell(connections_line(Contact::Silent, &Reading::default())),
    }
}

/// Ends with the connection. Whoever listens starts this again then, and gets the version that is
/// installed now.
async fn tell_changes<S: Service>(
    connect: &impl AsyncFn() -> RpcResult<S>,
    teller: &mut Teller<impl Receiver>,
) -> Result<(), End> {
    match wait_for_service(connect, teller).await? {
        Some(connected) => connected.follow(teller).await,
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
