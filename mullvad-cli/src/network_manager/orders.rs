//! Orders from the menu to Krtek.

use super::{
    entries::{Key, wanted},
    is_service_for_all,
    rules::{Krtek, Refusal},
};
use crate::cmds::{status::connections, wireguard::change_policy};
use anyhow::{Context, Result};
use mullvad_management_interface::MullvadProxyClient;
use std::{future::Future, time::Duration};
use tokio::{
    sync::watch,
    time::{Instant, sleep, timeout_at},
};

/// An order is tried for this long, for example while the service restarts.
const PATIENCE: Duration = Duration::from_secs(10);
const RETRY: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Order {
    /// Of the entry that has given it.
    pub slot: u32,
    pub number: u32,
    pub on: bool,
    /// The user doesn't expect anything of it after that.
    until: Instant,
}

impl Order {
    pub(super) fn new(slot: u32, number: u32, on: bool) -> Self {
        let until = Instant::now() + PATIENCE;
        Order {
            slot,
            number,
            on,
            until,
        }
    }
}

/// Carries out the orders for one connection, one after the other, so that a later one is never
/// overtaken. Those in between are left out. None takes the last one back.
pub(super) async fn carry_out(
    key: Key,
    orders: watch::Receiver<Option<Order>>,
    done: impl Fn(Order, Result<(), Refusal>),
) {
    let attempt = async |on| {
        // The entries stay for some seconds when the service comes back for a group only.
        if !is_service_for_all()? {
            return Ok(Some(Err(Refusal::Other)));
        }
        match on {
            true => switch_on(&key).await,
            false => set(&key, false).await.map(|()| Some(Ok(()))),
        }
    };
    try_each(key.describe(), orders, attempt, done).await;
}

/// `attempt` says nothing if it has to be asked again.
async fn try_each<A: Future<Output = Result<Option<Result<(), Refusal>>>>>(
    name: &str,
    mut orders: watch::Receiver<Option<Order>>,
    attempt: impl Fn(bool) -> A,
    done: impl Fn(Order, Result<(), Refusal>),
) {
    while orders.changed().await.is_ok() {
        let Some(order) = *orders.borrow_and_update() else {
            continue;
        };
        let mut result = Err(Refusal::Other);
        // Without a sender nobody wants it any more, either.
        while Instant::now() < order.until && !orders.has_changed().unwrap_or(true) {
            match timeout_at(order.until, attempt(order.on)).await {
                Ok(Ok(Some(answer))) => {
                    result = answer;
                    break;
                }
                Ok(Ok(None)) => sleep(RETRY).await,
                Ok(Err(error)) => {
                    eprintln!("The order for {name} failed: {error:#}");
                    sleep(RETRY).await;
                }
                Err(_) => eprintln!("No answer to the order for {name}"),
            }
        }
        done(order, result);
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
    use anyhow::bail;
    use std::cell::RefCell;
    use tokio::sync::Notify;

    /// A tunnel is deleted and comes back while "Disconnect" is still being tried.
    #[tokio::test(start_paused = true)]
    async fn an_order_that_was_taken_back_is_not_tried_again() {
        let (sender, orders) = watch::channel(None);
        let (tried, answered) = (RefCell::new(vec![]), RefCell::new(vec![]));
        let (is_trying, may_fail) = (Notify::new(), Notify::new());
        let attempt = async |on| {
            tried.borrow_mut().push(on);
            if on {
                return Ok(Some(Ok(())));
            }
            is_trying.notify_one();
            may_fail.notified().await;
            bail!("The service is away")
        };
        let done = |order: Order, result| answered.borrow_mut().push((order.slot, result));
        let user = async {
            sender.send_replace(Some(Order::new(1, 1, false)));
            is_trying.notified().await;
            sender.send_replace(None);
            sender.send_replace(Some(Order::new(2, 1, true)));
            sleep(RETRY).await;
            // The first attempt is still under way, and nothing overtakes it.
            assert_eq!(*tried.borrow(), [false]);
            may_fail.notify_one();
            sleep(RETRY * 3).await;
            drop(sender);
        };
        tokio::join!(try_each("a tunnel", orders, attempt, done), user);
        assert_eq!(*tried.borrow(), [false, true]);
        let expected = [(1, Err(Refusal::Other)), (2, Ok(()))];
        assert_eq!(*answered.borrow(), expected);
    }

    #[tokio::test(start_paused = true)]
    async fn without_a_sender_nothing_is_tried_again() {
        let (sender, orders) = watch::channel(None);
        let tried = RefCell::new(0);
        let sender = RefCell::new(Some(sender));
        let attempt = async |_| {
            *tried.borrow_mut() += 1;
            sender.take();
            bail!("The service is away")
        };
        let order = Order::new(1, 1, false);
        sender.borrow().as_ref().unwrap().send_replace(Some(order));
        try_each("a tunnel", orders, attempt, |_, _| {}).await;
        assert_eq!(*tried.borrow(), 1);
    }

    /// Also if one before it has used up the time.
    #[tokio::test(start_paused = true)]
    async fn an_order_is_not_carried_out_long_after_the_click() {
        let (sender, orders) = watch::channel(None);
        let tried = RefCell::new(vec![]);
        let attempt = async |on| {
            tried.borrow_mut().push(on);
            std::future::pending().await
        };
        let done = RefCell::new(vec![]);
        let user = async {
            sender.send_replace(Some(Order::new(1, 1, false)));
            sleep(RETRY).await;
            sender.send_replace(Some(Order::new(1, 2, true)));
            sleep(PATIENCE).await;
            assert_eq!(*done.borrow(), [1, 2]);
            drop(sender);
        };
        let answered = |order: Order, _| done.borrow_mut().push(order.number);
        tokio::join!(try_each("a tunnel", orders, attempt, answered), user);
        assert_eq!(*tried.borrow(), [false, true]);
    }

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
