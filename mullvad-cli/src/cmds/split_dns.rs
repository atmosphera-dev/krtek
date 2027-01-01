use super::wireguard::{change_policy, current_policy, line, list_or_none};
use anyhow::{Context, Result, anyhow, bail};
use clap::{Subcommand, ValueEnum};
use mullvad_management_interface::{
    Code, Error, MullvadProxyClient,
    types::{ToolRouteInfo, tool_route_info::Kind},
};
use mullvad_types::settings::local_network_access::{
    LocalBypassRule, LocalNetworkAccess,
    home_tunnel::{HomeConditionNetwork, HomeConditionTransport, HomeTunnelState},
    split_dns::{
        SplitDnsPathMode, SplitDnsPolicyError, SuffixMatcher, TunnelDnsAssociation,
        resolve_effective_split_dns_mode,
    },
    status::{BlockedDnsReason, BlockedDnsServer, LocalNetworkStatus, RuleState, SplitDnsState},
};
use std::net::IpAddr;

#[derive(Subcommand, Debug)]
pub enum SplitDns {
    /// Show the settings, and whether split DNS is in use
    Status,

    /// Look up the listed domains only at your own DNS server
    On,

    /// Look up every domain as usual
    Off,

    /// Manage the listed domains
    #[clap(subcommand)]
    Domains(Domains),

    /// Set the DNS server for the listed domains
    Server { address: IpAddr },

    /// Set the way to that server
    Through {
        way: Way,

        /// Name of the local rule that covers the server. Not for "wireguard"
        #[arg(required_if_eq_any([("way", "local"), ("way", "automatic")]))]
        rule: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum Domains {
    /// Show the domains
    Get,

    /// Replace the domains
    Set {
        /// For example "home.example". It includes everything below, such as nas.home.example
        #[arg(required = true)]
        domains: Vec<String>,
    },
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// The WireGuard tunnel
    Wireguard,
    /// The local network directly
    Local,
    /// The local network at home, and WireGuard when away
    Automatic,
}

impl SplitDns {
    pub async fn handle(self) -> Result<()> {
        match self {
            SplitDns::Status => status().await,
            SplitDns::On => set_enabled(true).await,
            SplitDns::Off => set_enabled(false).await,
            SplitDns::Domains(Domains::Get) => show_domains().await,
            SplitDns::Domains(Domains::Set { domains }) => {
                change_policy(|policy| set_domains(policy, &domains)).await?;
                println!("Changed the domains of split DNS");
                Ok(())
            }
            SplitDns::Server { address } => {
                change_policy(|policy| {
                    policy.split_dns.home_resolver = Some(address);
                    check(policy)
                })
                .await?;
                println!("Changed the server of split DNS");
                Ok(())
            }
            SplitDns::Through { way, rule } => {
                change_policy(|policy| set_way(policy, way, rule.as_deref())).await?;
                println!("Changed the way to the server of split DNS");
                Ok(())
            }
        }
    }
}

async fn status() -> Result<()> {
    let mut rpc = MullvadProxyClient::new().await?;
    let policy = current_policy(&mut rpc).await?;
    let status = rpc.get_local_network_status().await?;
    let tunnel = rpc.get_home_tunnel_status().await?;
    let route = match policy.split_dns.home_resolver {
        Some(server) => if_available(rpc.inspect_ping_route(server).await)?,
        None => None,
    };
    let way = route.map(|route| ServerWay::of(&route, tunnel.network.as_ref()));
    print!("{}", describe(&policy, &status, way, &tunnel.state));
    Ok(())
}

/// `None` where the system can't tell. Any other failure says nothing about the way.
fn if_available(route: Result<ToolRouteInfo, Error>) -> Result<Option<ToolRouteInfo>, Error> {
    match route {
        Err(Error::Rpc(status)) if status.code() == Code::Unimplemented => Ok(None),
        route => route.map(Some),
    }
}

/// The way that an app's packet to the server would take.
#[derive(Clone, Copy)]
struct ServerWay {
    kind: Kind,
    /// Into the network that the conditions of the tunnel look at. A Local rule can lead into another
    /// Wi-Fi that is connected too.
    is_own_network: bool,
}

impl ServerWay {
    fn of(route: &ToolRouteInfo, own: Option<&HomeConditionNetwork>) -> Self {
        Self {
            kind: route.kind(),
            is_own_network: own.is_some_and(|own| leads_into(route, own)),
        }
    }
}

fn leads_into(route: &ToolRouteInfo, network: &HomeConditionNetwork) -> bool {
    let transport = match network.transport {
        HomeConditionTransport::Wifi => Some("wifi"),
        HomeConditionTransport::Ethernet => Some("ethernet"),
        HomeConditionTransport::Cellular | HomeConditionTransport::Other => None,
    };
    let name = network.ssid.as_ref().map(|ssid| ssid.bytes());
    route.transport.as_deref() == transport
        && route.wifi_name.as_deref() == name.and_then(|name| str::from_utf8(name).ok())
}

/// Whether the server of the tunnel is on this network, because this is home. Not every address in
/// the ranges is: public ones stay blocked, the network can have no way to others, and a Local rule
/// can send them into another network. That one is never asked.
fn is_at_home(
    policy: &LocalNetworkAccess,
    status: &LocalNetworkStatus,
    way: Option<ServerWay>,
) -> bool {
    let is_in_range = |server| {
        let mut ranges = policy.selected_home_routes();
        ranges.any(|range| range.contains(server))
    };
    let server = policy.split_dns.home_resolver;
    status.ranges_direct
        && server.is_some_and(is_in_range)
        && way.is_some_and(|way| way.kind == Kind::LocalWifiDirect && way.is_own_network)
}

/// Whether the local rule of split DNS leads to its server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocalWay {
    Open,
    /// The rule is in use, but not for this address. The system's own routes can refuse it.
    NotToServer,
    NotInUse,
}

impl LocalWay {
    /// Without a `way`, nobody can tell.
    fn of(
        policy: &LocalNetworkAccess,
        status: &LocalNetworkStatus,
        way: Option<ServerWay>,
    ) -> Self {
        let mut rules = status.rules.iter();
        let is_in_use = rules.any(|rule| {
            Some(rule.id) == policy.split_dns.local_rule_id && rule.state == RuleState::Forwarding
        });
        match (is_in_use, way.map(|way| way.kind)) {
            (true, None | Some(Kind::LocalWifiDirect)) => Self::Open,
            (true, Some(_)) => Self::NotToServer,
            (false, _) => Self::NotInUse,
        }
    }

    /// `None` while it is open.
    fn problem(self) -> Option<&'static str> {
        match self {
            Self::Open => None,
            Self::NotToServer => Some("The local rule does not lead to the server"),
            Self::NotInUse => Some("The local rule is not in use"),
        }
    }
}

/// Without a `way`, nobody can tell.
fn describe(
    policy: &LocalNetworkAccess,
    status: &LocalNetworkStatus,
    way: Option<ServerWay>,
    tunnel: &HomeTunnelState,
) -> String {
    let dns = &policy.split_dns;
    let local = LocalWay::of(policy, status, way);
    let mode = resolve_effective_split_dns_mode(dns).ok();
    let server = dns.home_resolver.map(|server| server.to_string());
    let uses = |uses: fn(SplitDnsPathMode) -> bool| mode.is_some_and(uses);
    let is_connected = matches!(tunnel, HomeTunnelState::Connected { .. });
    let mut text = [
        line("Split DNS", describe_state(status.split_dns)),
        line("Domains", &list_or_none(&domains(policy))),
        line("Server", server.as_deref().unwrap_or("none")),
        line("Through", &describe_way(policy, mode)),
    ]
    .concat();
    text += &describe_blocked(&status.blocked_dns);
    let has_server = is_connected || is_at_home(policy, status, way);
    let no_tunnel = (!has_server).then_some("WireGuard is not connected");
    let missing = match (
        uses(SplitDnsPathMode::uses_local),
        uses(SplitDnsPathMode::uses_tunnel),
    ) {
        (false, true) => no_tunnel.map(str::to_owned),
        (true, false) => local.problem().map(str::to_owned),
        // While the rule is in use, there is no other way. Otherwise one of the two is enough.
        (true, true) if local == LocalWay::NotToServer => local.problem().map(str::to_owned),
        (true, true) => {
            let problems = local.problem().zip(no_tunnel);
            problems.map(|(local, tunnel)| format!("{local} and {tunnel}"))
        }
        (false, false) => None,
    };
    let Some(missing) = missing else {
        return text;
    };
    if dns.enabled {
        text += &format!("{missing}, so the domains are not found\n");
    }
    text
}

fn describe_state(state: SplitDnsState) -> &'static str {
    match state {
        SplitDnsState::NotReported => "Not reported",
        SplitDnsState::Off => "Off",
        SplitDnsState::Changing => "Changing",
        SplitDnsState::Active => "On",
        SplitDnsState::PortInUse => {
            "On, but another DNS server on this computer uses port 53, so system DNS is unchanged"
        }
        SplitDnsState::Failed => "Failed, trying again. The log says why",
    }
}

/// For systemd-resolved. Other programs may use these servers.
fn describe_blocked(servers: &[BlockedDnsServer]) -> String {
    if servers.is_empty() {
        return String::new();
    }
    let mut text: String = servers.iter().map(describe_blocked_server).collect();
    text += "systemd-resolved can't ask a blocked server, so names that only this one knows are not \
        found\n";
    text
}

fn describe_blocked_server(server: &BlockedDnsServer) -> String {
    let address = server.address;
    let origin = match &server.connection {
        Some(connection) => format!("{address} ({connection})"),
        None => format!("{address} (resolved.conf)"),
    };
    let reason = match &server.reason {
        BlockedDnsReason::SameDomain(domain) => {
            format!("It is also set for {domain}, so it would get names of your domains")
        }
        BlockedDnsReason::OneLabel(entry) => format!(
            "It would get the name \"{entry}\", because of ResolveUnicastSingleLabel=yes. Turn that \
            off, or remove \"{entry}\" from your domains"
        ),
        BlockedDnsReason::EarlierLookups => "Lookups from a moment ago could still take names of \
            your domains there. This ends after two minutes, or when you restart systemd-resolved"
            .to_owned(),
    };
    line("Blocked server", &format!("{origin}. {reason}"))
}

fn describe_way(policy: &LocalNetworkAccess, mode: Option<SplitDnsPathMode>) -> String {
    let dns = &policy.split_dns;
    let rule = policy
        .rules
        .iter()
        .find(|rule| Some(rule.id) == dns.local_rule_id)
        .map(|rule| rule.name.as_str());
    match (mode, rule) {
        (Some(SplitDnsPathMode::Tunnel), _) if dns.home_tunnel.is_some() => "WireGuard".to_owned(),
        (Some(SplitDnsPathMode::Local), Some(rule)) => format!("Local rule \"{rule}\""),
        (Some(SplitDnsPathMode::Automatic), Some(rule)) => {
            format!("Local rule \"{rule}\" at home, WireGuard when away")
        }
        _ => "none".to_owned(),
    }
}

/// Without the final dot.
fn domains(policy: &LocalNetworkAccess) -> Vec<String> {
    let domains = policy.split_dns.suffixes.iter();
    domains
        .map(|domain| domain.trim_end_matches('.').to_owned())
        .collect()
}

async fn show_domains() -> Result<()> {
    let mut rpc = MullvadProxyClient::new().await?;
    for domain in domains(&current_policy(&mut rpc).await?) {
        println!("{domain}");
    }
    Ok(())
}

async fn set_enabled(enabled: bool) -> Result<()> {
    change_policy(|policy| {
        policy.split_dns.enabled = enabled;
        check(policy)
    })
    .await?;
    let state = super::BooleanOption::from(enabled);
    println!("Turned split DNS {state}");
    Ok(())
}

fn set_domains(policy: &mut LocalNetworkAccess, domains: &[String]) -> Result<()> {
    for domain in domains {
        SuffixMatcher::compile([domain.as_str()])
            .map_err(|_| anyhow!("\"{domain}\" is not a domain. Use a name like home.example"))?;
    }
    policy.split_dns.suffixes = domains.to_vec();
    check(policy)
}

fn set_way(policy: &mut LocalNetworkAccess, way: Way, rule: Option<&str>) -> Result<()> {
    if way == Way::Wireguard && rule.is_some() {
        bail!("There is no local rule on the way through WireGuard");
    }
    let rule = rule.map(|name| find_rule(policy, name)).transpose()?;
    let rule = rule.map(|rule| rule.id);
    let tunnel = policy.home_tunnels.first().map(|tunnel| tunnel.id);
    if way != Way::Local && tunnel.is_none() {
        bail!("There is no WireGuard tunnel. Import one with \"wireguard import\"");
    }
    let tunnel = tunnel.map(|id| TunnelDnsAssociation {
        profile_id: Some(id),
    });
    let dns = &mut policy.split_dns;
    dns.local_rule_id = rule;
    dns.home_tunnel = tunnel.filter(|_| way != Way::Local);
    dns.path_mode = Some(match way {
        Way::Wireguard => SplitDnsPathMode::Tunnel,
        Way::Local => SplitDnsPathMode::Local,
        Way::Automatic => SplitDnsPathMode::Automatic,
    });
    check(policy)
}

/// By name or by ID. The name has to be the only one.
pub(super) fn find_rule<'a>(
    policy: &'a LocalNetworkAccess,
    wanted: &str,
) -> Result<&'a LocalBypassRule> {
    let by_id = |rule: &&LocalBypassRule| rule.id.to_string() == wanted;
    let mut same_id = policy.rules.iter().filter(by_id);
    if let Some(rule) = same_id.next() {
        // Only in a damaged file. If they also have one name, it is the first of them.
        if same_id.any(|other| other.name != rule.name) {
            bail!("There are several local rules with this ID. Use the name instead");
        }
        return Ok(rule);
    }
    let mut named = policy.rules.iter().filter(|rule| rule.name == wanted);
    let rule = named.next();
    let rule = rule.with_context(|| format!("There is no local rule \"{wanted}\""))?;
    match named.next() {
        None => Ok(rule),
        Some(_) => bail!("There are several local rules \"{wanted}\". Use the ID instead"),
    }
}

/// Says what is missing in the words of these commands. The daemon would refuse it too.
fn check(policy: &LocalNetworkAccess) -> Result<()> {
    use SplitDnsPolicyError::*;
    let dns = &policy.split_dns;
    let Err(error) = dns.validate(&policy.rules, &policy.home_tunnels) else {
        return Ok(());
    };
    Err(match error {
        MissingSuffix => anyhow!("Set the domains first, with \"split-dns domains set\""),
        MissingResolver => anyhow!("Set the server first, with \"split-dns server\""),
        MissingAssociation | UnknownAssociation | ConflictingAssociations => {
            anyhow!("Set the way to the server first, with \"split-dns through\"")
        }
        ResolverNotCovered if dns.tunnel_association().is_none() => {
            anyhow!("The server is not in a range of that local rule")
        }
        ResolverNotCovered if dns.local_association().is_none() => {
            anyhow!("The server is not in the AllowedIPs of the WireGuard tunnel")
        }
        ResolverNotCovered => {
            anyhow!("The server has to be in the local rule and in the tunnel's AllowedIPs")
        }
        UnusableTunnelResolver => anyhow!("The tunnel can't reach a server with that address"),
        InvalidDomain => anyhow!(
            "One of the saved domains is not valid. Replace them first, with \"split-dns domains set\""
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cli, cmds::wireguard::test_tunnel};
    use clap::Parser;
    use mullvad_management_interface::Status;
    use mullvad_types::settings::local_network_access::{SsidIdentity, status::InactiveReason};

    fn parse(arguments: &str) -> Result<SplitDns, clap::Error> {
        let arguments = ["krtek", "split-dns"]
            .into_iter()
            .chain(arguments.split(' '));
        Cli::try_parse_from(arguments).map(|cli| match cli {
            Cli::SplitDns(command) => command,
            other => panic!("another command: {other:?}"),
        })
    }

    fn rule(id: u128, name: &str) -> LocalBypassRule {
        LocalBypassRule {
            id: format!("00000000-0000-0000-0000-{id:012}").parse().unwrap(),
            name: name.into(),
            enabled: true,
            cidrs: vec!["192.168.50.0/24".parse().unwrap()],
            ssid_ids: vec![],
        }
    }

    fn policy() -> LocalNetworkAccess {
        let mut tunnel = test_tunnel();
        tunnel.addresses = vec!["10.50.0.2/32".parse().unwrap()];
        tunnel.peer_allowed_ips = vec!["192.168.0.0/16".parse().unwrap()];
        LocalNetworkAccess {
            home_tunnels: vec![tunnel],
            rules: vec![rule(5, "Home")],
            ..Default::default()
        }
    }

    #[test]
    fn commands_are_understood() {
        assert!(matches!(parse("status").unwrap(), SplitDns::Status));
        assert!(matches!(parse("on").unwrap(), SplitDns::On));
        assert!(matches!(parse("off").unwrap(), SplitDns::Off));
        assert!(matches!(
            parse("domains set corp.home lan").unwrap(),
            SplitDns::Domains(Domains::Set { domains }) if domains == ["corp.home", "lan"]
        ));
        assert!(matches!(
            parse("server fd50::53").unwrap(),
            SplitDns::Server { address } if address.is_ipv6()
        ));
        assert!(matches!(
            parse("through wireguard").unwrap(),
            SplitDns::Through {
                way: Way::Wireguard,
                rule: None
            }
        ));
        assert!(matches!(
            parse("through automatic Home").unwrap(),
            SplitDns::Through { way: Way::Automatic, rule: Some(rule) } if rule == "Home"
        ));
        for wrong in ["domains set", "server home", "through local", "through"] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn what_is_missing_is_said_before_it_is_turned_on() {
        let mut policy = policy();
        let missing = |policy: &LocalNetworkAccess| {
            let mut on = policy.clone();
            on.split_dns.enabled = true;
            check(&on).map_err(|error| error.to_string())
        };
        assert!(missing(&policy).unwrap_err().contains("domains set"));
        assert!(set_domains(&mut policy, &["https://home".into()]).is_err());
        set_domains(&mut policy, &["corp.home".into()]).unwrap();
        assert!(missing(&policy).unwrap_err().contains("split-dns server"));
        policy.split_dns.home_resolver = Some("10.9.9.9".parse().unwrap());
        assert!(missing(&policy).unwrap_err().contains("split-dns through"));
        set_way(&mut policy, Way::Wireguard, None).unwrap();
        assert!(missing(&policy).unwrap_err().contains("AllowedIPs"));
        policy.split_dns.home_resolver = Some("192.168.50.53".parse().unwrap());
        assert_eq!(missing(&policy), Ok(()));
    }

    /// Somebody has edited the settings file. The daemon refuses such a policy too, also turned off.
    #[test]
    fn invalid_saved_domains_can_be_replaced_and_then_turned_off() {
        let mut policy = policy();
        policy.split_dns.enabled = true;
        policy.split_dns.suffixes = vec!["not a domain".into()];
        policy.split_dns.enabled = false;
        let refusal = check(&policy).unwrap_err().to_string();
        assert!(refusal.contains("\"split-dns domains set\""), "{refusal}");
        set_domains(&mut policy, &["corp.home".into()]).unwrap();
        assert!(check(&policy).is_ok());
    }

    #[test]
    fn each_way_has_what_belongs_to_it_and_nothing_else() {
        let mut policy = policy();
        for (way, rule, has_tunnel) in [
            (Way::Automatic, Some("Home"), true),
            (Way::Local, Some("Home"), false),
            (Way::Wireguard, None, true),
        ] {
            set_way(&mut policy, way, rule).unwrap();
            let dns = &policy.split_dns;
            assert_eq!(dns.local_rule_id.is_some(), rule.is_some(), "{way:?}");
            assert_eq!(dns.home_tunnel.is_some(), has_tunnel, "{way:?}");
            assert!(resolve_effective_split_dns_mode(dns).is_ok(), "{way:?}");
        }
        assert!(set_way(&mut policy, Way::Wireguard, Some("Home")).is_err());
        policy.home_tunnels.clear();
        assert!(set_way(&mut policy, Way::Automatic, Some("Home")).is_err());
    }

    #[test]
    fn a_rule_is_found_by_its_only_name_or_its_id() {
        let mut policy = policy();
        assert_eq!(find_rule(&policy, "Home").unwrap().name, "Home");
        assert!(find_rule(&policy, "home").is_err());
        policy.rules.push(rule(6, "Home"));
        assert!(find_rule(&policy, "Home").is_err());
        let id = policy.rules[1].id;
        assert_eq!(find_rule(&policy, &id.to_string()).unwrap().id, id);
    }

    #[test]
    fn the_status_names_each_blocked_server_with_its_reason() {
        assert_eq!(describe_blocked(&[]), "");
        let server = |connection: Option<&str>, reason| BlockedDnsServer {
            address: "192.0.2.1:853".parse().unwrap(),
            connection: connection.map(str::to_owned),
            reason,
        };
        let text = describe_blocked(&[
            server(
                Some("corp"),
                BlockedDnsReason::SameDomain("lab.home".into()),
            ),
            server(None, BlockedDnsReason::OneLabel("nas".into())),
            server(None, BlockedDnsReason::EarlierLookups),
        ]);
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 4);
        assert!(
            lines[0]
                .starts_with("Blocked server:  192.0.2.1:853 (corp). It is also set for lab.home,")
        );
        assert!(lines[1].contains("(resolved.conf)") && lines[1].contains("\"nas\""));
        assert!(lines[1].contains("ResolveUnicastSingleLabel=yes"));
        assert!(lines[2].contains("restart systemd-resolved"));
        assert!(lines[3].ends_with("are not found"));
    }

    fn into_own_network(kind: Kind) -> Option<ServerWay> {
        Some(ServerWay {
            kind,
            is_own_network: true,
        })
    }

    #[test]
    fn a_way_into_another_network_is_not_the_one_at_home() {
        let route = |transport: Option<&str>, wifi_name: Option<&str>| ToolRouteInfo {
            transport: transport.map(str::to_owned),
            wifi_name: wifi_name.map(str::to_owned),
            ..Default::default()
        };
        let network = |transport, ssid: Option<&[u8]>| HomeConditionNetwork {
            transport,
            ssid: ssid.and_then(|ssid| SsidIdentity::from_bytes(ssid.into())),
            addresses: vec![],
        };
        let cable = network(HomeConditionTransport::Ethernet, None);
        let home = network(HomeConditionTransport::Wifi, Some(b"home"));
        let unreadable = network(HomeConditionTransport::Wifi, Some(b"\xffhome"));
        for (route, own, is_own) in [
            (route(Some("ethernet"), None), Some(&cable), true),
            (route(Some("wifi"), Some("home")), Some(&home), true),
            (route(Some("wifi"), None), Some(&unreadable), true),
            (route(Some("wifi"), Some("other")), Some(&cable), false),
            (route(Some("wifi"), Some("other")), Some(&home), false),
            (route(Some("ethernet"), None), Some(&home), false),
            (route(Some("ethernet"), None), None, false),
        ] {
            assert_eq!(ServerWay::of(&route, own).is_own_network, is_own);
        }
    }

    #[test]
    fn a_failed_look_at_the_way_is_not_a_system_that_can_not_tell() {
        let failed = |code| if_available(Err(Status::new(code, "").into()));
        assert!(matches!(failed(Code::Unimplemented), Ok(None)));
        assert!(failed(Code::Unavailable).is_err());
        assert!(matches!(if_available(Ok(Default::default())), Ok(Some(_))));
    }

    #[test]
    fn the_status_says_when_the_domains_are_not_found() {
        let mut policy = policy();
        set_domains(&mut policy, &["corp.home.".into()]).unwrap();
        policy.split_dns.home_resolver = Some("192.168.50.53".parse().unwrap());
        set_way(&mut policy, Way::Wireguard, None).unwrap();
        policy.split_dns.enabled = true;
        let connected = HomeTunnelState::Connected {
            last_handshake_unix_seconds: 1,
        };
        let status = |policy: &LocalNetworkAccess, state: RuleState| {
            let mut status = LocalNetworkStatus::from_observation(policy, None);
            status.split_dns = SplitDnsState::Active;
            for rule in &mut status.rules {
                rule.state = state.clone();
            }
            status
        };
        let away = RuleState::Inactive(InactiveReason::DifferentWifi);
        assert_eq!(
            describe(
                &policy,
                &status(&policy, away.clone()),
                into_own_network(Kind::WireguardTunnel),
                &connected
            ),
            "Split DNS:       On\n\
             Domains:         corp.home\n\
             Server:          192.168.50.53\n\
             Through:         WireGuard\n"
        );
        // One way is enough, if it is one that split DNS may use.
        policy.rules = vec![rule(1, "Home")];
        for (way, in_use, through_tunnel, is_found) in [
            (Way::Wireguard, true, false, false),
            (Way::Local, true, false, true),
            (Way::Local, false, true, false),
            (Way::Automatic, true, false, true),
            (Way::Automatic, false, true, true),
            (Way::Automatic, false, false, false),
        ] {
            let name = (way != Way::Wireguard).then_some("Home");
            set_way(&mut policy, way, name).unwrap();
            let state = match in_use {
                true => RuleState::Forwarding,
                false => away.clone(),
            };
            let tunnel = match through_tunnel {
                true => &connected,
                false => &HomeTunnelState::Connecting,
            };
            let status = status(&policy, state);
            let text = describe(
                &policy,
                &status,
                into_own_network(Kind::LocalWifiDirect),
                tunnel,
            );
            let is_missing = text.ends_with("so the domains are not found\n");
            assert_eq!(!is_missing, is_found, "{way:?}, {in_use}, {through_tunnel}");
        }
        // At home the ranges of the tunnel go directly, and its server with them.
        let mut at_home = status(&policy, away.clone());
        at_home.ranges_direct = true;
        policy.home_tunnels[0].peer_allowed_ips = vec!["0.0.0.0/0".parse().unwrap()];
        let direct = into_own_network(Kind::LocalWifiDirect);
        let refused = into_own_network(Kind::Blocked);
        let elsewhere = direct.map(|way| ServerWay {
            is_own_network: false,
            ..way
        });
        let both = &[Way::Wireguard, Way::Automatic][..];
        for (server, range, server_way, ways, is_found) in [
            ("192.168.50.53", "192.168.50.0/24", direct, both, true),
            ("192.168.50.53", "192.168.50.0/24", None, both, false),
            // A Local rule sends it into another network.
            ("192.168.50.53", "192.168.50.0/24", elsewhere, both, false),
            ("192.168.50.53", "192.168.60.0/24", direct, both, false),
            // The network refuses it, or it is public, while another range does go directly.
            ("192.168.50.53", "192.168.50.0/24", refused, both, false),
            ("9.9.9.9", "9.9.9.9/32", refused, &both[..1], false),
        ] {
            policy.home_tunnels[0].routed_prefixes =
                vec![range.parse().unwrap(), "10.4.0.0/16".parse().unwrap()];
            policy.split_dns.home_resolver = Some(server.parse().unwrap());
            for &way in ways {
                let name = (way != Way::Wireguard).then_some("Home");
                set_way(&mut policy, way, name).unwrap();
                let tunnel = &HomeTunnelState::Inactive;
                let text = describe(&policy, &at_home, server_way, tunnel);
                let is_reachable = !text.ends_with("are not found\n");
                assert_eq!(is_reachable, is_found, "{way:?}, {server}, {range}");
            }
        }
        policy.split_dns.home_resolver = Some("192.168.50.53".parse().unwrap());
        set_way(&mut policy, Way::Local, Some("Home")).unwrap();
        // The rule is in use, but the system refuses the server's address.
        let status = status(&policy, RuleState::Forwarding);
        let local = LocalWay::of(&policy, &status, refused);
        assert_eq!(local, LocalWay::NotToServer);
        for way in [Way::Local, Way::Automatic] {
            set_way(&mut policy, way, Some("Home")).unwrap();
            for tunnel in [&HomeTunnelState::Connecting, &connected] {
                let text = describe(&policy, &status, refused, tunnel);
                let warning = "The local rule does not lead to the server, so the domains are not \
                               found\n";
                assert!(text.ends_with(warning), "{way:?}: {text}");
            }
        }
        // The daemon could not say.
        assert_eq!(LocalWay::of(&policy, &status, None), LocalWay::Open);
    }
}
