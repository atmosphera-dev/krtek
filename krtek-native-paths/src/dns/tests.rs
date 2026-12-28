use super::*;
use hickory_net::runtime::TokioRuntimeProvider;
use hickory_proto::{
    op::{MessageType, Query},
    rr::{Name, RData, Record, RecordType, rdata::TXT},
};
use std::{net::Ipv4Addr, sync::Mutex, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, UdpSocket},
};

const HOME: u8 = 1;
const LAN: u8 = 2;
const MULLVAD: u8 = 3;
/// Knows no name.
const UNKNOWING: u8 = 4;
/// Knows all names, but answers after the others.
const SLOW: u8 = 5;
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
        for id in [HOME, LAN, MULLVAD, UNKNOWING, SLOW, SILENT] {
            let tcp = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
            let port = tcp.local_addr().unwrap().port();
            let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).await.unwrap();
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
        let bytes = request.to_vec().unwrap();
        let connect = |upstream: &Upstream| self.connect(upstream);
        let answer = answer(plan.subscribe(), protocol, &bytes, connect).await?;
        Some(decode_message(&answer).unwrap())
    }

    fn asked(&self) -> Vec<(u8, Protocol)> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
}

async fn serve_udp(socket: UdpSocket, id: u8, long: bool, asked: Arc<Mutex<Vec<(u8, Protocol)>>>) {
    let mut buffer = [0; 1500];
    loop {
        let (length, client) = socket.recv_from(&mut buffer).await.unwrap();
        asked.lock().unwrap().push((id, Protocol::Udp));
        wait_if_slow(id).await;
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
        wait_if_slow(id).await;
        if id != SILENT {
            let reply = reply(id, long, &buffer).to_vec().unwrap();
            client.write_u16(reply.len() as u16).await.unwrap();
            client.write_all(&reply).await.unwrap();
        }
    }
}

async fn wait_if_slow(id: u8) {
    if id == SLOW {
        tokio::time::sleep(Duration::from_millis(300)).await;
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

fn plan(listed_server: Option<u8>, other_servers: &[u8]) -> DnsPlan {
    DnsPlan {
        listed: Arc::new(SuffixMatcher::compile(["corp.home"]).unwrap()),
        listed_server: listed_server.map(server),
        servers_of_names: vec![],
        other_servers: one_link(other_servers),
    }
}

fn one_link(servers: &[u8]) -> Vec<ServersOfLink> {
    vec![servers.iter().copied().map(server).collect()]
}

/// Each with these servers, and all with the same claim to all names.
fn links(links: &[&[u8]]) -> watch::Sender<DnsPlan> {
    watch::Sender::new(DnsPlan {
        other_servers: links.iter().flat_map(|servers| one_link(servers)).collect(),
        ..plan(Some(HOME), &[])
    })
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

/// Another VPN has names of its own, of which a part is listed.
#[tokio::test]
async fn a_name_goes_to_the_closest_one_above_it_unless_it_is_listed() {
    const COMPANY: u8 = MULLVAD;
    let servers = Servers::new(false).await;
    let mut plan = plan(Some(HOME), &[LAN]);
    let of = |name: &str, id| (Name::from_ascii(name).unwrap(), vec![server(id)]);
    plan.servers_of_names = vec![
        of("example.", SILENT),
        of("work.example.", COMPANY),
        of("home.", COMPANY),
        of("nas.corp.home.", COMPANY),
    ];
    assert_eq!(plan.servers_for_unlisted().count(), 5);
    let plan = watch::Sender::new(plan);
    for protocol in PROTOCOLS {
        for (name, id) in [
            ("mail.work.example.", COMPANY),
            ("WORK.example.", COMPANY),
            ("other.home.", COMPANY),
            ("homework.example.com.", LAN),
            (LISTED, HOME),
        ] {
            let answer = servers.answer(&plan, protocol, &question(name)).await;
            assert_eq!(from(&answer.unwrap()), Some(id), "{name}");
            assert_eq!(servers.asked(), [(id, protocol)]);
        }
    }
}

/// The answer for a name that is not listed, and who was asked.
async fn ask_all(
    servers: &Servers,
    plan: &watch::Sender<DnsPlan>,
    over: Protocol,
) -> (Message, Vec<u8>) {
    let answer = servers.answer(plan, over, &question(OTHER)).await.unwrap();
    let mut asked: Vec<_> = servers.asked().into_iter().map(|(id, _)| id).collect();
    asked.sort();
    (answer, asked)
}

#[tokio::test]
async fn a_name_that_only_one_of_two_links_knows_is_found() {
    let servers = Servers::new(false).await;
    for protocol in PROTOCOLS {
        for both in [[&[UNKNOWING][..], &[LAN]], [&[LAN], &[UNKNOWING]]] {
            let (answer, asked) = ask_all(&servers, &links(&both), protocol).await;
            assert_eq!(from(&answer), Some(LAN));
            assert!(asked.contains(&LAN));
        }
    }
}

#[tokio::test]
async fn a_quick_no_waits_for_a_later_answer_of_the_other_link() {
    let servers = Servers::new(false).await;
    for protocol in PROTOCOLS {
        let plan = links(&[&[UNKNOWING], &[SLOW]]);
        let (answer, asked) = ask_all(&servers, &plan, protocol).await;
        assert_eq!(from(&answer), Some(SLOW));
        assert_eq!(asked, [UNKNOWING, SLOW]);
    }
}

#[tokio::test]
async fn of_two_links_that_know_a_name_the_first_answer_counts() {
    let servers = Servers::new(false).await;
    for protocol in PROTOCOLS {
        let plan = links(&[&[SLOW], &[MULLVAD]]);
        let (answer, asked) = ask_all(&servers, &plan, protocol).await;
        assert_eq!(from(&answer), Some(MULLVAD));
        assert_eq!(asked, [MULLVAD, SLOW], "each once");
    }
}

#[tokio::test]
async fn only_when_all_links_say_no_there_is_no_such_name() {
    let servers = Servers::new(false).await;
    for protocol in PROTOCOLS {
        let plan = links(&[&[UNKNOWING], &[UNKNOWING]]);
        let (answer, asked) = ask_all(&servers, &plan, protocol).await;
        assert_eq!(answer.metadata.response_code, ResponseCode::NXDomain);
        assert_eq!(asked, [UNKNOWING; 2]);
    }
}

#[tokio::test]
async fn a_link_that_hangs_holds_up_no_answer_and_does_not_become_a_no() {
    let servers = Servers::new(false).await;
    let plan = links(&[&[SILENT], &[LAN]]);
    let (answer, asked) = ask_all(&servers, &plan, Protocol::Udp).await;
    assert_eq!(from(&answer), Some(LAN));
    assert_eq!(asked, [LAN, SILENT]);
    // The first one may know the name, so nobody has to remember that there is none.
    let plan = links(&[&[SILENT], &[UNKNOWING]]);
    let (answer, _) = ask_all(&servers, &plan, Protocol::Udp).await;
    assert_eq!(answer.metadata.response_code, ResponseCode::ServFail);
}

/// One question at a time for each link, however many servers it has.
#[tokio::test]
async fn the_servers_of_one_link_are_asked_in_their_order() {
    /// Nobody listens there.
    const UNREACHABLE: u8 = 8;
    let servers = Servers::new(false).await;
    for protocol in PROTOCOLS {
        let plan = links(&[&[UNKNOWING, HOME], &[UNREACHABLE, LAN, MULLVAD]]);
        let (answer, asked) = ask_all(&servers, &plan, protocol).await;
        assert_eq!(from(&answer), Some(LAN));
        assert!(
            !asked.contains(&HOME) && !asked.contains(&MULLVAD),
            "{asked:?}"
        );
    }
}

#[tokio::test]
async fn the_first_positive_result_does_not_wait_for_the_others() {
    type Link = futures::future::BoxFuture<'static, i32>;
    let link = |result| -> Link { Box::pin(async move { result }) };
    let is_positive = |result: &i32| *result > 0;
    let with_one_that_never_ends = vec![Box::pin(pending()) as Link, link(-2), link(3)];
    assert_eq!(
        first_positive(with_one_that_never_ends, is_positive).await,
        Some(3)
    );
    let later: Link = Box::pin(async {
        tokio::task::yield_now().await;
        -1
    });
    assert_eq!(
        first_positive([later, link(-2)], is_positive).await,
        Some(-1)
    );
    assert_eq!(first_positive(Vec::<Link>::new(), is_positive).await, None);
}

#[test]
fn links_with_the_same_name_are_all_asked() {
    let name = |name: &str| Name::from_ascii(name).unwrap();
    let mut plan = plan(None, &[LAN]);
    plan.servers_of_names = vec![
        (name("work.example."), vec![server(HOME)]),
        (name("example."), vec![server(SILENT)]),
        (name("Work.example."), vec![server(MULLVAD)]),
    ];
    let found = plan.servers_for(&name("a.work.example."));
    assert!(found == [[server(HOME)], [server(MULLVAD)]]);
    assert!(plan.servers_for(&name("example.com.")) == one_link(&[LAN]));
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
        let nonsense = answer(plan.subscribe(), protocol, b"nonsense", connect).await;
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
    assert_eq!(endpoint("fd00::1", network.clone()), "[fd00::1]:53");
    assert_eq!(endpoint("192.168.1.1", network), "192.168.1.1:53");
}

#[test]
fn debug_output_tells_no_names_and_no_addresses() {
    let text = format!("{:?}", plan(Some(HOME), &[LAN]));
    assert!(!text.contains("corp") && !text.contains("192.0"), "{text}");
}
