//! What a tunnel sends while its server is away, and when it is back. With a real WireGuard
//! server, in real time: they take minutes.

use super::{
    tests::{in_namespace, sh},
    *,
};
use crate::{
    native_paths::{fixtures::home_policy, policy::Policy},
    settings::file_vault::FileVault,
};
use krtek_private_paths::Credentials;
use mullvad_types::settings::local_network_access::{LocalNetworkAccess, home_tunnel::HomeTunnel};
use std::path::PathBuf;
use talpid_types::net::wireguard::PrivateKey;
use tokio::{net::UdpSocket, time::sleep};

/// The engine asks every five seconds, so this long without a packet means that it has stopped.
const NOBODY_ASKS: Duration = Duration::from_secs(12);
/// More than the longest search, and than what is still under way before it.
const SEARCH_ENDS: Duration = Duration::from_secs(5 * 60);
/// Enough for an answer, and much shorter than any pause.
pub(super) const AT_ONCE: Duration = Duration::from_secs(20);
const FIRST_PAUSE: Duration = Duration::from_secs(60);
const SECOND_PAUSE: Duration = Duration::from_secs(120);
const UNUSED_CHECK: Duration = Duration::from_secs(15 * 60);

pub(super) fn must(command: &str) {
    let done = std::process::Command::new("sh")
        .args(["-ec", command])
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{command}: {error}");
}

/// The server of [`home_policy`], in a network of its own behind a cable.
pub(super) struct Server {
    pub namespace: String,
}

impl Server {
    fn start(key: &PrivateKey, client: &PrivateKey) -> Self {
        // First, so that it also cleans up after a setup that fails.
        let server = Self {
            namespace: format!("krtek-lost-{}", uuid::Uuid::new_v4().simple()),
        };
        let namespace = &server.namespace;
        let (key, client) = (key.to_base64(), client.public_key().to_base64());
        must(&format!(
            "ip netns add {namespace}
             ip link add cable type veth peer name far netns {namespace}
             ip addr add 198.51.100.1/24 dev cable; ip link set cable up
             server='ip -n {namespace}'
             $server addr add 198.51.100.22/24 dev far; $server link set far up
             $server link add wg0 type wireguard
             echo '{key}' | ip netns exec {namespace} wg set wg0 listen-port 51820 \
                 private-key /dev/stdin peer '{client}' allowed-ips 10.50.0.2/32
             $server addr add 10.50.0.1/24 dev wg0; $server link set wg0 up
             ip netns exec {namespace} nft 'add table inet door
                 add counter inet door asked
                 add chain inet door in {{ type filter hook input priority 0; }}
                 add chain inet door out {{ type filter hook output priority 0; }}'"
        ));
        server.set_away(false);
        server
    }

    /// It gets and sends nothing then, but what the client sends is still counted.
    /// What comes out of the tunnel gets no reply, so that only the client begins anything.
    fn set_away(&self, away: bool) {
        let namespace = &self.namespace;
        let drop = if away { "drop" } else { "accept" };
        must(&format!(
            "ip netns exec {namespace} nft 'flush chain inet door in; flush chain inet door out
                 add rule inet door out udp sport 51820 {drop}
                 add rule inet door in udp dport 51820 counter name asked {drop}
                 add rule inet door in iifname wg0 drop'"
        ));
    }

    /// Every packet of the tunnel so far.
    fn packets(&self) -> u64 {
        let namespace = &self.namespace;
        let counter = sh(&format!(
            "ip netns exec {namespace} nft list counter inet door asked"
        ));
        let mut words = counter.split_whitespace();
        words.find(|word| *word == "packets").expect("a counter");
        words.next().unwrap().parse().unwrap()
    }

    async fn is_asked_within(&self, time: Duration) -> bool {
        let before = self.packets();
        let asked = async {
            while self.packets() == before {
                sleep(Duration::from_millis(500)).await;
            }
        };
        tokio::time::timeout(time, asked).await.is_ok()
    }

    async fn is_left_alone(&self) {
        let asked = async { while self.is_asked_within(NOBODY_ASKS).await {} };
        let ended = tokio::time::timeout(SEARCH_ENDS, asked).await;
        assert!(ended.is_ok(), "still asked after {SEARCH_ENDS:?}");
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let namespace = &self.namespace;
        sh(&format!("ip netns del {namespace}; ip link del cable"));
    }
}

/// A tunnel without a persistent keepalive, and an app that uses it when it is told to.
pub(super) struct Client {
    paths: LinuxPaths,
    policy: Policy,
    saved: LocalNetworkAccess,
    pub status: watch::Receiver<ImplementationStatus>,
    app: UdpSocket,
    directory: PathBuf,
}

impl Client {
    async fn start(
        key: &PrivateKey,
        server: &PrivateKey,
        change: impl FnOnce(&mut HomeTunnel),
    ) -> Self {
        let directory = std::env::temp_dir().join(format!("lost-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&directory).unwrap();
        let vault = Arc::new(FileVault::new(&directory));
        let mut saved = home_policy(&["10.0.0.0/8"]);
        let tunnel = &mut saved.home_tunnels[0];
        tunnel.peer_public_key = *server.public_key().as_bytes();
        change(tunnel);
        let keys = Credentials::new(&key.to_bytes(), None);
        vault.stage(CredentialRef::from(&*tunnel), &keys).unwrap();
        let policy = Policy::new(&saved);
        let mut paths = LinuxPaths::new(policy.plan(), vault).unwrap();
        paths.apply(policy.plan(), Cause::UserOrTunnel).await;
        let status = paths.status();
        let app = UdpSocket::bind("0.0.0.0:0").await.unwrap();
        Self {
            paths,
            policy,
            saved,
            status,
            app,
            directory,
        }
    }

    fn is_connected(&self) -> bool {
        is_connected(&self.status.borrow())
    }

    pub async fn becomes(&mut self, connected: bool, within: Duration) {
        let expected = self
            .status
            .wait_for(|status| is_connected(status) == connected);
        let became = tokio::time::timeout(within, expected).await.is_ok();
        assert!(became, "not within {within:?}: connected {connected}");
    }

    async fn use_the_tunnel(&self) {
        self.app.send_to(b"hello", "10.50.0.1:9").await.unwrap();
    }

    async fn turn_off(&mut self) {
        self.saved.home_tunnels[0].enabled = false;
        self.policy.commit(&self.saved, |_| ());
        let plan = self.policy.plan();
        self.paths.apply(plan, Cause::UserOrTunnel).await;
    }

    pub async fn stop(mut self) {
        self.paths.shutdown().await.unwrap();
        std::fs::remove_dir_all(&self.directory).unwrap();
    }
}

fn is_connected(status: &ImplementationStatus) -> bool {
    matches!(status.wireguard, Some(HomeTunnelState::Connected { .. }))
}

pub(super) async fn start() -> (Server, Client) {
    start_with(|_| ()).await
}

/// With a tunnel that is not quite the one of [`home_policy`].
pub(super) async fn start_with(change: impl FnOnce(&mut HomeTunnel)) -> (Server, Client) {
    let (server_key, key) = (PrivateKey::new_from_random(), PrivateKey::new_from_random());
    let server = Server::start(&server_key, &key);
    let mut client = Client::start(&key, &server_key, change).await;
    client.becomes(true, AT_ONCE).await;
    (server, client)
}

/// The server goes, an app notices it, and the first search ends in vain.
async fn lose(server: &Server, client: &mut Client) {
    server.set_away(true);
    client.use_the_tunnel().await;
    client.becomes(false, Duration::from_secs(60)).await;
    server.is_left_alone().await;
    assert!(!client.is_connected());
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn a_lost_server_is_asked_in_pauses_and_found_again() {
    in_namespace(async || {
        let (server, mut client) = start().await;

        // It stays away for longer than the first pause, and comes back in the second one.
        lose(&server, &mut client).await;
        assert!(
            server.is_asked_within(FIRST_PAUSE).await,
            "not asked after the first pause"
        );
        server.is_left_alone().await;
        server.set_away(false);
        assert!(
            !server.is_asked_within(FIRST_PAUSE).await,
            "the second pause is not longer than the first"
        );
        assert!(!client.is_connected());
        // Nobody uses the tunnel, so this is the next attempt.
        client.becomes(true, SECOND_PAUSE).await;

        // An app does not wait for the end of a pause.
        lose(&server, &mut client).await;
        server.set_away(false);
        assert!(!server.is_asked_within(NOBODY_ASKS).await, "not a pause");
        client.use_the_tunnel().await;
        client.becomes(true, AT_ONCE).await;

        // Neither does a network that comes back.
        lose(&server, &mut client).await;
        server.set_away(false);
        assert!(!server.is_asked_within(NOBODY_ASKS).await, "not a pause");
        must("ip link set cable down");
        sleep(Duration::from_secs(3)).await;
        must("ip link set cable up");
        client.becomes(true, AT_ONCE).await;

        // Turned off in the middle of a search, it is quiet at once.
        server.set_away(true);
        client.use_the_tunnel().await;
        client.becomes(false, Duration::from_secs(60)).await;
        assert!(server.is_asked_within(NOBODY_ASKS).await, "not a search");
        client.turn_off().await;
        assert!(!server.is_asked_within(FIRST_PAUSE).await, "sent while off");
        client.stop().await;
    });
}

#[test]
#[ignore = "needs root in a disposable machine"]
fn an_unused_tunnel_notices_that_its_server_is_gone() {
    in_namespace(async || {
        let (server, mut client) = start().await;
        server.is_left_alone().await;
        server.set_away(true);
        assert!(!server.is_asked_within(FIRST_PAUSE).await, "not unused");
        assert!(client.is_connected(), "it has not asked yet");
        client.becomes(false, UNUSED_CHECK + FIRST_PAUSE).await;

        server.set_away(false);
        client.becomes(true, AT_ONCE).await;
        client.stop().await;
    });
}
