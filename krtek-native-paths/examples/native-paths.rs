//! Drives the crate from a script, for tests in a disposable virtual machine. It changes the
//! routes and the firewall of the machine it runs on.
//!
//! native-paths serve OPENINGS_PROGRAM   takes orders on standard input, one JSON value a line:
//!     {"restrict": PLAN}, {"apply": PLAN} or {"clear": null}, and answers {"done": ERROR or null}
//! native-paths boot-block RANGE...
//! native-paths clear
//!
//! PLAN: {"revision": 1, "paths": [["192.0.2.0/24", "wireguard" or "blocked"]],
//!        "tunnel": null or {"interface": "krtek-wg", "addresses": [], "mtu": 1420,
//!                           "through_mullvad": false, "endpoint": "192.0.2.1:51820"},
//!        "mullvad": "off", "blocked" or the interface it is connected with}
//!
//! OPENINGS_PROGRAM stands in for the hook in Mullvad's firewall. It gets the openings as JSON.

#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> linux::Result<()> {
    linux::main().await
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
mod linux {
    use krtek_native_paths::{
        Carrier, HookError, MullvadState, NativePaths, Openings, Path, SystemPlan, Tunnel,
        boot_block, clear,
    };
    use serde_json::{Value, json};
    use std::{io::Write, process::Command};
    use tokio::io::{AsyncBufReadExt, BufReader, stdin};

    pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

    pub async fn main() -> Result<()> {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["serve", program] => serve(program.to_owned()).await,
            ["boot-block", ref ranges @ ..] => {
                let ranges: std::result::Result<Vec<_>, _> =
                    ranges.iter().map(|range| range.parse()).collect();
                Ok(boot_block(&ranges?)?)
            }
            ["clear"] => Ok(clear().await?),
            _ => Err("see the comment at the top of the source".into()),
        }
    }

    async fn serve(program: String) -> Result<()> {
        // Without the hook in Mullvad's routing rules: a route manager of our own would remove the
        // rules of the Mullvad app it is tested with.
        let paths = NativePaths::new(
            move |openings| run_program(&program, &openings),
            |_| async { Ok(()) },
        )?;
        let mut status = paths.status();
        tokio::spawn(async move {
            while status.changed().await.is_ok() {
                let now = format!("{:?}", *status.borrow_and_update());
                say(&json!({ "status": now }));
            }
        });
        let mut lines = BufReader::new(stdin()).lines();
        while let Some(line) = lines.next_line().await? {
            let order: Value = serde_json::from_str(&line)?;
            let result = if let Some(plan) = order.get("restrict") {
                paths.restrict(&parse_plan(plan)?)
            } else if let Some(plan) = order.get("apply") {
                paths.apply(parse_plan(plan)?).await
            } else if order.get("clear") == Some(&Value::Null) {
                paths.clear().await
            } else {
                return Err(format!("not an order: {line}").into());
            };
            say(&json!({ "done": result.err().map(|error| format!("{error:?}")) }));
        }
        Ok(())
    }

    fn say(message: &Value) {
        let mut out = std::io::stdout().lock();
        // Nobody listens any more: go on until standard input ends too.
        let _ = writeln!(out, "{message}").and_then(|()| out.flush());
    }

    fn run_program(program: &str, openings: &Openings) -> std::result::Result<(), HookError> {
        let carrier = openings.carrier.map(|carrier| {
            json!({
                "address": carrier.endpoint.ip().to_string(),
                "port": carrier.endpoint.port(),
                "mark": carrier.fwmark,
            })
        });
        let openings = json!({ "interface": openings.tunnel_interface, "carrier": carrier });
        let status = Command::new(program).arg(openings.to_string()).status()?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("{program}: {status}").into())
        }
    }

    fn parse_plan(plan: &Value) -> Result<SystemPlan> {
        let paths = list(&plan["paths"])?
            .iter()
            .map(|entry| {
                let path = match text(&entry[1])? {
                    "wireguard" => Path::WireGuard,
                    "blocked" => Path::Blocked,
                    other => return Err(format!("not a path: {other}").into()),
                };
                Ok((text(&entry[0])?.parse()?, path))
            })
            .collect::<Result<_>>()?;
        let tunnel = match &plan["tunnel"] {
            Value::Null => None,
            tunnel => Some(parse_tunnel(tunnel)?),
        };
        let mullvad = match text(&plan["mullvad"])? {
            "off" => MullvadState::Off,
            "blocked" => MullvadState::Blocked,
            interface => MullvadState::Connected {
                interface: interface.to_owned(),
            },
        };
        Ok(SystemPlan {
            revision: plan["revision"].as_u64().ok_or("no revision")?,
            paths,
            tunnel,
            mullvad,
            dns: None,
            excluded_apps: None,
        })
    }

    fn parse_tunnel(tunnel: &Value) -> Result<Tunnel> {
        let endpoint = text(&tunnel["endpoint"])?.parse()?;
        let through_mullvad = tunnel["through_mullvad"].as_bool().ok_or("which way?")?;
        Ok(Tunnel {
            interface: text(&tunnel["interface"])?.to_owned(),
            addresses: list(&tunnel["addresses"])?
                .iter()
                .map(|address| Ok(text(address)?.parse()?))
                .collect::<Result<_>>()?,
            mtu: tunnel["mtu"].as_u64().ok_or("no MTU")?.try_into()?,
            carrier: if through_mullvad {
                Carrier::ThroughMullvad { endpoint }
            } else {
                Carrier::Direct { endpoint }
            },
        })
    }

    fn text(value: &Value) -> Result<&str> {
        value
            .as_str()
            .ok_or_else(|| format!("not a text: {value}").into())
    }

    fn list(value: &Value) -> Result<&Vec<Value>> {
        value
            .as_array()
            .ok_or_else(|| format!("not a list: {value}").into())
    }
}
