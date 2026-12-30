//! Against a real kernel, in a network namespace of its own. They need root and the tools `ip`, `sysctl`
//! and `nsenter`:
//!
//!     cargo test -p krtek-netlink --test kernel -- --ignored --test-threads 1
#![cfg(target_os = "linux")]

use futures::{FutureExt, StreamExt, TryStreamExt};
use krtek_netlink::{Change, answer, changes, connection_for_requests};
use netlink_packet_core::{NLM_F_ACK, NLM_F_CREATE, NLM_F_REQUEST, NetlinkMessage};
use netlink_packet_route::{
    AddressFamily, RouteNetlinkMessage,
    link::{LinkAttribute, LinkMessage},
    rule::{RuleAction, RuleAttribute, RuleMessage},
};
use netlink_sys::{Socket, SocketAddr, protocols::NETLINK_ROUTE};
use rtnetlink::MulticastGroup;
use std::{
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// Room for a few dozen changes in every new socket of the whole system, for as long as this lives.
struct SmallBuffers(String);

/// Only the first network namespace can change it.
fn buffer_setting(value: &str) -> String {
    let arguments = ["--net=/proc/1/ns/net", "sysctl", "-n"];
    let setting = format!("net.core.rmem_default{value}");
    let done = Command::new("nsenter")
        .args(arguments)
        .arg(setting)
        .output();
    String::from_utf8(done.unwrap().stdout).unwrap()
}

impl SmallBuffers {
    fn new() -> Self {
        let before = buffer_setting("");
        buffer_setting("=8000");
        SmallBuffers(before)
    }
}

impl Drop for SmallBuffers {
    fn drop(&mut self) {
        buffer_setting(&format!("={}", self.0.trim()));
    }
}

fn ip(arguments: &str) -> String {
    let done = Command::new("ip").args(arguments.split(' ')).output();
    let done = done.unwrap();
    assert!(done.status.success(), "ip {arguments}: {done:?}");
    String::from_utf8(done.stdout).unwrap()
}

fn in_namespace<F: Future<Output = ()>>(test: impl FnOnce() -> F) {
    nix::sched::unshare(nix::sched::CloneFlags::CLONE_NEWNET).expect("these tests need root");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    runtime.unwrap().block_on(test());
}

/// Far more changes than fit.
fn many_changes() {
    for number in 0..200 {
        ip(&format!("link add many{number} type dummy"));
    }
}

fn name_of(link: &LinkMessage) -> Option<&str> {
    link.attributes
        .iter()
        .find_map(|attribute| match attribute {
            LinkAttribute::IfName(name) => Some(name.as_str()),
            _ => None,
        })
}

/// Why requests have a connection of their own.
#[test]
#[ignore = "needs root"]
fn an_answer_is_lost_between_changes_although_the_kernel_did_what_was_asked() {
    in_namespace(|| async {
        let _small = SmallBuffers::new();
        let mut socket = Socket::new(NETLINK_ROUTE).unwrap();
        socket.bind(&SocketAddr::new(0, 1)).unwrap();
        many_changes();

        const SEQUENCE: u32 = 4711;
        let mut rule = RuleMessage::default();
        rule.header.family = AddressFamily::Inet;
        rule.header.action = RuleAction::ToTable;
        rule.attributes = vec![RuleAttribute::Table(4711)];
        let mut request = NetlinkMessage::from(RouteNetlinkMessage::NewRule(rule));
        request.header.flags = NLM_F_REQUEST | NLM_F_ACK | NLM_F_CREATE;
        request.header.sequence_number = SEQUENCE;
        request.finalize();
        let mut bytes = vec![0; request.buffer_len()];
        request.serialize(&mut bytes);
        socket.send_to(&bytes, &SocketAddr::new(0, 0), 0).unwrap();
        assert!(ip("rule").contains("lookup 4711"), "the kernel did it");

        socket.set_non_blocking(true).unwrap();
        let first = socket.recv_from_full().unwrap_err();
        assert_eq!(first.raw_os_error(), Some(libc::ENOBUFS));
        while let Ok((datagram, _)) = socket.recv_from_full() {
            let message = NetlinkMessage::<RouteNetlinkMessage>::deserialize(&datagram).unwrap();
            assert_ne!(message.header.sequence_number, SEQUENCE, "answered");
        }
    });
}

#[test]
#[ignore = "needs root"]
fn a_loss_is_told_and_nothing_older_comes_after_it() {
    in_namespace(|| async {
        let small = SmallBuffers::new();
        let mut changes = changes(&[MulticastGroup::Link]).unwrap();
        drop(small);
        // Nothing reads them meanwhile, because there is only this thread.
        many_changes();
        tokio::task::yield_now().await;
        let first = changes.next().await.unwrap();
        assert!(matches!(first, Change::Missed), "{first:?}");
        assert!(changes.next().now_or_never().is_none());

        ip("link add later type dummy");
        let Some(Change::To(RouteNetlinkMessage::NewLink(link))) = changes.next().await else {
            panic!("the change after the loss is not told");
        };
        assert_eq!(name_of(&link), Some("later"));
    });
}

#[test]
#[ignore = "needs root"]
fn requests_are_answered_between_changes() {
    in_namespace(|| async {
        let _small = SmallBuffers::new();
        let _changes = changes(&[MulticastGroup::Link]).unwrap();
        let handle = connection_for_requests().unwrap();
        many_changes();
        // A list is much longer than the buffer, too.
        let links = handle.link().get().execute().try_collect::<Vec<_>>();
        assert_eq!(answer(links).await.unwrap().len(), 201);
        let missing = handle.link().get().match_name("nobody".to_owned());
        assert!(answer(missing.execute().try_next()).await.is_err());
        for number in 0..200 {
            let link = handle.link().get().match_name(format!("many{number}"));
            let link = answer(link.execute().try_next()).await.unwrap().unwrap();
            let deleted = handle.link().del(link.header.index).execute();
            answer(deleted).await.unwrap();
        }
    });
}

/// Again and again more changes than fit, from several programs, while they are read. The kernel can
/// report a loss when nothing is left to be read, and tells nothing more until somebody reads.
#[test]
#[ignore = "needs root"]
fn changes_are_heard_however_often_there_are_too_many() {
    in_namespace(|| async {
        let small = SmallBuffers::new();
        let mut changes = changes(&[MulticastGroup::Link, MulticastGroup::Ipv4Route]).unwrap();
        drop(small);
        ip("link add lan type dummy");
        ip("link set lan up");
        let stop = Arc::new(AtomicBool::new(false));
        let programs = [4001, 4002, 4003].map(|table| {
            let stop = stop.clone();
            // In the namespace of this thread.
            std::thread::spawn(move || {
                let lines = |what| {
                    let line = |n| format!("route {what} 10.0.{n}.0/24 dev lan table {table}\n");
                    (0..250).map(line).collect::<String>()
                };
                let file = std::env::temp_dir().join(format!("changes-{table}"));
                std::fs::write(&file, lines("add") + &lines("del")).unwrap();
                while !stop.load(Ordering::Relaxed) {
                    ip(&format!("-batch {}", file.display()));
                }
                std::fs::remove_file(file).unwrap();
            })
        });
        let (started, mut losses, mut is_deaf) = (Instant::now(), 0, false);
        while started.elapsed() < Duration::from_secs(20) && !is_deaf {
            match tokio::time::timeout(Duration::from_secs(3), changes.next()).await {
                Ok(Some(change)) => losses += u32::from(matches!(change, Change::Missed)),
                Ok(None) | Err(_) => is_deaf = true,
            }
        }
        stop.store(true, Ordering::Relaxed);
        for program in programs {
            program.join().unwrap();
        }
        assert!(!is_deaf, "nothing is told any more after {losses} losses");
        assert!(losses > 100, "only {losses} losses");
    });
}
