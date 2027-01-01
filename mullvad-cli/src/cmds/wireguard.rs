use super::{
    BooleanOption, local_network::describe_unprotected, receive_confirmation,
    with_settings::with_settings,
};
use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Subcommand};
use ipnetwork::{IpNetwork, Ipv4Network};
use mullvad_management_interface::{Code, Error as RpcError, MullvadProxyClient, types};
use mullvad_types::settings::local_network_access::{
    LocalNetworkAccess, SsidIdentity,
    home_tunnel::{
        GroupNetwork, HomeConditionGroup, HomeConditionMode, HomeConditionNetwork,
        HomeConditionTransport, HomeConditions, HomePauseReason, HomeTunnel, HomeTunnelProblem,
        HomeTunnelState, MAX_CONDITION_GROUPS, OldConditions, PolicyError as TunnelFault,
    },
    is_in_local_scope,
    status::{LocalNetworkStatus, UnprotectedReason},
};
use std::{
    fs::File,
    io::{self, Read},
};
use talpid_types::net::ipnetwork_sub::IpNetworkSub;

/// The same limit as the daemon's, which refuses larger ones.
const LARGEST_CONFIGURATION: u64 = 64 * 1024;

#[derive(Subcommand, Debug)]
pub enum Wireguard {
    /// Import a WireGuard or AmneziaWG configuration. It replaces the current one, and is off at
    /// first
    Import {
        /// File with a configuration or an Amnezia link. If this is "-", read from standard input
        file: String,

        /// Replace the current tunnel without asking
        #[arg(long, short = 'y')]
        assume_yes: bool,
    },

    /// Show the tunnel, and whether it is connected
    Status,

    /// Turn the tunnel on
    On,

    /// Turn the tunnel off. Its ranges stay blocked. Only on networks that pause it, their private
    /// addresses go directly
    Off,

    /// Delete the tunnel and its keys. Its ranges are no longer blocked
    Delete {
        /// Delete it without asking
        #[arg(long, short = 'y')]
        assume_yes: bool,
    },

    /// Manage the address ranges that only the tunnel may reach. Only on networks that pause it, their
    /// private addresses go directly
    #[clap(subcommand)]
    Ranges(Ranges),

    /// Manage on which networks the tunnel runs
    #[clap(subcommand)]
    Conditions(Conditions),

    /// Set whether the tunnel goes through Mullvad. If so, it waits until Mullvad is connected
    ThroughMullvad { policy: BooleanOption },
}

#[derive(Subcommand, Debug)]
pub enum Conditions {
    /// Show the conditions, and the network that they look at
    Get,

    /// Pause the tunnel on these networks, for example at home. The private addresses in its ranges go
    /// directly there, also while the tunnel is off
    PauseOn(NetworkList),

    /// Run the tunnel only on these networks
    OnlyOn(NetworkList),

    /// Use the conditions that are saved
    On,

    /// Run the tunnel on every network. The conditions stay saved
    Off,
}

/// The networks of a condition. One group is enough, and all parts of it have to match.
#[derive(Args, Debug)]
#[group(required = true, multiple = true)]
pub struct NetworkList {
    /// A kind of network and the range that this computer's address is in, for example
    /// "wifi=Home,range=192.168.1.0/24". The network is "wifi=NAME", "wifi" for any Wi-Fi, or
    /// "ethernet". The range can be left out, or be alone. Can be repeated
    #[arg(long, value_parser = parse_group)]
    group: Vec<HomeConditionGroup>,

    /// Name of a Wi-Fi network, a group by itself. Can be repeated
    #[arg(long)]
    wifi: Vec<String>,

    /// Range that this computer's address is in, a group by itself. Can be repeated
    #[arg(long)]
    range: Vec<Ipv4Network>,
}

#[derive(Subcommand, Debug)]
pub enum Ranges {
    /// Show the ranges
    Get,

    /// Replace the ranges
    Set {
        /// For example 192.168.50.0/24. Everything at once (0.0.0.0/0) is not possible
        #[arg(required = true)]
        ranges: Vec<IpNetwork>,
    },
}

impl Wireguard {
    pub async fn handle(self) -> Result<()> {
        match self {
            Wireguard::Import { file, assume_yes } => import(file, assume_yes).await,
            Wireguard::Status => status().await,
            Wireguard::On => set_enabled(true).await,
            Wireguard::Off => set_enabled(false).await,
            Wireguard::Delete { assume_yes } => delete(assume_yes).await,
            Wireguard::Ranges(Ranges::Get) => show_ranges().await,
            Wireguard::Ranges(Ranges::Set { ranges }) => set_ranges(ranges).await,
            Wireguard::Conditions(Conditions::Get) => show_conditions().await,
            Wireguard::Conditions(command) => change_conditions(command).await,
            Wireguard::ThroughMullvad { policy } => set_through_mullvad(*policy).await,
        }
    }
}

async fn import(file: String, assume_yes: bool) -> Result<()> {
    let consent = match (assume_yes, file.as_str()) {
        (true, _) => Consent::Given,
        // It was read to its end, so nobody can answer there.
        (false, "-") => Consent::Impossible,
        (false, _) => Consent::Ask,
    };
    let configuration = tokio::task::spawn_blocking(move || read_configuration(&file)).await??;
    let mut rpc = MullvadProxyClient::new().await?;
    if import_into(&mut rpc, configuration, async || consent.to_replace().await).await? {
        println!("Imported the WireGuard tunnel. Turn it on with \"wireguard on\"");
    }
    Ok(())
}

/// Whether an import may replace a tunnel.
#[derive(Clone, Copy)]
enum Consent {
    Given,
    Ask,
    Impossible,
}

impl Consent {
    async fn to_replace(self) -> Result<bool> {
        let question = "This replaces the current WireGuard tunnel and deletes its keys. Continue?";
        match self {
            Consent::Given => Ok(true),
            Consent::Ask => Ok(receive_confirmation(question, false).await),
            Consent::Impossible => {
                bail!("There is a tunnel already. Use --assume-yes to replace it")
            }
        }
    }
}

/// The part of the daemon that an import needs.
trait Importer {
    /// From here on the daemon notices when the tunnel changes.
    async fn preview(&mut self, configuration: Vec<u8>) -> Result<types::HomeImportPreview>;
    async fn policy(&mut self) -> Result<LocalNetworkAccess>;
    /// False if the tunnel has changed since the preview, or since this was false. Nothing is
    /// replaced then.
    async fn confirm(&mut self, draft: Option<types::HomeImportDraft>) -> Result<bool>;
    async fn cancel(&mut self, draft: Option<types::HomeImportDraft>) -> Result<()>;
}

impl Importer for MullvadProxyClient {
    async fn preview(&mut self, configuration: Vec<u8>) -> Result<types::HomeImportPreview> {
        use types::home_import_result::Result::{Draft, Refusal};
        match self.preview_home_import(configuration).await?.result {
            Some(Draft(preview)) => Ok(preview),
            Some(Refusal(refusal)) => bail!(describe_refusal(&refusal)),
            None => bail!("This version can't read the daemon's answer"),
        }
    }

    async fn policy(&mut self) -> Result<LocalNetworkAccess> {
        current_policy(self).await
    }

    async fn confirm(&mut self, draft: Option<types::HomeImportDraft>) -> Result<bool> {
        match self.confirm_home_import(draft).await {
            Ok(()) => Ok(true),
            Err(RpcError::Rpc(status)) if status.code() == Code::Aborted => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    async fn cancel(&mut self, draft: Option<types::HomeImportDraft>) -> Result<()> {
        match draft {
            Some(draft) => Ok(self.cancel_home_import(draft).await?),
            None => Ok(()),
        }
    }
}

/// Returns whether the tunnel was imported.
///
/// What is replaced is looked up after the preview. The daemon refuses the import once if the tunnel
/// has changed since, and then this asks again. So nothing is replaced that the user has not heard of.
async fn import_into(
    daemon: &mut impl Importer,
    configuration: Vec<u8>,
    consent_to_replace: impl AsyncFn() -> Result<bool>,
) -> Result<bool> {
    let preview = daemon.preview(configuration).await?;
    print!("{}", describe_import(&preview));
    let result = confirm_import(daemon, &preview.draft, consent_to_replace).await;
    if !matches!(result, Ok(true)) {
        // The daemon would keep the keys of the draft in memory.
        daemon.cancel(preview.draft).await?;
    }
    result
}

async fn confirm_import(
    daemon: &mut impl Importer,
    draft: &Option<types::HomeImportDraft>,
    consent_to_replace: impl AsyncFn() -> Result<bool>,
) -> Result<bool> {
    loop {
        let policy = daemon.policy().await?;
        if !policy.home_tunnels.is_empty() && !consent_to_replace().await? {
            return Ok(false);
        }
        if daemon.confirm(draft.clone()).await? {
            return Ok(true);
        }
        println!("The WireGuard tunnel was changed meanwhile");
    }
}

/// Errors name the file, never its content.
fn read_configuration(file: &str) -> Result<Vec<u8>> {
    if file == "-" {
        return read_limited(io::stdin()).context("Failed to read from standard input");
    }
    File::open(file)
        .and_then(read_limited)
        .with_context(|| format!("Failed to read {file}"))
}

fn read_limited(source: impl Read) -> io::Result<Vec<u8>> {
    let mut content = vec![];
    // One more, so that the daemon sees that it is too large.
    source
        .take(LARGEST_CONFIGURATION + 1)
        .read_to_end(&mut content)?;
    Ok(content)
}

/// The words of the apps. A setting is named, its value never.
fn describe_refusal(refusal: &types::HomeImportRefusal) -> String {
    use types::home_import_refusal::{Fault, Reason};
    let text = match refusal.reason() {
        Reason::Unrecognized => "This is not a WireGuard or AmneziaWG configuration",
        Reason::TooLarge => "This configuration is too large",
        Reason::Damaged => "This link is cut off or changed. Copy the whole link again",
        Reason::NewerFormat => "This link was made by a newer Amnezia version",
        Reason::Subscription => "Amnezia Premium and Free keys aren't supported",
        Reason::AdminLink => "This link gives full access to a server. Share a connection instead",
        Reason::OtherProtocol => "This link uses a protocol Krtek doesn't support",
        Reason::Ambiguous => "This link has several connections. Share just one",
        Reason::Incomplete => "This link has no connection to import",
        Reason::InvalidField => {
            let fault = match refusal.fault() {
                Fault::Missing => "is missing",
                Fault::Wrong => "has a wrong value",
                Fault::Twice => "is there twice",
            };
            return format!("{} {fault}", refusal.field);
        }
    };
    text.to_owned()
}

fn describe_import(preview: &types::HomeImportPreview) -> String {
    let mut text = line(
        "Server",
        &endpoint(&preview.endpoint_host, preview.endpoint_port),
    );
    text += &line("Addresses", &preview.addresses.join(", "));
    text += &line("Ranges", &list_or_none(&preview.routed_prefixes));
    if preview.routed_prefixes.is_empty() {
        text += "The tunnel has no ranges yet. Set them with \"wireguard ranges set\"\n";
    }
    for ignored in &preview.ignored {
        let (key, section, number) = (&ignored.key, &ignored.section, ignored.line);
        text += &format!("Ignored: {key} in [{section}], line {number}\n");
    }
    text
}

async fn status() -> Result<()> {
    let mut rpc = MullvadProxyClient::new().await?;
    let status = async |rpc: &mut MullvadProxyClient| Ok(rpc.get_home_tunnel_status().await?);
    let (policy, status) = with_settings(&mut rpc, current_policy, status).await?;
    let Some(tunnel) = policy.home_tunnels.first() else {
        println!("No WireGuard tunnel. Import one with \"wireguard import\"");
        return Ok(());
    };
    let local = rpc.get_local_network_status().await?;
    let ranges = RangesNow::of(&local, tunnel);
    let now = chrono::Utc::now().timestamp();
    if is_damaged(&policy) {
        println!("{DAMAGED}");
    }
    let (state, problem) = (&status.state, status.problem);
    print!("{}", describe_tunnel(tunnel, state, problem, ranges, now));
    Ok(())
}

const DAMAGED: &str = "Something in the settings of this tunnel is damaged, so it is off. Set its \
                       ranges and conditions again, or import it again";

/// Damaged AmneziaWG settings are in the status, as keys that can't be used.
pub(super) fn is_damaged(policy: &LocalNetworkAccess) -> bool {
    policy
        .tunnel_fault()
        .is_some_and(|fault| fault != TunnelFault::InvalidAmnezia)
}

/// What happens to packets for the tunnel's ranges while it can't take them.
#[derive(Clone, Copy)]
enum RangesNow {
    Blocked,
    /// This is home.
    Direct {
        /// Some of their addresses are public, and those stay blocked.
        has_public: bool,
    },
    /// Nobody blocks them, although somebody should.
    Unprotected(UnprotectedReason),
}

impl RangesNow {
    fn of(status: &LocalNetworkStatus, tunnel: &HomeTunnel) -> Self {
        let mut ranges = tunnel.routed_prefixes.iter();
        match status.unprotected {
            Some(reason) => Self::Unprotected(reason),
            None if status.ranges_direct => Self::Direct {
                has_public: ranges.any(|range| !is_in_local_scope(*range)),
            },
            None => Self::Blocked,
        }
    }
}

fn describe_tunnel(
    tunnel: &HomeTunnel,
    state: &HomeTunnelState,
    problem: Option<HomeTunnelProblem>,
    ranges_now: RangesNow,
    now: i64,
) -> String {
    let ranges: Vec<_> = tunnel
        .routed_prefixes
        .iter()
        .map(IpNetwork::to_string)
        .collect();
    let server = endpoint(&tunnel.endpoint_host, tunnel.endpoint_port.into());
    let through_mullvad = BooleanOption::from(tunnel.route_through_mullvad);
    let unprotected = match ranges_now {
        RangesNow::Unprotected(reason) => Some(reason),
        RangesNow::Blocked | RangesNow::Direct { .. } => None,
    };
    [
        line(
            "WireGuard",
            &describe_state(tunnel.enabled, state, problem, ranges_now, now),
        ),
        describe_unprotected(unprotected).to_owned(),
        line("Server", &server),
        line("Through Mullvad", &through_mullvad.to_string()),
        line("Ranges", &list_or_none(&ranges)),
    ]
    .concat()
}

fn describe_state(
    enabled: bool,
    state: &HomeTunnelState,
    problem: Option<HomeTunnelProblem>,
    ranges_now: RangesNow,
    now: i64,
) -> String {
    let with_ranges = |reason: &str| match ranges_now {
        RangesNow::Blocked => format!("{reason}. Its ranges are blocked"),
        RangesNow::Direct { has_public: false } => format!("{reason}. Its ranges go directly"),
        RangesNow::Direct { has_public: true } => {
            format!("{reason}. Its ranges go directly, but public addresses stay blocked")
        }
        RangesNow::Unprotected(_) => reason.to_owned(),
    };
    // What only another import can put right is said for a tunnel that is off, too.
    if !enabled && *state != HomeTunnelState::CredentialsUnavailable {
        return with_ranges("Off");
    }
    match state {
        HomeTunnelState::Connected {
            last_handshake_unix_seconds,
        } => {
            let seconds = now.saturating_sub(*last_handshake_unix_seconds).max(0);
            format!("Connected, last handshake {seconds} seconds ago")
        }
        HomeTunnelState::Connecting | HomeTunnelState::CarrierFailed => match problem {
            Some(problem) => with_ranges(describe_problem(problem)),
            None if *state == HomeTunnelState::Connecting => "Connecting".to_owned(),
            None => with_ranges("Failed, trying again"),
        },
        HomeTunnelState::Inactive => with_ranges("Not running"),
        HomeTunnelState::WaitingForMullvad => with_ranges("Waiting for Mullvad to connect"),
        HomeTunnelState::WaitingForNetwork => with_ranges("Waiting until the network is known"),
        HomeTunnelState::CredentialsUnavailable => {
            with_ranges("Its keys are gone or damaged. Import the tunnel again")
        }
        HomeTunnelState::PausedByCondition { reason } => match reason {
            HomePauseReason::MatchingGroup(group) => {
                with_ranges(&format!("Paused on {}", describe_group(group)))
            }
            HomePauseReason::NoMatch => with_ranges("Paused, not on one of its networks"),
            HomePauseReason::Unknown => with_ranges("Paused, the Wi-Fi name is not known"),
        },
    }
}

fn describe_problem(problem: HomeTunnelProblem) -> &'static str {
    match problem {
        HomeTunnelProblem::KeysUnreadable => "Its keys can't be read now, trying again",
        HomeTunnelProblem::ServerNotFound => "The server's name was not found, trying again",
        HomeTunnelProblem::NoNetwork => "There is no network, trying again",
        HomeTunnelProblem::NoAnswer => "No answer from the server, trying again",
        HomeTunnelProblem::SystemRefused => "The system refused the tunnel, trying again",
        HomeTunnelProblem::ConfigurationUnusable => {
            "Its configuration can't be used here, trying again"
        }
        HomeTunnelProblem::MullvadNotConnected => "Waiting for Mullvad to connect",
    }
}

async fn set_enabled(enabled: bool) -> Result<()> {
    change_tunnel(|tunnel| tunnel.enabled = enabled).await?;
    println!("Turned WireGuard {}", BooleanOption::from(enabled));
    Ok(())
}

async fn set_through_mullvad(through_mullvad: bool) -> Result<()> {
    change_tunnel(|tunnel| tunnel.route_through_mullvad = through_mullvad).await?;
    println!(
        "Set WireGuard through Mullvad: {}",
        BooleanOption::from(through_mullvad)
    );
    Ok(())
}

async fn show_ranges() -> Result<()> {
    let mut rpc = MullvadProxyClient::new().await?;
    for range in &the_tunnel(&mut current_policy(&mut rpc).await?)?.routed_prefixes {
        println!("{range}");
    }
    Ok(())
}

async fn set_ranges(ranges: Vec<IpNetwork>) -> Result<()> {
    let ranges = checked_ranges(&ranges)?;
    let mut unreachable = vec![];
    change_tunnel(|tunnel| {
        unreachable = outside(&ranges, &tunnel.peer_allowed_ips);
        tunnel.routed_prefixes = ranges;
    })
    .await?;
    println!("Changed the ranges of the WireGuard tunnel");
    for part in unreachable {
        println!("{part} is not in the AllowedIPs of the import, so it is only blocked");
    }
    Ok(())
}

async fn show_conditions() -> Result<()> {
    let mut rpc = MullvadProxyClient::new().await?;
    let mut policy = current_policy(&mut rpc).await?;
    let conditions = &the_tunnel(&mut policy)?.conditions;
    let network = rpc.get_home_tunnel_status().await?.network;
    print!("{}", describe_conditions(conditions, network.as_ref()));
    Ok(())
}

async fn change_conditions(command: Conditions) -> Result<()> {
    change_policy(|policy| set_conditions(&mut the_tunnel(policy)?.conditions, command)).await?;
    println!("Changed the conditions of the WireGuard tunnel");
    Ok(())
}

fn set_conditions(conditions: &mut HomeConditions, command: Conditions) -> Result<()> {
    let (mode, networks) = match command {
        Conditions::Get => return Ok(()),
        Conditions::Off => {
            conditions.enabled = false;
            return Ok(());
        }
        Conditions::On => {
            ensure!(
                !conditions.groups.is_empty(),
                "There are no conditions. Set them with \"pause-on\" or \"only-on\""
            );
            conditions.enabled = true;
            return Ok(());
        }
        Conditions::PauseOn(networks) => (HomeConditionMode::PauseOnMatch, networks),
        Conditions::OnlyOn(networks) => (HomeConditionMode::ConnectOnlyOnMatch, networks),
    };
    let groups = networks.groups()?;
    ensure!(
        groups.len() <= MAX_CONDITION_GROUPS,
        "At most {MAX_CONDITION_GROUPS} groups are possible"
    );
    *conditions = HomeConditions {
        enabled: true,
        mode,
        groups,
    };
    Ok(())
}

impl NetworkList {
    /// Each one once.
    fn groups(self) -> Result<Vec<HomeConditionGroup>> {
        let mut groups = vec![];
        let cidrs = self.range.into_iter().map(canonical).collect();
        let alone = OldConditions {
            ssids: wifi_names(&self.wifi)?,
            cidrs,
        };
        for group in self.group.into_iter().chain(alone.groups()) {
            if !groups.contains(&group) {
                groups.push(group);
            }
        }
        Ok(groups)
    }
}

/// The range that an address with a prefix is in.
fn canonical(range: Ipv4Network) -> Ipv4Network {
    Ipv4Network::new(range.network(), range.prefix()).expect("the same prefix")
}

/// `wifi=NAME`, `wifi`, `ethernet` or `range=RANGE`, and the first three also with `,range=RANGE`. A
/// name can have a comma.
fn parse_group(text: &str) -> Result<HomeConditionGroup> {
    let (network, range) = match text.strip_prefix("range=") {
        Some(range) => (None, Some(range)),
        None => match text.rsplit_once(",range=") {
            Some((network, range)) => (Some(network), Some(range)),
            None => (Some(text), None),
        },
    };
    let network = match network {
        None => GroupNetwork::Any,
        Some("wifi") => GroupNetwork::AnyWifi,
        Some("ethernet") => GroupNetwork::Ethernet,
        Some(network) => {
            let name = network.strip_prefix("wifi=").with_context(|| {
                "A group is \"wifi=NAME\", \"wifi\", \"ethernet\" or \"range=RANGE\", \
                 and can end with \",range=RANGE\""
            })?;
            GroupNetwork::Wifi(wifi_names(&[name.to_owned()])?.remove(0))
        }
    };
    let range = range.map(|range| {
        let range = range.parse::<Ipv4Network>();
        range.context("A range is written like 192.168.1.0/24")
    });
    Ok(HomeConditionGroup {
        network,
        cidr: range.transpose()?.map(canonical),
    })
}

fn describe_conditions(
    conditions: &HomeConditions,
    network: Option<&HomeConditionNetwork>,
) -> String {
    let mode = match conditions.mode {
        HomeConditionMode::PauseOnMatch => "Paused on these networks",
        HomeConditionMode::ConnectOnlyOnMatch => "Only on these networks",
    };
    let mut text = line(
        "Conditions",
        &BooleanOption::from(conditions.enabled).to_string(),
    );
    if !conditions.groups.is_empty() {
        text += &line("Tunnel", mode);
    }
    for (index, group) in conditions.groups.iter().enumerate() {
        text += &line(&format!("Group {}", index + 1), &describe_group(group));
    }
    text + &line("This network", &describe_network(network))
}

fn describe_group(group: &HomeConditionGroup) -> String {
    let network = match &group.network {
        GroupNetwork::Any => "Any network".to_owned(),
        GroupNetwork::AnyWifi => "Any Wi-Fi".to_owned(),
        GroupNetwork::Wifi(name) => format!("Wi-Fi {}", wifi_name(name)),
        GroupNetwork::Ethernet => "Ethernet".to_owned(),
    };
    match group.cidr {
        Some(range) => format!("{network}, {range}"),
        None => network,
    }
}

fn describe_network(network: Option<&HomeConditionNetwork>) -> String {
    let Some(network) = network else {
        return "not known".to_owned();
    };
    let kind = match (network.transport, &network.ssid) {
        (HomeConditionTransport::Wifi, Some(name)) => format!("Wi-Fi {}", wifi_name(name)),
        (HomeConditionTransport::Wifi, None) => "Wi-Fi, its name is not known".to_owned(),
        (HomeConditionTransport::Ethernet, _) => "Ethernet".to_owned(),
        (HomeConditionTransport::Cellular, _) => "Cellular".to_owned(),
        (HomeConditionTransport::Other, _) => "Other".to_owned(),
    };
    let addresses = network.addresses.iter().map(Ipv4Network::to_string);
    [kind]
        .into_iter()
        .chain(addresses)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Each name once.
pub(super) fn wifi_names(names: &[String]) -> Result<Vec<SsidIdentity>> {
    let mut found = vec![];
    for name in names {
        let identity = SsidIdentity::from_bytes(name.clone().into_bytes());
        let identity = identity.context("A Wi-Fi name has 1 to 32 bytes")?;
        if !found.contains(&identity) {
            found.push(identity);
        }
    }
    Ok(found)
}

/// A name is bytes, and need not be text.
pub(super) fn wifi_name(name: &SsidIdentity) -> String {
    match std::str::from_utf8(name.bytes()) {
        Ok(text) if !text.chars().any(char::is_control) => text.to_owned(),
        _ => format!("(bytes {})", name.encoded_bytes()),
    }
}

/// The parts of the ranges that the tunnel can't carry, because it was imported without them.
fn outside(ranges: &[IpNetwork], allowed: &[IpNetwork]) -> Vec<IpNetwork> {
    let parts_of = |range: &IpNetwork| {
        let same_family = |allowed: &&IpNetwork| allowed.is_ipv4() == range.is_ipv4();
        let allowed: Vec<_> = allowed.iter().filter(same_family).copied().collect();
        range.sub_all(allowed).collect::<Vec<_>>()
    };
    ranges.iter().flat_map(parts_of).collect()
}

/// Each range once, and written with its first address.
fn checked_ranges(ranges: &[IpNetwork]) -> Result<Vec<IpNetwork>> {
    let mut checked = vec![];
    for range in ranges {
        ensure!(range.prefix() != 0, "{range} is every address, not a range");
        let range = IpNetwork::new(range.network(), range.prefix())?;
        if !checked.contains(&range) {
            checked.push(range);
        }
    }
    Ok(checked)
}

async fn delete(assume_yes: bool) -> Result<()> {
    let mut rpc = MullvadProxyClient::new().await?;
    let mut policy = current_policy(&mut rpc).await?;
    the_tunnel(&mut policy)?;
    let question = "This deletes the WireGuard tunnel and its keys. Continue?";
    if !assume_yes && !receive_confirmation(question, false).await {
        return Ok(());
    }
    rpc.delete_home_tunnel(&policy).await?;
    println!("Deleted the WireGuard tunnel");
    Ok(())
}

async fn change_tunnel(change: impl FnOnce(&mut HomeTunnel)) -> Result<()> {
    change_policy(|policy| {
        change(the_tunnel(policy)?);
        Ok(())
    })
    .await
}

/// The daemon refuses the change if someone else has changed the settings meanwhile.
pub(crate) async fn change_policy(
    change: impl FnOnce(&mut LocalNetworkAccess) -> Result<()>,
) -> Result<()> {
    let mut rpc = MullvadProxyClient::new().await?;
    let expected = current_policy(&mut rpc).await?;
    let mut policy = expected.clone();
    change(&mut policy)?;
    rpc.set_local_network_access(&policy, &expected).await?;
    Ok(())
}

pub(super) async fn current_policy(rpc: &mut MullvadProxyClient) -> Result<LocalNetworkAccess> {
    let settings = rpc.get_settings().await?;
    let policy = settings.local_network_access.policy;
    policy.context("This version can't read the daemon's WireGuard settings")
}

fn the_tunnel(policy: &mut LocalNetworkAccess) -> Result<&mut HomeTunnel> {
    match policy.home_tunnels.first_mut() {
        Some(tunnel) => Ok(tunnel),
        None => bail!("There is no WireGuard tunnel. Import one with \"wireguard import\""),
    }
}

pub(super) fn line(name: &str, value: &str) -> String {
    format!("{:<17}{value}\n", format!("{name}:"))
}

pub(super) fn list_or_none(entries: &[String]) -> String {
    match entries {
        [] => "none".to_owned(),
        entries => entries.join(", "),
    }
}

fn endpoint(host: &str, port: u32) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

#[cfg(test)]
pub(super) fn test_tunnel() -> HomeTunnel {
    tests::tunnel()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cli;
    use clap::Parser;
    use std::cell::Cell;

    fn parse(arguments: &str) -> Result<Wireguard, clap::Error> {
        let arguments = ["krtek", "wireguard"]
            .into_iter()
            .chain(arguments.split(' '));
        Cli::try_parse_from(arguments).map(|cli| match cli {
            Cli::Wireguard(command) => command,
            other => panic!("another command: {other:?}"),
        })
    }

    fn ranges(list: &[&str]) -> Vec<IpNetwork> {
        list.iter().map(|range| range.parse().unwrap()).collect()
    }

    pub(super) fn tunnel() -> HomeTunnel {
        HomeTunnel {
            id: Default::default(),
            enabled: true,
            route_through_mullvad: false,
            conditions: Default::default(),
            routed_prefixes: ranges(&["192.168.50.0/24", "fd50::/64"]),
            peer_allowed_ips: vec![],
            addresses: vec![],
            endpoint_host: "2001:db8::1".into(),
            endpoint_port: 51820,
            peer_public_key: [1; 32],
            persistent_keepalive: None,
            mtu: None,
            dns_servers: vec![],
            secret_ref: Default::default(),
            amnezia: None,
        }
    }

    #[test]
    fn commands_are_understood() {
        assert!(matches!(
            parse("import -").unwrap(),
            Wireguard::Import { file, assume_yes: false } if file == "-"
        ));
        assert!(matches!(
            parse("import -y home.conf").unwrap(),
            Wireguard::Import { file, assume_yes: true } if file == "home.conf"
        ));
        assert!(matches!(parse("status").unwrap(), Wireguard::Status));
        assert!(matches!(parse("on").unwrap(), Wireguard::On));
        assert!(matches!(parse("off").unwrap(), Wireguard::Off));
        assert!(matches!(
            parse("delete").unwrap(),
            Wireguard::Delete { assume_yes: false }
        ));
        assert!(matches!(
            parse("ranges get").unwrap(),
            Wireguard::Ranges(Ranges::Get)
        ));
        let Wireguard::Ranges(Ranges::Set { ranges: found }) =
            parse("ranges set 192.168.50.0/24 fd50::/64").unwrap()
        else {
            panic!("another command");
        };
        assert_eq!(found, ranges(&["192.168.50.0/24", "fd50::/64"]));
        for (word, expected) in [("on", true), ("off", false)] {
            let command = parse(&format!("through-mullvad {word}")).unwrap();
            assert!(matches!(
                command,
                Wireguard::ThroughMullvad { policy } if *policy == expected
            ));
        }
        for wrong in ["import", "ranges set", "ranges set home", "through-mullvad"] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn conditions_are_set_kept_while_off_and_shown() {
        let mut conditions = HomeConditions::default();
        let mut run = |command: &str| {
            let Wireguard::Conditions(command) = parse(command).unwrap() else {
                panic!("another command");
            };
            set_conditions(&mut conditions, command).map(|()| conditions.clone())
        };
        assert!(run("conditions on").is_err(), "there are none yet");
        let paused = run("conditions pause-on --wifi Home --range 192.168.1.7/24").unwrap();
        assert!(paused.enabled && paused.mode == HomeConditionMode::PauseOnMatch);
        let described = |conditions: &HomeConditions| -> Vec<_> {
            conditions.groups.iter().map(describe_group).collect()
        };
        let expected = ["Wi-Fi Home", "Any network, 192.168.1.0/24"];
        assert_eq!(described(&paused), expected);
        let off = run("conditions off").unwrap();
        assert!(!off.enabled && off.groups == paused.groups);
        assert!(run("conditions on").unwrap() == paused);
        let only = run("conditions only-on --wifi Work").unwrap();
        assert_eq!(only.mode, HomeConditionMode::ConnectOnlyOnMatch);
        assert_eq!(described(&only), ["Wi-Fi Work"]);
        let groups = run(
            "conditions pause-on --group wifi=a,b,range=10.4.0.7/16 --group ethernet \
             --group ethernet --group wifi,range=10.4.0.0/16 --group range=10.5.0.0/16 \
             --range 10.5.0.0/16",
        );
        let expected = [
            "Wi-Fi a,b, 10.4.0.0/16",
            "Ethernet",
            "Any Wi-Fi, 10.4.0.0/16",
            "Any network, 10.5.0.0/16",
        ];
        assert_eq!(described(&groups.unwrap()), expected);
        for wrong in [
            "conditions pause-on",
            "conditions only-on --range home",
            "conditions pause-on --group home",
            "conditions pause-on --group wifi=",
            "conditions pause-on --group ethernet,range=home",
        ] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
        let too_many =
            (0..=MAX_CONDITION_GROUPS).map(|index| format!(" --range 10.{index}.0.0/16"));
        let too_many = "conditions pause-on".to_owned() + &too_many.collect::<String>();
        assert!(run(&too_many).is_err());

        let network = HomeConditionNetwork {
            transport: HomeConditionTransport::Wifi,
            ssid: SsidIdentity::from_bytes(b"\xffcafe".to_vec()),
            addresses: vec!["192.168.7.5/24".parse().unwrap()],
        };
        assert_eq!(
            describe_conditions(&paused, Some(&network)),
            "Conditions:      on\n\
             Tunnel:          Paused on these networks\n\
             Group 1:         Wi-Fi Home\n\
             Group 2:         Any network, 192.168.1.0/24\n\
             This network:    Wi-Fi (bytes ff63616665), 192.168.7.5/24\n"
        );
    }

    #[test]
    fn ranges_are_written_with_their_first_address_and_once() {
        let checked = checked_ranges(&ranges(&["192.168.50.7/24", "192.168.50.0/24", "10.1.2.3"]));
        assert_eq!(
            checked.unwrap(),
            ranges(&["192.168.50.0/24", "10.1.2.3/32"])
        );
        for everything in ["0.0.0.0/0", "::/0"] {
            assert!(checked_ranges(&ranges(&[everything])).is_err());
        }
    }

    #[test]
    fn parts_outside_of_the_import_are_found() {
        let allowed = ranges(&[
            "192.168.50.0/25",
            "192.168.50.128/25",
            "192.168.60.0/25",
            "fd50::/64",
        ]);
        let outside_of = |range: &str| outside(&ranges(&[range]), &allowed);
        // Two halves together are the whole.
        for covered in ["192.168.50.0/24", "192.168.50.7/32", "fd50::7/128"] {
            assert_eq!(outside_of(covered), [], "{covered}");
        }
        assert_eq!(
            outside_of("192.168.60.0/24"),
            ranges(&["192.168.60.128/25"])
        );
        assert_eq!(outside_of("10.0.0.0/8"), ranges(&["10.0.0.0/8"]));
        assert_eq!(outside_of("fd60::/64"), ranges(&["fd60::/64"]));
    }

    fn policy(tunnel: Option<HomeTunnel>) -> LocalNetworkAccess {
        LocalNetworkAccess {
            home_tunnels: tunnel.into_iter().collect(),
            ..Default::default()
        }
    }

    /// Compares and replaces as the daemon does. Before its call number `import_at` another
    /// client imports a tunnel.
    #[derive(Default)]
    struct Daemon {
        saved: LocalNetworkAccess,
        expected: Option<LocalNetworkAccess>,
        calls: usize,
        import_at: Option<usize>,
    }

    impl Daemon {
        fn call(&mut self) {
            if self.import_at == Some(self.calls) {
                self.saved = policy(Some(tunnel()));
            }
            self.calls += 1;
        }
    }

    impl Importer for Daemon {
        async fn preview(&mut self, _: Vec<u8>) -> Result<types::HomeImportPreview> {
            self.call();
            self.expected = Some(self.saved.clone());
            Ok(Default::default())
        }

        async fn policy(&mut self) -> Result<LocalNetworkAccess> {
            self.call();
            Ok(self.saved.clone())
        }

        async fn confirm(&mut self, _: Option<types::HomeImportDraft>) -> Result<bool> {
            self.call();
            if self.expected.replace(self.saved.clone()) != Some(self.saved.clone()) {
                return Ok(false);
            }
            self.expected = None;
            let mut imported = tunnel();
            imported.endpoint_host = "imported.example".into();
            self.saved = policy(Some(imported));
            Ok(true)
        }

        async fn cancel(&mut self, _: Option<types::HomeImportDraft>) -> Result<()> {
            self.call();
            self.expected = None;
            Ok(())
        }
    }

    /// Returns what the import said, and whether it asked.
    async fn import_with(daemon: &mut Daemon, consent: bool) -> (Result<bool>, bool) {
        let asked = Cell::new(false);
        let result = import_into(daemon, vec![], async || {
            asked.set(true);
            Ok(consent)
        });
        (result.await, asked.get())
    }

    #[tokio::test]
    async fn a_tunnel_that_appears_meanwhile_is_never_replaced_unasked() {
        for import_at in 0..3 {
            let mut daemon = Daemon {
                import_at: Some(import_at),
                ..Default::default()
            };
            let (result, asked) = import_with(&mut daemon, false).await;
            assert!(!matches!(result, Ok(true)), "before call {import_at}");
            assert!(asked, "before call {import_at}");
            assert!(daemon.saved == policy(Some(tunnel())) && daemon.expected.is_none());

            let mut daemon = Daemon {
                import_at: Some(import_at),
                ..Default::default()
            };
            let (result, asked) = import_with(&mut daemon, true).await;
            assert!(result.unwrap() && asked, "before call {import_at}");
            assert!(daemon.saved != policy(Some(tunnel())));
        }
    }

    #[tokio::test]
    async fn a_tunnel_is_replaced_with_consent_and_the_draft_dropped_without() {
        let mut daemon = Daemon::default();
        let (result, asked) = import_with(&mut daemon, false).await;
        assert!(result.unwrap() && !asked, "there was nothing to replace");

        let before = daemon.saved.clone();
        let (result, asked) = import_with(&mut daemon, false).await;
        assert!(!result.unwrap() && asked);
        assert!(daemon.saved == before && daemon.expected.is_none());

        daemon.saved = policy(Some(tunnel()));
        let (result, asked) = import_with(&mut daemon, true).await;
        assert!(result.unwrap() && asked);
        assert!(daemon.saved == before);
    }

    #[test]
    fn the_status_says_when_ranges_are_blocked() {
        let connected = HomeTunnelState::Connected {
            last_handshake_unix_seconds: 100,
        };
        let text = describe_tunnel(&tunnel(), &connected, None, RangesNow::Blocked, 107);
        assert_eq!(
            text,
            "WireGuard:       Connected, last handshake 7 seconds ago\n\
             Server:          [2001:db8::1]:51820\n\
             Through Mullvad: off\n\
             Ranges:          192.168.50.0/24, fd50::/64\n"
        );
        let is_blocked = |enabled, state| {
            describe_state(enabled, &state, None, RangesNow::Blocked, 107)
                .ends_with(". Its ranges are blocked")
        };
        assert!(is_blocked(false, HomeTunnelState::Inactive));
        let damaged = describe_state(
            false,
            &HomeTunnelState::CredentialsUnavailable,
            None,
            RangesNow::Blocked,
            107,
        );
        assert!(damaged.contains("Import the tunnel again"), "{damaged}");
        assert!(!is_blocked(true, connected));
        let unreadable = Some(HomeTunnelProblem::KeysUnreadable);
        let text = describe_state(
            true,
            &HomeTunnelState::Connecting,
            unreadable,
            RangesNow::Blocked,
            107,
        );
        assert_eq!(
            text,
            "Its keys can't be read now, trying again. Its ranges are blocked"
        );
        let silent = Some(HomeTunnelProblem::NoAnswer);
        let lost = RangesNow::Unprotected(UnprotectedReason::Interrupted);
        for state in [HomeTunnelState::Connecting, HomeTunnelState::CarrierFailed] {
            let text = describe_state(true, &state, silent, lost, 107);
            assert_eq!(text, "No answer from the server, trying again");
        }
        for state in [
            HomeTunnelState::WaitingForMullvad,
            HomeTunnelState::WaitingForNetwork,
            HomeTunnelState::CredentialsUnavailable,
            HomeTunnelState::CarrierFailed,
        ] {
            assert!(is_blocked(true, state));
        }
    }

    #[test]
    fn at_home_the_status_names_the_group_and_says_that_the_ranges_go_directly() {
        let mut status = LocalNetworkStatus::from_observation(&Default::default(), None);
        let now = |status: &LocalNetworkStatus, enabled, state: &HomeTunnelState| {
            describe_state(enabled, state, None, RangesNow::of(status, &tunnel()), 107)
        };
        let paused = HomeTunnelState::PausedByCondition {
            reason: HomePauseReason::MatchingGroup(
                parse_group("ethernet,range=10.4.0.0/16").unwrap(),
            ),
        };
        let off = HomeTunnelState::Inactive;
        for (is_direct, ranges) in [(false, "are blocked"), (true, "go directly")] {
            status.ranges_direct = is_direct;
            let expected = format!("Paused on Ethernet, 10.4.0.0/16. Its ranges {ranges}");
            assert_eq!(now(&status, true, &paused), expected);
            assert_eq!(
                now(&status, false, &off),
                format!("Off. Its ranges {ranges}")
            );
        }
        status.unprotected = Some(UnprotectedReason::Interrupted);
        assert_eq!(now(&status, false, &off), "Off");
    }

    #[test]
    fn the_status_says_that_public_addresses_stay_blocked_at_home() {
        let mut status = LocalNetworkStatus::from_observation(&Default::default(), None);
        status.ranges_direct = true;
        let exception = ", but public addresses stay blocked";
        for (list, has_public) in [
            (&["10.4.0.0/16", "fd50::/64"][..], false),
            (&["10.4.0.0/16", "9.9.9.9/32"], true),
            (&["0.0.0.0/1"], true),
            (&["100.64.0.0/10"], true),
        ] {
            let tunnel = HomeTunnel {
                routed_prefixes: ranges(list),
                enabled: false,
                ..tunnel()
            };
            let now = RangesNow::of(&status, &tunnel);
            let text = describe_tunnel(&tunnel, &HomeTunnelState::Inactive, None, now, 107);
            assert!(text.contains("Its ranges go directly"), "{text}");
            assert_eq!(text.contains(exception), has_public, "{text}");
        }
    }

    #[test]
    fn ranges_that_are_not_held_are_never_called_blocked() {
        let unprotected = RangesNow::Unprotected(UnprotectedReason::Interrupted);
        for state in [HomeTunnelState::Inactive, HomeTunnelState::CarrierFailed] {
            for enabled in [true, false] {
                let tunnel = HomeTunnel {
                    enabled,
                    ..tunnel()
                };
                let text = describe_tunnel(&tunnel, &state, None, unprotected, 107);
                assert!(!text.contains("are blocked"), "{text}");
                assert!(text.contains("\nNot protected: "), "{text}");
            }
        }
    }

    #[test]
    fn a_refusal_says_why_and_names_the_setting() {
        use types::home_import_refusal::{Fault, Reason};
        let describe = |reason, field: &str| {
            describe_refusal(&types::HomeImportRefusal {
                reason,
                field: field.into(),
                ..Default::default()
            })
        };
        let mut texts: Vec<_> = (0..10).map(|reason| describe(reason, "MTU")).collect();
        assert_eq!(
            texts[Reason::InvalidField as usize],
            "MTU has a wrong value"
        );
        for (fault, expected) in [
            (Fault::Missing, "MTU is missing"),
            (Fault::Twice, "MTU is there twice"),
        ] {
            let refusal = types::HomeImportRefusal {
                reason: Reason::InvalidField.into(),
                field: "MTU".into(),
                fault: fault.into(),
            };
            assert_eq!(describe_refusal(&refusal), expected);
        }
        // A reason that this version does not know.
        assert_eq!(describe(99, ""), texts[Reason::Unrecognized as usize]);
        texts.sort();
        texts.dedup();
        assert_eq!(texts.len(), 10, "two reasons have the same words");
    }

    #[test]
    fn an_import_shows_what_was_left_out() {
        let preview = types::HomeImportPreview {
            endpoint_host: "home.example".into(),
            endpoint_port: 51820,
            addresses: vec!["10.50.0.2/32".into()],
            ignored: vec![types::home_import_preview::IgnoredDirective {
                section: "Interface".into(),
                key: "PostUp".into(),
                line: 4,
            }],
            ..Default::default()
        };
        let text = describe_import(&preview);
        assert!(text.contains("home.example:51820\n"));
        assert!(text.contains("Ranges:          none\n"));
        assert!(text.contains("wireguard ranges set"));
        assert!(text.contains("Ignored: PostUp in [Interface], line 4\n"));
    }

    #[test]
    fn a_configuration_is_read_up_to_the_limit() {
        assert_eq!(read_limited(&b"[Interface]"[..]).unwrap(), b"[Interface]");
        let read = read_limited(io::repeat(b' ')).unwrap();
        assert_eq!(read.len() as u64, LARGEST_CONFIGURATION + 1);
    }
}
