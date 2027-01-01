use super::{
    wireguard::{change_policy, current_policy, line, list_or_none},
    with_settings::with_settings,
};
use anyhow::{Context, Result, anyhow, bail};
use clap::{Subcommand, ValueEnum};
use mullvad_management_interface::{
    Code, Error, MullvadProxyClient,
    types::{ToolRouteInfo, tool_route_info::Kind},
};
use mullvad_types::settings::local_network_access::{
    LocalBypassRule, LocalNetworkAccess,
    home_tunnel::HomeTunnelState,
    split_dns::{
        SplitDnsPathMode, SplitDnsPolicyError, SuffixMatcher, TunnelDnsAssociation,
        resolve_effective_split_dns_mode,
    },
    status::{
        BlockedDnsReason, BlockedDnsServer, LocalNetworkStatus, RuleState, SplitDnsAnswers,
        SplitDnsState, SplitDnsWay,
    },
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

    /// Set the DNS server for the listed domains. On networks that pause WireGuard, their own one is
    /// asked instead of a server behind the tunnel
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
    let states = async |rpc: &mut MullvadProxyClient| {
        let status = rpc.get_local_network_status().await?;
        Ok((status, rpc.get_home_tunnel_status().await?))
    };
    let (policy, (status, tunnel)) = with_settings(&mut rpc, current_policy, states).await?;
    let route = match policy.split_dns.home_resolver {
        Some(server) => if_available(rpc.inspect_ping_route(server).await)?,
        None => None,
    };
    let way = route.map(|route| route.kind());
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

/// Whether the local rule of split DNS leads to its server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocalWay {
    Open,
    /// The rule is in use, but not for this address. The system's own routes can refuse it.
    NotToServer,
    NotInUse,
}

impl LocalWay {
    /// `way` is the one that an app's packet to the server would take. Without it, nobody can tell.
    fn of(policy: &LocalNetworkAccess, status: &LocalNetworkStatus, way: Option<Kind>) -> Self {
        let mut rules = status.rules.iter();
        let is_in_use = rules.any(|rule| {
            Some(rule.id) == policy.split_dns.local_rule_id && rule.state == RuleState::Forwarding
        });
        match (is_in_use, way) {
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

/// `way` is the one that an app's packet to the server would take. Without it, nobody can tell.
fn describe(
    policy: &LocalNetworkAccess,
    status: &LocalNetworkStatus,
    way: Option<Kind>,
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
    if let Some(answers) = &status.split_dns_answers {
        text += &describe_answers(answers, is_connected);
    }
    text += &describe_blocked(&status.blocked_dns);
    if dns.enabled && is_home(status) {
        return text;
    }
    let no_tunnel = (!is_connected).then_some("WireGuard is not connected");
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

/// Whether the conditions of the tunnel say that this is home, and its names are asked as without Krtek.
fn is_home(status: &LocalNetworkStatus) -> bool {
    let answers = status.split_dns_answers.as_ref();
    let way = answers.map(|answers| answers.way);
    matches!(
        way,
        Some(SplitDnsWay::ThisNetwork | SplitDnsWay::LikeOtherNames)
    )
}

/// Whom the domains are asked at right now. Nothing if nobody is, which [`describe`] explains.
fn describe_answers(answers: &SplitDnsAnswers, is_connected: bool) -> String {
    let servers = answers.servers.iter().map(ToString::to_string);
    let servers = servers.collect::<Vec<_>>().join(", ");
    let asked = match answers.way {
        SplitDnsWay::Nobody => return String::new(),
        SplitDnsWay::WireGuard if !is_connected => return String::new(),
        SplitDnsWay::WireGuard => format!("{servers}, through WireGuard"),
        SplitDnsWay::ThisNetwork => format!("{servers}, from this network"),
        SplitDnsWay::LocalRule => format!("{servers}, over the local rule"),
        SplitDnsWay::LikeOtherNames => "Like all other domains, because this network has no \
            private DNS server"
            .to_owned(),
    };
    line("Asked now", &asked)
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
    use mullvad_types::settings::local_network_access::status::InactiveReason;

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
                Some(Kind::WireguardTunnel),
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
            let text = describe(&policy, &status, Some(Kind::LocalWifiDirect), tunnel);
            let is_missing = text.ends_with("so the domains are not found\n");
            assert_eq!(!is_missing, is_found, "{way:?}, {in_use}, {through_tunnel}");
        }
        policy.split_dns.home_resolver = Some("192.168.50.53".parse().unwrap());
        set_way(&mut policy, Way::Local, Some("Home")).unwrap();
        // The rule is in use, but the system refuses the server's address.
        let refused = Some(Kind::Blocked);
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

    /// Where nobody is asked, the status says why instead.
    #[test]
    fn the_status_names_the_server_that_is_asked_now() {
        let mut policy = policy();
        set_domains(&mut policy, &["corp.home.".into()]).unwrap();
        policy.split_dns.home_resolver = Some("192.168.50.53".parse().unwrap());
        set_way(&mut policy, Way::Wireguard, None).unwrap();
        policy.split_dns.enabled = true;
        let connected = HomeTunnelState::Connected {
            last_handshake_unix_seconds: 1,
        };
        let text = |way, servers: &[&str], tunnel| {
            let mut status = LocalNetworkStatus::from_observation(&policy, None);
            status.split_dns_answers = Some(SplitDnsAnswers {
                way,
                servers: servers.iter().map(|one| one.parse().unwrap()).collect(),
            });
            describe(&policy, &status, None, tunnel)
        };
        let off = HomeTunnelState::Inactive;
        let asked = |text: &str| {
            let mut lines = text.lines();
            let line = lines.find_map(|line| line.strip_prefix("Asked now:"));
            line.map(|line| line.trim().to_owned())
        };
        const NOT_FOUND: &str = "WireGuard is not connected, so the domains are not found\n";
        for (way, servers, tunnel, expected) in [
            (
                SplitDnsWay::ThisNetwork,
                &["10.4.10.53", "10.4.10.54"][..],
                &off,
                Some("10.4.10.53, 10.4.10.54, from this network"),
            ),
            (
                SplitDnsWay::LikeOtherNames,
                &[],
                &off,
                Some("Like all other domains, because this network has no private DNS server"),
            ),
            (
                SplitDnsWay::WireGuard,
                &["192.168.50.53"],
                &connected,
                Some("192.168.50.53, through WireGuard"),
            ),
            (
                SplitDnsWay::WireGuard,
                &["192.168.50.53"],
                &HomeTunnelState::Connecting,
                None,
            ),
            (SplitDnsWay::Nobody, &[], &off, None),
        ] {
            let text = text(way, servers, tunnel);
            assert_eq!(asked(&text).as_deref(), expected, "{way:?}");
            assert_eq!(text.ends_with(NOT_FOUND), expected.is_none(), "{text}");
        }
    }
}
