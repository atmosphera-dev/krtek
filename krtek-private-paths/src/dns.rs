use crate::TunnelPhase;
use hickory_proto::op::{Message, MessageType, ResponseCode};
use mullvad_types::{
    settings::local_network_access::split_dns::{
        DnsLane, QuestionError, SplitDnsPathMode, SuffixMatcher,
    },
    states::TargetState,
};

/// What to do with a DNS message that arrived over UDP.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UdpVerdict {
    /// Not ours: send the original bytes on.
    Pass,
    /// Not a question, so nobody gets it.
    Drop,
    /// Answer it over the private path, or fail.
    Listed,
    /// Has a listed name, but can't be answered.
    Refuse(ResponseCode),
}

/// What to do with a DNS message that arrived over TCP. Not the same rules as
/// over UDP: each message on a connection gets an answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TcpVerdict {
    /// Not a question: end the connection.
    Close,
    /// Answer it over the private path, or fail.
    Listed,
    /// Answer it over the ordinary path.
    Unlisted,
    Refuse(ResponseCode),
}

pub fn udp_verdict(matcher: &SuffixMatcher, request: &Message) -> UdpVerdict {
    if request.metadata.message_type != MessageType::Query {
        UdpVerdict::Drop
    } else if !request
        .queries
        .iter()
        .any(|query| matcher.lane_for_name(query.name()) == DnsLane::Home)
    {
        UdpVerdict::Pass
    } else if request.queries.len() != 1 {
        UdpVerdict::Refuse(ResponseCode::FormErr)
    } else if matcher.classify(request).is_err() {
        UdpVerdict::Refuse(ResponseCode::NotImp)
    } else {
        UdpVerdict::Listed
    }
}

pub fn tcp_verdict(matcher: &SuffixMatcher, request: &Message) -> TcpVerdict {
    if request.metadata.message_type != MessageType::Query {
        return TcpVerdict::Close;
    }
    match matcher.classify(request) {
        Err(QuestionError::Unsupported) => TcpVerdict::Refuse(ResponseCode::NotImp),
        Err(_) => TcpVerdict::Refuse(ResponseCode::FormErr),
        Ok(DnsLane::Home) => TcpVerdict::Listed,
        Ok(DnsLane::Ordinary) => TcpVerdict::Unlisted,
    }
}

/// The path for a listed name. There is no other one: without it the name fails.
#[derive(Debug, Eq, PartialEq)]
pub enum ListedPath<L, E> {
    Local(L),
    WireGuard,
    Failed(E),
}

/// Choose between Local and WireGuard for a tunnel that split DNS may use.
///
/// Automatic takes Local where it is permitted. Only "not permitted" moves on
/// to WireGuard. Any other refusal is about this attempt, and fails it.
pub fn listed_path<L, E>(
    mode: SplitDnsPathMode,
    local: impl FnOnce() -> Result<L, E>,
    not_permitted: impl FnOnce(&E) -> bool,
) -> ListedPath<L, E> {
    if mode != SplitDnsPathMode::Automatic {
        return ListedPath::WireGuard;
    }
    match local() {
        Ok(path) => ListedPath::Local(path),
        Err(error) if not_permitted(&error) => ListedPath::WireGuard,
        Err(error) => ListedPath::Failed(error),
    }
}

/// Who may answer unlisted names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OtherDns {
    System,
    Mullvad,
    Nowhere,
}

/// Only settled states have an answer. In between, unlisted names fail.
pub fn other_dns(target: TargetState, phase: TunnelPhase) -> OtherDns {
    match (target, phase) {
        (TargetState::Unsecured, TunnelPhase::Disconnected) => OtherDns::System,
        (TargetState::Secured, TunnelPhase::Connected) => OtherDns::Mullvad,
        _ => OtherDns::Nowhere,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hickory_proto::{
        op::{OpCode, Query},
        rr::{Name, RecordType},
    };

    fn message(kind: RecordType, names: &[&str]) -> Message {
        let mut message = Message::query();
        for name in names {
            message.add_query(Query::query(Name::from_ascii(name).unwrap(), kind));
        }
        message
    }

    /// The same message can get different answers over UDP and TCP.
    #[test]
    fn udp_and_tcp_message_tables() {
        use ResponseCode::{FormErr, NotImp};
        let a = |names: &[&str]| message(RecordType::A, names);
        let update = |name| {
            let mut message = a(&[name]);
            message.metadata.op_code = OpCode::Update;
            message
        };
        let mut response = a(&["nas.home."]);
        response.metadata.message_type = MessageType::Response;
        let matcher = SuffixMatcher::compile(["home"]).unwrap();
        for (what, request, udp, tcp) in [
            (
                "listed",
                a(&["nas.home."]),
                UdpVerdict::Listed,
                TcpVerdict::Listed,
            ),
            (
                "unlisted",
                a(&["example.com."]),
                UdpVerdict::Pass,
                TcpVerdict::Unlisted,
            ),
            ("response", response, UdpVerdict::Drop, TcpVerdict::Close),
            (
                "no question",
                a(&[]),
                UdpVerdict::Pass,
                TcpVerdict::Refuse(FormErr),
            ),
            (
                "two listed",
                a(&["nas.home.", "tv.home."]),
                UdpVerdict::Refuse(FormErr),
                TcpVerdict::Listed,
            ),
            (
                "two unlisted",
                a(&["example.com.", "example.net."]),
                UdpVerdict::Pass,
                TcpVerdict::Unlisted,
            ),
            (
                "mixed",
                a(&["nas.home.", "example.com."]),
                UdpVerdict::Refuse(FormErr),
                TcpVerdict::Refuse(FormErr),
            ),
            (
                "listed update",
                update("nas.home."),
                UdpVerdict::Refuse(NotImp),
                TcpVerdict::Refuse(NotImp),
            ),
            (
                "unlisted update",
                update("example.com."),
                UdpVerdict::Pass,
                TcpVerdict::Refuse(NotImp),
            ),
            (
                "listed transfer",
                message(RecordType::AXFR, &["home."]),
                UdpVerdict::Refuse(NotImp),
                TcpVerdict::Refuse(NotImp),
            ),
            (
                "unlisted transfer",
                message(RecordType::IXFR, &["example.com."]),
                UdpVerdict::Pass,
                TcpVerdict::Refuse(NotImp),
            ),
        ] {
            assert_eq!(udp_verdict(&matcher, &request), udp, "{what} over UDP");
            assert_eq!(tcp_verdict(&matcher, &request), tcp, "{what} over TCP");
        }
    }

    #[test]
    fn only_a_missing_local_permission_moves_automatic_on_to_wireguard() {
        use SplitDnsPathMode::{Automatic, Tunnel};
        let choose = |local: Result<&'static str, &'static str>| {
            listed_path(Automatic, || local, |error| *error == "not permitted")
        };
        assert_eq!(choose(Ok("grant")), ListedPath::Local("grant"));
        assert_eq!(choose(Err("not permitted")), ListedPath::WireGuard);
        assert_eq!(choose(Err("stale")), ListedPath::Failed("stale"));
        assert_eq!(
            listed_path::<(), ()>(Tunnel, || panic!("Local is not wanted"), |_| true),
            ListedPath::WireGuard
        );
    }

    #[test]
    fn unlisted_names_have_an_answer_only_in_settled_states() {
        use TunnelPhase::*;
        for phase in [Disconnected, Connecting, Connected, Disconnecting, Error] {
            for target in [TargetState::Unsecured, TargetState::Secured] {
                let expected = match (target, phase) {
                    (TargetState::Unsecured, Disconnected) => OtherDns::System,
                    (TargetState::Secured, Connected) => OtherDns::Mullvad,
                    _ => OtherDns::Nowhere,
                };
                assert_eq!(other_dns(target, phase), expected, "{target:?} {phase:?}");
            }
        }
    }
}
