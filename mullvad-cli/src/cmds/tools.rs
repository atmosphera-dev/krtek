//! Ping and DNS check, in the words of the app.

use super::wireguard::line;
use anyhow::{Result, bail};
use mullvad_management_interface::{
    MullvadProxyClient,
    types::{
        DnsCheckAnswer, DnsCheckResponse, ToolRouteInfo,
        dns_check_answer::Outcome,
        tool_route_info::{BlockReason, Kind},
    },
};
use std::{net::IpAddr, process::Command};

// The DNS response codes that have a name here.
const NO_ERROR: u32 = 0;
const SERVER_FAILURE: u32 = 2;
const NO_SUCH_DOMAIN: u32 = 3;
const REFUSED: u32 = 5;

/// Nothing is sent to an address that is blocked. The way is looked up before and after each
/// packet, so that a reply is only shown for the way it really took.
pub async fn ping(host: String, count: u32) -> Result<()> {
    #[cfg(target_os = "linux")]
    if is_excluded(&std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default()) {
        bail!("This shows the way of apps that are not excluded. Run it without krtek-exclude.");
    }
    let mut rpc = MullvadProxyClient::new().await?;
    let address = match host.parse() {
        Ok(address) => address,
        Err(_) => {
            let answers = rpc.run_dns_check(host).await?;
            let Some(address) = first_address(&answers) else {
                bail!("Could not resolve the hostname.");
            };
            println!("Resolved IP: {address}");
            address
        }
    };
    let route = rpc.inspect_ping_route(address).await?;
    print!("{}", describe_route(&route));
    if route.kind() == Kind::Blocked {
        bail!("{}", describe_reason(&route));
    }
    let mut times = vec![];
    for _ in 0..count {
        if rpc.inspect_ping_route(address).await? != route {
            bail!("Network changed. Ping again.");
        }
        let echo = tokio::task::spawn_blocking(move || send_echo(address)).await??;
        if rpc.inspect_ping_route(address).await? != route {
            bail!("Network changed. Ping again.");
        }
        println!("{}", describe_echo(echo));
        times.push(echo.time());
    }
    println!("{}", summarize(&times));
    if times.iter().all(Option::is_none) {
        bail!("No replies");
    }
    Ok(())
}

pub async fn dns_check(domain: String) -> Result<()> {
    let mut rpc = MullvadProxyClient::new().await?;
    let response = rpc.run_dns_check(domain).await?;
    print!("{}", describe_answers(&response));
    if first_address(&response).is_none() {
        bail!("No address was found");
    }
    Ok(())
}

/// Whether this program was started as an excluded app, from the control groups that it is in. Its
/// packets take another way then than the one that is looked up.
#[cfg(target_os = "linux")]
fn is_excluded(groups: &str) -> bool {
    let mut parts = groups.lines().flat_map(|group| group.split('/'));
    parts.any(|part| part == talpid_cgroup::SPLIT_TUNNEL_CGROUP_NAME)
}

fn first_address(response: &DnsCheckResponse) -> Option<IpAddr> {
    let answers = response.answers.iter();
    answers
        .filter(|answer| answer.outcome() == Outcome::Response)
        .filter(|answer| answer.response_code == Some(NO_ERROR))
        .flat_map(|answer| &answer.addresses)
        .find_map(|address| address.parse().ok())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Echo {
    /// After this many milliseconds.
    Reply(f64),
    Timeout,
    Unreachable,
}

impl Echo {
    fn time(self) -> Option<f64> {
        match self {
            Echo::Reply(time) => Some(time),
            Echo::Timeout | Echo::Unreachable => None,
        }
    }
}

/// With the system's own program, which may do it without being root.
fn send_echo(address: IpAddr) -> Result<Echo> {
    let done = Command::new("ping")
        .args(["-c", "1", "-W", "2", &address.to_string()])
        .env("LC_ALL", "C")
        .output();
    let Ok(done) = done else {
        bail!("The program \"ping\" is not installed");
    };
    let said = [done.stdout, done.stderr].concat();
    Ok(read_echo(&String::from_utf8_lossy(&said)))
}

fn read_echo(said: &str) -> Echo {
    let time = said
        .split_once("time=")
        .and_then(|(_, rest)| rest.split_whitespace().next()?.parse().ok());
    let was_sent = said.contains("1 packets transmitted");
    let refusals = ["Unreachable", "unreachable", "not permitted", "prohibited"];
    match time {
        Some(time) => Echo::Reply(time),
        None if was_sent && !refusals.iter().any(|word| said.contains(word)) => Echo::Timeout,
        None => Echo::Unreachable,
    }
}

fn describe_echo(echo: Echo) -> String {
    match echo {
        Echo::Reply(time) => format!("{time:.1} ms"),
        Echo::Timeout => "Timeout".to_owned(),
        Echo::Unreachable => "Unreachable".to_owned(),
    }
}

fn summarize(times: &[Option<f64>]) -> String {
    let (sent, received) = (times.len(), times.iter().flatten().count());
    if sent == 0 {
        return "0 sent".to_owned();
    }
    let loss = 100 * (sent - received) / sent;
    let counts = format!("{sent} sent / {received} received / {loss}% loss");
    if received == 0 {
        return counts;
    }
    let average = times.iter().flatten().sum::<f64>() / received as f64;
    format!("{counts}, avg {average:.1} ms")
}

/// The way, what it was chosen for, and the network that carries it.
fn describe_route(route: &ToolRouteInfo) -> String {
    let kind = match route.kind() {
        Kind::RouteUnknown => "Route unknown",
        Kind::WireguardTunnel => "WireGuard tunnel",
        Kind::LocalWifiDirect => "Local network (direct)",
        Kind::MullvadVpn => "Mullvad VPN",
        Kind::DirectNoVpn => "Direct (no VPN)",
        Kind::Blocked => "Blocked",
        Kind::MullvadVpnDns => "Mullvad VPN DNS",
        Kind::SystemDnsDirect => "System DNS (direct)",
    };
    let mut text = line("Route", kind);
    let relay = match route.kind() {
        Kind::WireguardTunnel => "Via Mullvad",
        _ => "Relay",
    };
    let suffix = route.suffix.as_deref();
    let suffix = suffix.map(|suffix| suffix.trim_end_matches('.'));
    for (name, value) in [
        ("Routed range", route.range.as_deref()),
        ("Rule", route.rule.as_deref()),
        ("Split DNS", suffix),
        (relay, route.relay.as_deref()),
    ] {
        if let Some(value) = value {
            text += &line(name, value);
        }
    }
    if let (Some(interface), false) = (&route.interface_name, route.kind() == Kind::Blocked) {
        text += &match (route.transport.as_deref(), &route.wifi_name) {
            (Some("wifi"), Some(name)) => line("Wi-Fi", &format!("{name} ({interface})")),
            (Some("wifi"), None) => line("Wi-Fi", interface),
            (Some("ethernet"), _) => line("Ethernet", interface),
            _ => line("Interface", interface),
        };
    }
    text
}

fn describe_reason(route: &ToolRouteInfo) -> String {
    let text = match route.block_reason() {
        BlockReason::Unspecified => "Nothing sent.",
        BlockReason::KillSwitch => "Nothing sent. Kill switch is on.",
        BlockReason::WaitingForMullvad => "Nothing sent. Waiting for Mullvad.",
        BlockReason::WireguardOff => "Nothing sent. WireGuard is off.",
        BlockReason::WireguardUnavailable => "Nothing sent. WireGuard is unavailable.",
        BlockReason::LocalIcmpUnsupported => "Ping is not supported over local rules.",
        BlockReason::MullvadConnecting => "Nothing sent. Mullvad is connecting.",
        BlockReason::MullvadBlocked => "Nothing sent. Mullvad is blocked.",
        BlockReason::SplitDnsUnavailable => {
            let domain = route.suffix.as_deref().unwrap_or_default();
            let domain = domain.trim_end_matches('.');
            return format!(
                "Split DNS matched {domain}. Neither the local network nor WireGuard is active."
            );
        }
        BlockReason::NotInAllowedIps => "Nothing sent. Not in the Allowed IPs of the tunnel.",
        BlockReason::PrivateDns => "The system requires encrypted DNS.",
    };
    text.to_owned()
}

/// Both answers usually come the same way, which is then shown once.
fn describe_answers(response: &DnsCheckResponse) -> String {
    let mut text = String::new();
    let mut shown = None;
    for answer in &response.answers {
        let way = (answer.route.as_ref(), answer.server.as_ref());
        if let Some(route) = way.0
            && shown != Some(way)
        {
            text += &describe_route(route);
            text += &line("DNS server used", describe_server(answer, route));
            if route.kind() == Kind::Blocked {
                text += &format!("{}\n", describe_reason(route));
            }
        }
        shown = Some(way);
        let family = if answer.ipv6 {
            "AAAA (IPv6)"
        } else {
            "A (IPv4)"
        };
        text += &line(family, &describe_answer(answer));
    }
    text
}

fn describe_server<'a>(answer: &'a DnsCheckAnswer, route: &ToolRouteInfo) -> &'a str {
    match (&answer.server, route.kind()) {
        (Some(server), _) => server,
        (None, Kind::Blocked) => "None - no query sent",
        (None, _) => "Not reported",
    }
}

fn describe_answer(answer: &DnsCheckAnswer) -> String {
    let status = match (answer.outcome(), answer.response_code) {
        (Outcome::Unavailable, _) => return "DNS check unavailable.".to_owned(),
        (Outcome::Timeout, _) => return "Timeout. No reply from the server.".to_owned(),
        (Outcome::Blocked, _) => return "Blocked".to_owned(),
        (Outcome::Response, Some(NO_ERROR)) if answer.addresses.is_empty() => {
            "No records".to_owned()
        }
        (Outcome::Response, Some(NO_ERROR)) => answer.addresses.join(", "),
        (Outcome::Response, Some(SERVER_FAILURE)) => {
            "SERVFAIL. The server could not answer.".to_owned()
        }
        (Outcome::Response, Some(NO_SUCH_DOMAIN)) => "NXDOMAIN. Domain not found.".to_owned(),
        (Outcome::Response, Some(REFUSED)) => "REFUSED".to_owned(),
        (Outcome::Response, code) => {
            format!("DNS response code {}", code.unwrap_or_default())
        }
    };
    format!("{status} ({} ms)", answer.latency_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(kind: Kind) -> ToolRouteInfo {
        ToolRouteInfo {
            kind: kind as i32,
            ..Default::default()
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_excluded_program_is_known_by_its_control_groups() {
        for excluded in [
            "1:net_cls:/krtek-exclusions\n0::/user.slice\n",
            "0::/krtek-exclusions\n",
        ] {
            assert!(is_excluded(excluded), "{excluded}");
        }
        // The second one is an app that is excluded from the Mullvad VPN app.
        for other in [
            "",
            "1:net_cls:/mullvad-exclusions\n0::/krtek-exclusions-2\n",
        ] {
            assert!(!is_excluded(other), "{other}");
        }
    }

    #[test]
    fn what_ping_says_is_understood() {
        let reply = "64 bytes from 10.0.0.1: icmp_seq=1 ttl=64 time=1.25 ms\n\n\
                     1 packets transmitted, 1 received, 0% packet loss, time 0ms\n";
        assert_eq!(read_echo(reply), Echo::Reply(1.25));
        let lost = "1 packets transmitted, 0 received, 100% packet loss, time 0ms\n";
        assert_eq!(read_echo(lost), Echo::Timeout);
        let refused = format!("From 10.0.0.2 icmp_seq=1 Destination Host Unreachable\n{lost}");
        assert_eq!(read_echo(&refused), Echo::Unreachable);
        let local = format!("ping: sendmsg: Operation not permitted\n{lost}");
        assert_eq!(read_echo(&local), Echo::Unreachable);
        let no_route = "ping: connect: Network is unreachable\n";
        assert_eq!(read_echo(no_route), Echo::Unreachable);
    }

    #[test]
    fn the_summary_counts_replies() {
        let times = [Some(1.0), None, Some(2.0), Some(3.0)];
        let expected = "4 sent / 3 received / 25% loss, avg 2.0 ms";
        assert_eq!(summarize(&times), expected);
        assert_eq!(summarize(&[None]), "1 sent / 0 received / 100% loss");
        assert_eq!(summarize(&[]), "0 sent");
    }

    #[test]
    fn a_route_shows_what_it_was_chosen_for() {
        let mut tunnel = route(Kind::WireguardTunnel);
        tunnel.range = Some("192.168.50.0/24".into());
        tunnel.relay = Some("Zurich, Switzerland".into());
        tunnel.interface_name = Some("wlan0".into());
        tunnel.transport = Some("wifi".into());
        tunnel.wifi_name = Some("Cafe".into());
        assert_eq!(
            describe_route(&tunnel),
            "Route:           WireGuard tunnel\n\
             Routed range:    192.168.50.0/24\n\
             Via Mullvad:     Zurich, Switzerland\n\
             Wi-Fi:           Cafe (wlan0)\n"
        );
    }

    #[test]
    fn both_answers_are_shown_under_one_route() {
        let answer = |ipv6, addresses: &[&str]| DnsCheckAnswer {
            ipv6,
            outcome: Outcome::Response as i32,
            response_code: Some(NO_ERROR),
            addresses: addresses.iter().map(|address| (*address).into()).collect(),
            latency_ms: 7,
            server: Some("192.168.50.53".into()),
            route: Some(ToolRouteInfo {
                suffix: Some("home.".into()),
                ..route(Kind::WireguardTunnel)
            }),
        };
        let response = DnsCheckResponse {
            answers: vec![answer(false, &["192.168.50.20"]), answer(true, &[])],
        };
        assert_eq!(
            describe_answers(&response),
            "Route:           WireGuard tunnel\n\
             Split DNS:       home\n\
             DNS server used: 192.168.50.53\n\
             A (IPv4):        192.168.50.20 (7 ms)\n\
             AAAA (IPv6):     No records (7 ms)\n"
        );
        let found = first_address(&response).unwrap();
        assert_eq!(found, "192.168.50.20".parse::<IpAddr>().unwrap());
    }

    #[test]
    fn a_ping_outside_of_the_allowed_ips_says_so() {
        let mut blocked = route(Kind::Blocked);
        blocked.block_reason = BlockReason::NotInAllowedIps as i32;
        assert_eq!(
            describe_reason(&blocked),
            "Nothing sent. Not in the Allowed IPs of the tunnel."
        );
    }

    #[test]
    fn a_blocked_question_says_why_and_that_nothing_was_sent() {
        let mut blocked = route(Kind::Blocked);
        blocked.block_reason = BlockReason::SplitDnsUnavailable as i32;
        blocked.suffix = Some("home.".into());
        let answer = DnsCheckAnswer {
            outcome: Outcome::Blocked as i32,
            response_code: Some(SERVER_FAILURE),
            route: Some(blocked),
            ..Default::default()
        };
        let response = DnsCheckResponse {
            answers: vec![answer],
        };
        let text = describe_answers(&response);
        assert!(text.contains("None - no query sent\n"), "{text}");
        assert!(text.contains("Split DNS matched home. Neither"), "{text}");
        assert_eq!(first_address(&response), None);
    }
}
