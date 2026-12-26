//! Runs home WireGuard tunnels with the product's Linux engine, without the daemon.
//!
//! For the test network in `test/private-paths` only. Keys come from files, never from the
//! command line. Usage: `home_native STATE_FILE TUNNEL_FILE...`
//!
//! A tunnel file has one `NAME=VALUE` per line, see [`Tunnel`]. `STATE_FILE` stands in for the
//! daemon: while Mullvad is connected it holds `INTERFACE ADDRESS,ADDRESS DNS,DNS`,
//! otherwise it is empty or missing. Each change of status is printed.

#[cfg(target_os = "linux")]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    linux::run(std::env::args().skip(1)).await
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        collections::HashMap, error::Error, io, net::IpAddr, path::PathBuf, sync::Arc,
        time::Duration,
    };
    use talpid_types::{
        net::wireguard::{PrivateKey, PublicKey},
        relay_flow::RelaySources,
    };
    use talpid_wireguard::{
        home_carrier::HomeRoamingConfig,
        home_native::{HomeLink, HomeNative, HomeSystem, MullvadTunnel, NativeNames},
    };
    use tokio::sync::{Notify, watch};

    type Result<T> = std::result::Result<T, Box<dyn Error>>;

    /// `INTERFACE`, `PRIVATE_KEY_FILE`, `PEER_KEY`, `HOST`, `PORT` and `ADDRESSES` are needed.
    /// `MTU`, `KEEPALIVE`, `NESTED=1`, `DIRECT_MARK`, `NESTED_MARK` and `OPEN` are optional.
    /// `OPEN` is a program to run for every connection, before its first packet.
    struct Tunnel(HashMap<String, String>);

    impl Tunnel {
        fn read(path: &str) -> Result<Self> {
            let text = std::fs::read_to_string(path)?;
            let pairs = text.lines().filter_map(|line| line.split_once('='));
            Ok(Self(
                pairs
                    .map(|(name, value)| (name.to_owned(), value.to_owned()))
                    .collect(),
            ))
        }

        fn get(&self, name: &str) -> Result<&str> {
            self.0
                .get(name)
                .map(String::as_str)
                .ok_or_else(|| format!("{name} is missing").into())
        }

        fn number<T: std::str::FromStr>(&self, name: &str) -> Result<Option<T>> {
            let Some(value) = self.0.get(name) else {
                return Ok(None);
            };
            let number = value.parse().map_err(|_| format!("{name} is no number"))?;
            Ok(Some(number))
        }

        fn config(&self) -> Result<HomeRoamingConfig> {
            let key = std::fs::read_to_string(self.get("PRIVATE_KEY_FILE")?)?;
            Ok(HomeRoamingConfig {
                endpoint_host: self.get("HOST")?.to_owned(),
                endpoint_port: self.get("PORT")?.parse()?,
                private_key: PrivateKey::from_base64(key.trim()).map_err(|_| "bad private key")?,
                public_key: PublicKey::from_base64(self.get("PEER_KEY")?)
                    .map_err(|_| "bad peer key")?,
                psk: None,
                allowed_ips: vec!["0.0.0.0/0".parse()?, "::/0".parse()?],
                keepalive: self.number("KEEPALIVE")?,
                assigned: sources(self.get("ADDRESSES")?)?,
                configured_mtu: self.number("MTU")?,
                route_through_mullvad: self.0.contains_key("NESTED"),
                amnezia: None,
            })
        }

        fn names(&self) -> Result<NativeNames> {
            Ok(NativeNames {
                interface: self.get("INTERFACE")?.to_owned(),
                direct_mark: self.number("DIRECT_MARK")?.unwrap_or(0),
                nested_mark: self.number("NESTED_MARK")?.unwrap_or(0),
            })
        }
    }

    fn addresses(list: &str) -> Result<Vec<IpAddr>> {
        Ok(list
            .split(',')
            .filter(|address| !address.is_empty())
            .map(str::parse)
            .collect::<std::result::Result<_, _>>()?)
    }

    fn sources(list: &str) -> Result<RelaySources> {
        let mut sources = RelaySources {
            ipv4: None,
            ipv6: None,
        };
        for address in addresses(list)? {
            match address {
                IpAddr::V4(address) => sources.ipv4 = Some(address),
                IpAddr::V6(address) => sources.ipv6 = Some(address),
            }
        }
        Ok(sources)
    }

    fn mullvad(state: &str) -> Result<Option<MullvadTunnel>> {
        let words: Vec<&str> = state.split_whitespace().collect();
        let [interface, own, dns] = words[..] else {
            return Ok(None);
        };
        Ok(Some(MullvadTunnel {
            interface: interface.to_owned(),
            addresses: addresses(own)?,
            dns_servers: addresses(dns)?,
        }))
    }

    /// Runs the program that stands in for the system layer.
    struct Script(Option<PathBuf>);

    impl HomeSystem for Script {
        async fn open(&self, link: HomeLink) -> io::Result<()> {
            println!("{} open {link:?}", link.interface);
            let Some(program) = &self.0 else {
                return Ok(());
            };
            let done = tokio::process::Command::new(program)
                .arg(&link.interface)
                .arg(link.endpoint.ip().to_string())
                .arg(link.mtu.to_string())
                .status()
                .await?;
            done.success()
                .then_some(())
                .ok_or_else(|| io::Error::other("the system program failed"))
        }
    }

    /// Everything the engine logs, at every level, so that a test can look for keys in it.
    struct Print;

    impl log::Log for Print {
        fn enabled(&self, _: &log::Metadata<'_>) -> bool {
            true
        }

        fn log(&self, record: &log::Record<'_>) {
            println!("[{}] {}", record.level(), record.args());
        }

        fn flush(&self) {}
    }

    pub async fn run(mut arguments: impl Iterator<Item = String>) -> Result<()> {
        // Fails inside a program that has its own.
        if log::set_logger(&Print).is_ok() {
            log::set_max_level(log::LevelFilter::Trace);
        }
        let state = PathBuf::from(arguments.next().ok_or("STATE_FILE is missing")?);
        let (signal, connected) = watch::channel(None);
        let changed = Arc::<Notify>::default();
        let mut tunnels = Vec::new();
        for path in arguments {
            let tunnel = Tunnel::read(&path)?;
            let names = tunnel.names()?;
            tunnels.push((
                names.interface.clone(),
                HomeNative::spawn(
                    tunnel.config()?,
                    names,
                    Arc::new(Script(tunnel.0.get("OPEN").map(PathBuf::from))),
                    connected.clone(),
                    changed.clone(),
                ),
                None,
            ));
        }
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        loop {
            let now = mullvad(&std::fs::read_to_string(&state).unwrap_or_default())?;
            signal.send_if_modified(|current| {
                let different = *current != now;
                *current = now;
                different
            });
            for (name, tunnel, shown) in &mut tunnels {
                let status = tunnel.status();
                if shown.replace(status) != Some(status) {
                    println!("{name} {status:?}");
                }
            }
            tokio::select! {
                _ = terminate.recv() => break,
                () = changed.notified() => (),
                () = tokio::time::sleep(Duration::from_millis(20)) => (),
            }
        }
        for (_, tunnel, _) in tunnels {
            tunnel.stop().await?;
        }
        Ok(())
    }
}
