use super::*;
use crate::{Confirmed, Connection};
use hickory_net::runtime::TokioRuntimeProvider;
use hickory_proto::{
    op::{MessageType, Query},
    rr::{Name, RData, Record, RecordType, rdata::TXT},
};
use std::{io, net::Ipv4Addr, sync::Mutex, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, UdpSocket},
};

const HOME: u8 = 1;
const LAN: u8 = 2;
const MULLVAD: u8 = 3;
/// Says that there is no such name.
const UNKNOWING: u8 = 4;
/// Never answers.
const SILENT: u8 = 9;

/// DNS servers that answer with a text that tells which one it was, and write down who was asked.
#[derive(Clone)]
struct Servers {
    ports: Arc<Vec<(u8, u16)>>,
    asked: Arc<Mutex<Vec<(u8, Protocol)>>>,
}

impl Servers {
    /// Of `long` ones the answers don't fit into a UDP message.
    async fn new(long: bool) -> Self {
        let asked = Arc::<Mutex<Vec<_>>>::default();
        let mut ports = vec![];
        for id in [HOME, LAN, MULLVAD, UNKNOWING, SILENT] {
            let (tcp, udp, port) = on_one_port().await;
            ports.push((id, port));
            tokio::spawn(serve_udp(udp, id, long, asked.clone()));
            tokio::spawn(serve_tcp(tcp, id, long, asked.clone()));
        }
        Servers {
            ports: Arc::new(ports),
            asked,
        }
    }

    fn connect(&self, upstream: &Upstream) -> (TokioRuntimeProvider, SocketAddr) {
        let IpAddr::V4(address) = upstream.server else {
            panic!("the test servers have IPv4 addresses");
        };
        let id = address.octets()[3];
        // Nobody listens there.
        let port = self.ports.iter().find(|(known, _)| *known == id);
        let port = port.map_or(1, |(_, port)| *port);
        let endpoint = (Ipv4Addr::LOCALHOST, port).into();
        (TokioRuntimeProvider::new(), endpoint)
    }

    async fn answer(
        &self,
        plan: &watch::Sender<DnsPlan>,
        protocol: Protocol,
        request: &Message,
    ) -> Option<Message> {
        self.answer_sent_to(SentTo::Forwarder, plan, protocol, request)
            .await
    }

    async fn answer_sent_to(
        &self,
        sent_to: SentTo,
        plan: &watch::Sender<DnsPlan>,
        protocol: Protocol,
        request: &Message,
    ) -> Option<Message> {
        let bytes = request.to_vec().unwrap();
        let connect = |upstream: &Upstream| self.connect(upstream);
        let answer = answer(plan.subscribe(), protocol, &bytes, sent_to, connect).await?;
        Some(decode_message(&answer).unwrap())
    }

    fn asked(&self) -> Vec<(u8, Protocol)> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
}

/// Another test may have the port over UDP that is free over TCP.
async fn on_one_port() -> (TcpListener, UdpSocket, u16) {
    loop {
        let tcp = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = tcp.local_addr().unwrap().port();
        match UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).await {
            Ok(udp) => return (tcp, udp, port),
            Err(error) => assert_eq!(error.kind(), io::ErrorKind::AddrInUse),
        }
    }
}

async fn serve_udp(socket: UdpSocket, id: u8, long: bool, asked: Arc<Mutex<Vec<(u8, Protocol)>>>) {
    let mut buffer = [0; 1500];
    loop {
        let (length, client) = socket.recv_from(&mut buffer).await.unwrap();
        asked.lock().unwrap().push((id, Protocol::Udp));
        if id != SILENT {
            let mut reply = reply(id, long, &buffer[..length]);
            if long {
                reply.metadata.truncation = true;
                reply.answers.clear();
            }
            let reply = reply.to_vec().unwrap();
            socket.send_to(&reply, client).await.unwrap();
        }
    }
}

async fn serve_tcp(
    server: TcpListener,
    id: u8,
    long: bool,
    asked: Arc<Mutex<Vec<(u8, Protocol)>>>,
) {
    loop {
        let (mut client, _) = server.accept().await.unwrap();
        let length = client.read_u16().await.unwrap();
        let mut buffer = vec![0; length.into()];
        client.read_exact(&mut buffer).await.unwrap();
        asked.lock().unwrap().push((id, Protocol::Tcp));
        if id != SILENT {
            let reply = reply(id, long, &buffer).to_vec().unwrap();
            client.write_u16(reply.len() as u16).await.unwrap();
            client.write_all(&reply).await.unwrap();
        }
    }
}

fn reply(id: u8, long: bool, request: &[u8]) -> Message {
    let request = decode_message(request).unwrap();
    let mut reply = Message::response(request.metadata.id, request.metadata.op_code);
    let question = request.queries[0].clone();
    if id == UNKNOWING {
        reply.metadata.response_code = ResponseCode::NXDomain;
        reply.add_query(question);
        return reply;
    }
    let mut texts = vec![id.to_string()];
    texts.extend((0..8).filter(|_| long).map(|_| "x".repeat(250)));
    let record = Record::from_rdata(
        question.name().clone(),
        60,
        RData::TXT(TXT::try_new(texts.into_iter().map(String::into_bytes)).unwrap()),
    );
    reply.add_query(question);
    reply.add_answer(record);
    reply
}

fn question(name: &str) -> Message {
    let mut message = Message::query();
    message.add_query(Query::query(
        Name::from_ascii(name).unwrap(),
        RecordType::TXT,
    ));
    message
}

/// Which server the answer is from.
fn from(answer: &Message) -> Option<u8> {
    let RData::TXT(text) = &answer.answers.first()?.data else {
        return None;
    };
    String::from_utf8_lossy(&text.txt_data[0]).parse().ok()
}

fn server(id: u8) -> Upstream {
    Upstream {
        server: Ipv4Addr::new(192, 0, 2, id).into(),
        way: Way::Tunnel(format!("tunnel{id}")),
    }
}

fn only(servers: impl IntoIterator<Item = u8>) -> Listed {
    Listed::Only(servers.into_iter().map(server).collect())
}

fn plan(listed_server: Option<u8>, other_servers: &[u8]) -> DnsPlan {
    DnsPlan {
        listed: Arc::new(SuffixMatcher::compile(["corp.home"]).unwrap()),
        listed_by: only(listed_server),
        other_servers: other_servers.iter().copied().map(server).collect(),
        system_chooses: false,
        known_servers: vec![],
        is_changing: false,
    }
}

const LISTED: &str = "nas.corp.home.";
const OTHER: &str = "example.com.";
const PROTOCOLS: [Protocol; 2] = [Protocol::Udp, Protocol::Tcp];

#[tokio::test]
async fn each_name_goes_to_its_own_server() {
    let servers = Servers::new(false).await;
    let plan = watch::Sender::new(plan(Some(HOME), &[LAN]));
    for protocol in PROTOCOLS {
        for (name, id) in [(LISTED, HOME), (OTHER, LAN)] {
            let question = question(name);
            let answer = servers.answer(&plan, protocol, &question).await.unwrap();
            assert_eq!(from(&answer), Some(id));
            assert_eq!(answer.metadata.id, question.metadata.id);
            assert_eq!(answer.queries, question.queries);
            assert_eq!(servers.asked(), [(id, protocol)]);
        }
    }
}

/// Mullvad's server is not in the plan at all: a VPN has just brought it along.
#[tokio::test]
async fn a_redirected_question_goes_on_to_the_server_that_the_system_chose() {
    let servers = Servers::new(false).await;
    let to = |id| SentTo::Server((server(id).server, 53).into());
    let port_of = |id| servers.ports.iter().find(|(one, _)| *one == id).unwrap().1;
    // The same address, but the port of another server here.
    let to_own_port = SentTo::Server((server(LAN).server, port_of(MULLVAD)).into());
    let system_chooses = watch::Sender::new(DnsPlan {
        system_chooses: true,
        known_servers: vec![server(LAN)],
        ..plan(Some(HOME), &[LAN])
    });
    let krtek_chooses = watch::Sender::new(plan(Some(HOME), &[LAN]));
    for protocol in PROTOCOLS {
        for (plan, sent_to, name, id) in [
            (&system_chooses, to(LAN), OTHER, Some(LAN)),
            (&system_chooses, to(MULLVAD), OTHER, Some(MULLVAD)),
            (&system_chooses, to(MULLVAD), LISTED, Some(HOME)),
            (&system_chooses, to_own_port, OTHER, Some(MULLVAD)),
            (&system_chooses, to_own_port, LISTED, Some(HOME)),
            (&krtek_chooses, to_own_port, OTHER, Some(LAN)),
            (&system_chooses, SentTo::Forwarder, OTHER, Some(LAN)),
            (&system_chooses, SentTo::Unknown, OTHER, None),
            (&system_chooses, SentTo::Unknown, LISTED, Some(HOME)),
            (&krtek_chooses, to(MULLVAD), OTHER, Some(LAN)),
            (&krtek_chooses, SentTo::Unknown, OTHER, Some(LAN)),
        ] {
            let question = question(name);
            let answer = servers.answer_sent_to(sent_to, plan, protocol, &question);
            let answer = answer.await.unwrap();
            assert_eq!(from(&answer), id, "{sent_to:?} {name}");
            let asked: Vec<_> = servers.asked().into_iter().map(|(id, _)| id).collect();
            assert_eq!(asked, Vec::from_iter(id));
        }
    }
}

#[test]
fn a_server_is_asked_on_its_own_way() {
    let on = |number| Way::Network(InterfaceIndex(number));
    let link_local = Upstream {
        server: "fe80::1".parse().unwrap(),
        way: on(3),
    };
    let plan = DnsPlan {
        known_servers: vec![link_local.clone()],
        ..DnsPlan::default()
    };
    assert!(plan.way_to(link_local.server) == link_local);
    assert_eq!(
        plan.way_to([127, 0, 0, 1].into()).way,
        Way::Tunnel("lo".into())
    );
    assert_eq!(plan.way_to([192, 0, 2, 1].into()).way, on(0));
}

#[tokio::test]
async fn a_listed_name_fails_when_its_server_is_missing_unreachable_or_silent() {
    /// Nobody listens there.
    const UNREACHABLE: u8 = 8;
    let servers = Servers::new(false).await;
    for (listed_server, asked) in [
        (None, vec![]),
        (Some(UNREACHABLE), vec![]),
        (Some(SILENT), vec![SILENT]),
    ] {
        let plan = watch::Sender::new(plan(listed_server, &[LAN, MULLVAD]));
        for protocol in PROTOCOLS {
            let answer = servers.answer(&plan, protocol, &question(LISTED)).await;
            let answer = answer.unwrap();
            assert_eq!(answer.metadata.response_code, ResponseCode::ServFail);
            let ids: Vec<_> = servers.asked().into_iter().map(|(id, _)| id).collect();
            assert_eq!(ids, asked, "{listed_server:?} {protocol:?}");
        }
    }
}

/// As without Krtek, on a network that hands out two.
#[tokio::test]
async fn the_next_server_for_listed_names_is_asked_when_one_is_unreachable_or_silent() {
    const UNREACHABLE: u8 = 8;
    let servers = Servers::new(false).await;
    for protocol in PROTOCOLS {
        for (list, asked) in [
            ([HOME, LAN], vec![HOME]),
            ([SILENT, HOME], vec![SILENT, HOME]),
            ([UNREACHABLE, HOME], vec![HOME]),
            // Its answer counts.
            ([UNKNOWING, HOME], vec![UNKNOWING]),
        ] {
            let plan = watch::Sender::new(DnsPlan {
                listed_by: only(list),
                ..plan(None, &[MULLVAD])
            });
            let answer = servers.answer(&plan, protocol, &question(LISTED)).await;
            let answer = answer.unwrap();
            let ids: Vec<_> = servers.asked().into_iter().map(|(id, _)| id).collect();
            assert_eq!(ids, asked, "{protocol:?}");
            let code = match list[0] {
                UNKNOWING => ResponseCode::NXDomain,
                _ => ResponseCode::NoError,
            };
            assert_eq!(answer.metadata.response_code, code);
            assert_eq!(
                from(&answer),
                Some(asked[asked.len() - 1]).filter(|id| *id != UNKNOWING)
            );
        }
    }
}

#[tokio::test]
async fn listed_names_that_are_nothing_special_go_where_all_others_go() {
    let servers = Servers::new(false).await;
    let like_others = DnsPlan {
        listed_by: Listed::LikeOthers,
        ..plan(None, &[LAN])
    };
    let system_chooses = DnsPlan {
        system_chooses: true,
        ..like_others.clone()
    };
    let to_mullvads = SentTo::Server((server(MULLVAD).server, 53).into());
    for (plan, sent_to, id) in [
        (like_others.clone(), SentTo::Forwarder, LAN),
        (like_others, to_mullvads, LAN),
        (system_chooses, to_mullvads, MULLVAD),
    ] {
        let plan = watch::Sender::new(plan);
        for protocol in PROTOCOLS {
            for name in [LISTED, OTHER] {
                let question = question(name);
                let answer = servers.answer_sent_to(sent_to, &plan, protocol, &question);
                assert_eq!(from(&answer.await.unwrap()), Some(id), "{name}");
            }
        }
    }
}

#[tokio::test]
async fn other_names_fail_when_nobody_may_answer_them() {
    let servers = Servers::new(false).await;
    let plan = watch::Sender::new(plan(Some(HOME), &[]));
    for protocol in PROTOCOLS {
        let answer = servers.answer(&plan, protocol, &question(OTHER)).await;
        let code = answer.unwrap().metadata.response_code;
        assert_eq!(code, ResponseCode::ServFail);
        assert_eq!(servers.asked(), []);
    }
}

#[tokio::test]
async fn the_next_server_is_asked_when_one_is_unreachable() {
    const UNREACHABLE: u8 = 8;
    let servers = Servers::new(false).await;
    let plan = watch::Sender::new(plan(None, &[UNREACHABLE, LAN, MULLVAD]));
    // Over TCP the refusal is certain. Over UDP it depends on an ICMP message.
    let answer = servers.answer(&plan, Protocol::Tcp, &question(OTHER)).await;
    assert_eq!(from(&answer.unwrap()), Some(LAN));
    assert_eq!(servers.asked(), [(LAN, Protocol::Tcp)]);
}

#[tokio::test]
async fn a_question_during_a_change_is_answered_by_the_new_server() {
    let servers = Servers::new(false).await;
    for (name, before, after) in [
        (LISTED, plan(Some(SILENT), &[]), plan(Some(HOME), &[])),
        (OTHER, plan(None, &[SILENT]), plan(None, &[MULLVAD])),
        // No longer listed.
        (
            LISTED,
            plan(Some(SILENT), &[]),
            DnsPlan {
                listed: Arc::default(),
                ..plan(Some(SILENT), &[LAN])
            },
        ),
    ] {
        let plan = watch::Sender::new(before);
        let question = question(name);
        let (answer, ()) = tokio::join!(servers.answer(&plan, Protocol::Udp, &question), async {
            while servers.asked.lock().unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            plan.send_replace(after);
        });
        let id = from(&answer.unwrap()).unwrap();
        assert!([HOME, LAN, MULLVAD].contains(&id));
        assert_eq!(
            servers.asked(),
            [(SILENT, Protocol::Udp), (id, Protocol::Udp)]
        );
    }
}

/// systemd-resolved would remember the failure, also when the name has an answer again.
#[tokio::test]
async fn what_fails_during_a_change_is_asked_again_when_that_is_over() {
    const UNREACHABLE: u8 = 8;
    let servers = Servers::new(false).await;
    let change = |is_changing, plan| DnsPlan {
        is_changing,
        ..plan
    };
    let nobody = plan(None, &[]);
    // The firewall has not let it through yet.
    let closed = plan(None, &[UNREACHABLE]);
    for protocol in PROTOCOLS {
        for (name, during, after, asked) in [
            (LISTED, &nobody, plan(Some(HOME), &[]), HOME),
            (OTHER, &nobody, plan(None, &[LAN]), LAN),
            (OTHER, &closed, plan(None, &[LAN]), LAN),
        ] {
            let plan = watch::Sender::new(change(true, during.clone()));
            let question = question(name);
            let (answer, ()) = tokio::join!(servers.answer(&plan, protocol, &question), async {
                // It goes on for a while, in more than one step.
                for _ in 0..3 {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    plan.send_replace(change(true, during.clone()));
                }
                plan.send_replace(change(false, after));
            });
            assert_eq!(from(&answer.unwrap()), Some(asked), "{name} {protocol:?}");
            assert_eq!(servers.asked(), [(asked, protocol)]);
        }
    }
}

/// The firewall can drop the question or its answer while it is changed.
#[tokio::test]
async fn what_is_still_waiting_when_a_change_is_over_is_asked_once_more() {
    let servers = Servers::new(false).await;
    for (name, plan) in [
        (LISTED, plan(Some(SILENT), &[])),
        (OTHER, plan(None, &[SILENT])),
    ] {
        let plan = watch::Sender::new(DnsPlan {
            is_changing: true,
            ..plan
        });
        let question = question(name);
        let has_asked = async |times| {
            while servers.asked.lock().unwrap().len() < times {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let change = async {
            has_asked(1).await;
            plan.send_modify(|plan| plan.is_changing = false);
            has_asked(2).await;
        };
        tokio::select! {
            _ = servers.answer(&plan, Protocol::Udp, &question) => panic!("nobody answers"),
            () = change => (),
        }
        assert_eq!(servers.asked(), [(SILENT, Protocol::Udp); 2]);
    }
}

#[tokio::test(start_paused = true)]
async fn a_change_without_an_end_keeps_nobody_waiting_for_ever() {
    let servers = Servers::new(false).await;
    let plan = watch::Sender::new(DnsPlan {
        is_changing: true,
        ..plan(None, &[])
    });
    for name in [LISTED, OTHER] {
        let answer = servers.answer(&plan, Protocol::Udp, &question(name)).await;
        let code = answer.unwrap().metadata.response_code;
        assert_eq!(code, ResponseCode::ServFail);
    }
}

/// After each of them it is asked again. If that went on, such questions would take up all places.
#[tokio::test(start_paused = true)]
async fn changes_that_follow_each_other_keep_nobody_waiting_for_ever() {
    let servers = Servers::new(false).await;
    let plan = watch::Sender::new(plan(Some(SILENT), &[SILENT]));
    for name in [LISTED, OTHER] {
        let changes = async {
            for _ in 0..4 {
                tokio::time::sleep(Duration::from_secs(3)).await;
                plan.send_modify(|plan| plan.is_changing = true);
                tokio::time::sleep(Duration::from_millis(100)).await;
                plan.send_modify(|plan| plan.is_changing = false);
            }
        };
        let question = question(name);
        let answer = tokio::select! {
            answer = servers.answer(&plan, Protocol::Udp, &question) => answer,
            () = changes => panic!("{name} still waits after four changes"),
        };
        let code = answer.unwrap().metadata.response_code;
        assert_eq!(code, ResponseCode::ServFail);
    }
}

/// Something else in the plan changes all the time.
#[tokio::test]
async fn a_change_that_does_not_concern_the_name_does_not_ask_again() {
    let servers = Servers::new(false).await;
    let sender = watch::Sender::new(plan(Some(SILENT), &[LAN]));
    let question = question(LISTED);
    let answer = servers.answer(&sender, Protocol::Udp, &question);
    let change = async {
        for id in [MULLVAD, LAN, MULLVAD] {
            tokio::time::sleep(Duration::from_millis(50)).await;
            sender.send_replace(plan(Some(SILENT), &[id]));
        }
    };
    let (answer, ()) = tokio::join!(answer, change);
    let code = answer.unwrap().metadata.response_code;
    assert_eq!(code, ResponseCode::ServFail);
    assert_eq!(servers.asked(), [(SILENT, Protocol::Udp)]);
}

#[tokio::test]
async fn a_long_answer_for_a_listed_name_is_fetched_over_tcp_and_shortened() {
    let servers = Servers::new(true).await;
    let plan = watch::Sender::new(plan(Some(HOME), &[LAN]));
    let request = question(LISTED);
    let answer = servers.answer(&plan, Protocol::Udp, &request).await;
    let answer = answer.unwrap();
    assert!(answer.metadata.truncation && answer.answers.is_empty());
    assert_eq!(
        servers.asked(),
        [(HOME, Protocol::Udp), (HOME, Protocol::Tcp)]
    );
    // What the client does then.
    let answer = servers.answer(&plan, Protocol::Tcp, &request).await;
    assert_eq!(from(&answer.unwrap()), Some(HOME));
}

#[tokio::test]
async fn what_is_no_question_gets_no_answer() {
    let servers = Servers::new(false).await;
    let plan = watch::Sender::new(plan(Some(HOME), &[LAN]));
    let mut response = question(LISTED);
    response.metadata.message_type = MessageType::Response;
    for protocol in PROTOCOLS {
        assert_eq!(servers.answer(&plan, protocol, &response).await, None);
        let connect = |upstream: &Upstream| servers.connect(upstream);
        let sent_to = SentTo::Forwarder;
        let nonsense = answer(plan.subscribe(), protocol, b"nonsense", sent_to, connect).await;
        assert_eq!(nonsense, None);
    }
    assert_eq!(servers.asked(), []);
}

#[test]
fn an_address_of_one_link_gets_the_number_of_the_link() {
    let endpoint = |server: &str, way| {
        let server = server.parse().unwrap();
        Upstream { server, way }.endpoint().to_string()
    };
    let network = Way::Network(InterfaceIndex(3));
    assert_eq!(endpoint("fe80::1", network.clone()), "[fe80::1%3]:53");
    assert_eq!(
        endpoint("fe80::1", Way::Local(InterfaceIndex(4))),
        "[fe80::1%4]:53"
    );
    let connection = Confirmed {
        interface: InterfaceIndex(5),
        count: None,
        connection: Connection::default(),
    };
    let home = Way::Home(LocalPath {
        connection,
        gateway: None,
    });
    assert_eq!(endpoint("fe80::1", home), "[fe80::1%5]:53");
    assert_eq!(endpoint("fd00::1", network.clone()), "[fd00::1]:53");
    assert_eq!(endpoint("192.168.1.1", network), "192.168.1.1:53");
}

#[test]
fn debug_output_tells_no_names_and_no_addresses() {
    let text = format!("{:?}", plan(Some(HOME), &[LAN]));
    assert!(!text.contains("corp") && !text.contains("192.0"), "{text}");
}
