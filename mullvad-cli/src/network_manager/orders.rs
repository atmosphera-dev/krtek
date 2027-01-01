//! Orders from the menu to Krtek.

use super::{
    entries::{Key, wanted},
    rules::{Krtek, Refusal},
};
use crate::cmds::{status::connections, wireguard::change_policy};
use anyhow::{Context, Result};
use mullvad_management_interface::MullvadProxyClient;
use std::time::Duration;
use tokio::{
    sync::watch,
    time::{Instant, sleep, timeout_at},
};

/// An order is tried for this long, for example while the service restarts.
const PATIENCE: Duration = Duration::from_secs(10);
const RETRY: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug)]
pub(super) struct Order {
    pub number: u32,
    pub on: bool,
}

/// Carries out the orders for one entry, one after the other, so that a later one is never
/// overtaken. Those in between are left out.
pub(super) async fn carry_out(
    key: Key,
    mut orders: watch::Receiver<Option<Order>>,
    done: impl Fn(u32, Result<(), Refusal>),
) {
    while orders.changed().await.is_ok() {
        let Some(order) = *orders.borrow_and_update() else {
            continue;
        };
        let until = Instant::now() + PATIENCE;
        let mut result = Err(Refusal::Other);
        while Instant::now() < until && !orders.has_changed().unwrap_or(false) {
            let attempt = async {
                match order.on {
                    true => switch_on(&key).await,
                    false => set(&key, false).await.map(|()| Some(Ok(()))),
                }
            };
            match timeout_at(until, attempt).await {
                Ok(Ok(Some(answer))) => {
                    result = answer;
                    break;
                }
                Ok(Ok(None)) => sleep(RETRY).await,
                Ok(Err(error)) => {
                    eprintln!("The order for {} failed: {error:#}", key.describe());
                    sleep(RETRY).await;
                }
                Err(_) => eprintln!("No answer to the order for {}", key.describe()),
            }
        }
        done(order.number, result);
    }
}

/// Asks first, because without a login Mullvad would only block the internet. An error is tried again,
/// and nothing means that it has to be asked again: Krtek is still on its way off, and says only then
/// whether it can be switched on.
async fn switch_on(key: &Key) -> Result<Option<Result<(), Refusal>>> {
    let line = connections::read_now().await?;
    let entries = wanted(&line).context("The service doesn't say its state")?;
    let entry = entries.into_iter().find(|entry| entry.key == *key);
    match may_switch_on(key, entry.map(|entry| entry.krtek)) {
        Some(Ok(())) => set(key, true).await.map(|()| Some(Ok(()))),
        other => Ok(other),
    }
}

/// Mullvad has no entry while it is off and nobody is logged in.
fn may_switch_on(key: &Key, krtek: Option<Krtek>) -> Option<Result<(), Refusal>> {
    let Some(krtek) = krtek else {
        return Some(Err(match key {
            Key::Mullvad => Refusal::Login,
            Key::Tunnel(_) => Refusal::Other,
        }));
    };
    match krtek.refusal {
        None => Some(Ok(())),
        Some(_) if krtek.is_on => None,
        Some(refusal) => Some(Err(refusal)),
    }
}

async fn set(key: &Key, on: bool) -> Result<()> {
    match key {
        Key::Mullvad => {
            let mut service = MullvadProxyClient::new().await?;
            match on {
                true => service.connect_tunnel().await?,
                false => service.disconnect_tunnel("krtek network-manager").await?,
            };
            Ok(())
        }
        Key::Tunnel(id) => {
            let change = change_policy(|policy| {
                let mut tunnels = policy.home_tunnels.iter_mut();
                let tunnel = tunnels.find(|tunnel| tunnel.id.to_string() == *id);
                tunnel.context("There is no such tunnel")?.enabled = on;
                Ok(())
            });
            change.await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_switched_on_that_krtek_refuses() {
        let krtek = |is_on, refusal| {
            Some(Krtek {
                is_on,
                is_settled: true,
                refusal,
                can_switch_off: is_on,
            })
        };
        let (login, other) = (Some(Refusal::Login), Some(Refusal::Other));
        let tunnel = Key::Tunnel("1".to_owned());
        for (key, krtek, expected) in [
            (&Key::Mullvad, krtek(false, None), Some(Ok(()))),
            // An error blocks. Krtek is on, and can be told to try again.
            (&Key::Mullvad, krtek(true, None), Some(Ok(()))),
            (
                &Key::Mullvad,
                krtek(false, login),
                Some(Err(Refusal::Login)),
            ),
            (&Key::Mullvad, None, Some(Err(Refusal::Login))),
            (&tunnel, krtek(false, other), Some(Err(Refusal::Other))),
            (&tunnel, None, Some(Err(Refusal::Other))),
            // It is asked again when that is off.
            (&tunnel, krtek(true, other), None),
            (&Key::Mullvad, krtek(true, login), None),
        ] {
            assert_eq!(may_switch_on(key, krtek), expected, "{key:?} {krtek:?}");
        }
    }
}
