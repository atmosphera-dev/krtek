//! Runtime-only lease on the platform's selected non-VPN Internet network.
use std::sync::{Arc, Mutex, Weak};

use tokio::sync::watch;

use crate::local_network::LocalPhysicalPrefix;

type Retire = dyn Fn() + Send + Sync;

#[derive(Clone, Eq, PartialEq)]
#[cfg_attr(target_os = "android", derive(jnix::FromJava))]
#[cfg_attr(target_os = "android", jnix(package = "net.mullvad.talpid.model"))]
pub struct HomeNetworkObservation {
    pub handle: i64,
    pub transport: i32,
    pub addresses: Vec<LocalPhysicalPrefix>,
}

impl HomeNetworkObservation {
    pub const WIFI: i32 = 1;
}

impl std::fmt::Debug for HomeNetworkObservation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HomeNetworkObservation")
            .field("transport", &self.transport)
            .field("address_count", &self.addresses.len())
            .finish_non_exhaustive()
    }
}

/// An exact selection incarnation, never revived when the same network returns.
pub struct HomeNetwork {
    token: i64,
    observation: HomeNetworkObservation,
    state: Mutex<Selection>,
}

#[derive(Default)]
struct Selection {
    retired: bool,
    retire_attempt: Option<Weak<Retire>>,
}

impl HomeNetwork {
    pub fn token(&self) -> i64 {
        self.token
    }

    pub fn observation(&self) -> &HomeNetworkObservation {
        &self.observation
    }

    /// Install the revocation hook before setup/activation. Neither the hook
    /// nor operations fenced by this lock may call the platform or await.
    pub fn bind_attempt(&self, retire: &Arc<Retire>) -> bool {
        let mut selection = self.state.lock().expect("Home selection");
        if selection.retired
            || selection
                .retire_attempt
                .as_ref()
                .and_then(Weak::upgrade)
                .is_some()
        {
            return false;
        }
        selection.retire_attempt = Some(Arc::downgrade(retire));
        true
    }

    pub fn with_current<T>(&self, apply: impl FnOnce() -> T) -> Option<T> {
        let selection = self.state.lock().expect("Home selection");
        (!selection.retired).then(apply)
    }

    fn retire(&self) {
        let mut selection = self.state.lock().expect("Home selection");
        selection.retired = true;
        if let Some(retire) = selection
            .retire_attempt
            .take()
            .and_then(|hook| hook.upgrade())
        {
            retire();
        }
    }
}

/// One serial platform producer; current authority is closed before waking Home.
pub struct HomeNetworkFeed {
    serial: Mutex<FeedState>,
    selected: watch::Sender<Option<Arc<HomeNetwork>>>,
}

pub type HomeSelectionObserver = Arc<dyn Fn(Option<&HomeNetworkObservation>) + Send + Sync>;

struct FeedState {
    token: Option<i64>,
    observer: Option<HomeSelectionObserver>,
}

impl Default for HomeNetworkFeed {
    fn default() -> Self {
        Self {
            serial: Mutex::new(FeedState {
                token: Some(0),
                observer: None,
            }),
            selected: watch::channel(None).0,
        }
    }
}

impl HomeNetworkFeed {
    pub fn subscribe(&self) -> watch::Receiver<Option<Arc<HomeNetwork>>> {
        self.selected.subscribe()
    }

    /// Synchronous policy notification, before a new carrier can use the selection.
    /// The callback must not reenter the feed or call the Android platform.
    pub fn observe(&self, observer: HomeSelectionObserver) {
        let mut state = self.serial.lock().expect("Home network feed");
        let selected = self.selected.borrow();
        observer(selected.as_deref().map(HomeNetwork::observation));
        state.observer = Some(observer);
    }

    pub fn publish(&self, token: i64, observation: Option<HomeNetworkObservation>) {
        let mut serial = self.serial.lock().expect("Home network feed");
        if serial.token.is_none_or(|last| token <= last) {
            return;
        }
        serial.token = Some(token);
        self.replace(
            serial.observer.as_ref(),
            observation.map(|observation| {
                Arc::new(HomeNetwork {
                    token,
                    observation,
                    state: Mutex::default(),
                })
            }),
        );
    }

    pub fn close(&self) {
        let mut serial = self.serial.lock().expect("Home network feed");
        if serial.token.take().is_some() {
            self.replace(serial.observer.as_ref(), None);
        }
    }

    fn replace(&self, observer: Option<&HomeSelectionObserver>, next: Option<Arc<HomeNetwork>>) {
        if let Some(old) = self.selected.borrow().as_ref() {
            old.retire();
        }
        if let Some(observer) = observer {
            observer(next.as_deref().map(HomeNetwork::observation));
        }
        self.selected.send_replace(next);
    }
}
