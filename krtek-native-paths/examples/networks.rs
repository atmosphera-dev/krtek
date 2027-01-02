//! Prints the networks of this machine as JSON, one line for each change, for tests in a
//! disposable virtual machine. It changes nothing. The lines contain names and addresses.

#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    use krtek_native_paths::{Guard, Network, Networks, RouteKind, watch_networks};
    use serde_json::{Value, json};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn describe(network: &Network) -> Value {
        let text = |values: &mut dyn Iterator<Item = String>| values.collect::<Vec<_>>();
        json!({
            "interface": network.interface.0,
            "transport": format!("{:?}", network.transport),
            "addresses": text(&mut network.addresses.iter().map(|address| address.to_string())),
            "routes": text(&mut network.routes.iter().map(|route| match (route.kind, route.gateway) {
                (RouteKind::Unicast, Some(gateway)) => format!("{} via {gateway}", route.destination),
                (RouteKind::Unicast, None) => route.destination.to_string(),
                (kind, _) => format!("{} {kind:?}", route.destination),
            })),
            "dns_servers": text(&mut network.dns_servers.iter().map(|server| server.to_string())),
            "ssid": network.wifi.as_ref().map(|wifi| String::from_utf8_lossy(&wifi.ssid)),
            "access_point": network.wifi.as_ref().map(|wifi| {
                wifi.access_point.0.map(|byte| format!("{byte:02x}")).join(":")
            }),
            "since": network.wifi.as_ref().map(|wifi| wifi.since.map(|since| since.0.as_secs_f64())),
        })
    }

    let print = |networks: &Option<Networks>| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let networks = networks.as_ref();
        let line = json!({
            "ts": now.as_secs_f64(),
            "list": networks.map(|all| all.list.iter().map(describe).collect::<Vec<_>>()),
            "selected": networks.and_then(|all| all.selected).map(|interface| interface.0),
        });
        println!("{line}");
    };
    let mut networks = watch_networks(&Guard::default()).expect("the kernel can be asked");
    loop {
        print(&networks.borrow_and_update());
        if networks.changed().await.is_err() {
            return;
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {}
