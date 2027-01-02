//! Krtek's hook in system DNS. While there is a forwarder, the system asks it in every state of the
//! tunnel, and only Krtek may ask Mullvad's DNS servers. Without one, everything is upstream's.

use super::Hooks;
use std::{
    net::IpAddr,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};
use talpid_dns::{ClaimedNames, DnsConfig, DnsMonitor, Error as DnsError, ResolvedDnsConfig};
use talpid_error::ErrorExt;

/// A DNS server on this machine that decides for each name whom to ask.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Forwarder {
    /// A link that exists only for this. Some DNS managers attach servers to a link, and don't
    /// accept the loopback one.
    pub interface: String,
    /// Where it listens, on port 53. This becomes the system's only DNS server.
    pub address: IpAddr,
    /// The names that the system asks it for. Every name, where the system can't tell them apart.
    pub names: ClaimedNames,
    /// Packets with one of these marks may go to Mullvad's DNS servers: the forwarder's own, and
    /// whatever else of Krtek asks them. No others may.
    pub marks: Vec<u32>,
    /// Is on connections that were redirected to the forwarder, which may pass.
    pub connection_mark: u32,
}

impl Forwarder {
    /// Every ordinary packet and connection has the mark zero.
    fn is_marked(&self) -> bool {
        self.connection_mark != 0 && !self.marks.contains(&0)
    }

    fn dns_config(&self) -> ResolvedDnsConfig {
        let config = DnsConfig::from_addresses(&[self.address], &[]).resolve(&[]);
        config.claiming(self.names.clone())
    }
}

/// Why the forwarder is not, or not completely, in use or out of use.
#[derive(Debug, thiserror::Error)]
pub enum ForwarderError {
    /// Zero would open Mullvad's DNS servers for everybody.
    #[error("The DNS forwarder needs marks other than zero")]
    Unmarked,
    /// The firewall is as it was. The next policy follows the change.
    #[error("Failed to change who may ask Mullvad's DNS servers")]
    Firewall(#[source] crate::firewall::Error),
    /// The next state of the tunnel tries again.
    #[error("Failed to change the system's DNS server")]
    Dns(#[source] DnsError),
    /// The task that changes them was stopped.
    #[error("The change of the DNS forwarder was interrupted")]
    Interrupted,
}

impl Hooks {
    /// Use this forwarder, or none. Can be called at any time, and again after an error.
    ///
    /// The forwarder has to answer already, and has to go on until it was replaced. When the state
    /// machine ends, it restores system DNS.
    ///
    /// Returns whether system DNS is as wanted. Before the state machine has started, it is not
    /// changed yet.
    pub async fn set_forwarder(
        &self,
        forwarder: Option<Forwarder>,
    ) -> Result<bool, ForwarderError> {
        let hooks = self.clone();
        // Setting DNS blocks, and waits for other programs.
        let change = tokio::task::spawn_blocking(move || hooks.change_forwarder(forwarder));
        change.await.map_err(|_| ForwarderError::Interrupted)?
    }

    /// The system has forgotten the forwarder. The next [`Self::set_forwarder`] sets it anew, even if
    /// it is the same.
    pub async fn renew_forwarder(&self) {
        let hooks = self.clone();
        let renewal = tokio::task::spawn_blocking(move || hooks.dns.lock().in_place = false);
        // It only fails when the runtime is shutting down.
        let _ = renewal.await;
    }

    /// From now on the state machine leaves the system with the forwarder when it ends. For a process
    /// that is about to be replaced by another one, which has a forwarder too.
    ///
    /// Waits for a change that is being made.
    pub fn keep_forwarder(&self) {
        self.dns.lock().stays = true;
    }

    fn change_forwarder(&self, forwarder: Option<Forwarder>) -> Result<bool, ForwarderError> {
        if forwarder.as_ref().is_some_and(|new| !new.is_marked()) {
            return Err(ForwarderError::Unmarked);
        }
        // Held until the end, so that two changes don't mix.
        let mut dns = self.dns.lock();
        // Both, whatever happens to the first. Firewall before DNS, as upstream does it.
        let firewall = self.openings.set_forwarder(forwarder.clone());
        let system = dns.set_forwarder(forwarder);
        firewall.map_err(ForwarderError::Firewall)?;
        system.map_err(ForwarderError::Dns)?;
        Ok(dns.in_place)
    }
}

/// What the state machine does with system DNS.
pub(super) trait SetDns: Send {
    fn set(&mut self, interface: &str, config: ResolvedDnsConfig) -> Result<(), DnsError>;
    fn reset(&mut self) -> Result<(), DnsError>;
    fn reset_before_interface_removal(&mut self) -> Result<(), DnsError>;
    /// Take `server` out of the system's settings, after a reset that failed. Upstream's monitor
    /// tries that only once.
    fn remove(&mut self, server: IpAddr) -> Result<(), DnsError>;
}

impl SetDns for DnsMonitor {
    fn set(&mut self, interface: &str, config: ResolvedDnsConfig) -> Result<(), DnsError> {
        DnsMonitor::set(self, interface, config)
    }

    fn reset(&mut self) -> Result<(), DnsError> {
        DnsMonitor::reset(self)
    }

    fn reset_before_interface_removal(&mut self) -> Result<(), DnsError> {
        DnsMonitor::reset_before_interface_removal(self)
    }

    fn remove(&mut self, server: IpAddr) -> Result<(), DnsError> {
        talpid_dns::restore_after(server)
    }
}

/// System DNS, shared between the state machine and the private paths.
#[derive(Clone, Default)]
pub(super) struct SharedDns(Arc<Mutex<State>>);

struct State {
    /// Only while the state machine runs. Nobody else sets system DNS.
    monitor: Option<Box<dyn SetDns>>,
    forwarder: Option<Forwarder>,
    /// What the state of the tunnel asks for. `None`: the system's own servers.
    mullvads: Option<(String, ResolvedDnsConfig)>,
    /// Whether the system has what the fields above say.
    in_place: bool,
    /// The forwarder stays when the state machine ends.
    stays: bool,
    /// A forwarder's address that may still be there, because replacing it has failed.
    left: Option<IpAddr>,
}

impl Default for State {
    fn default() -> Self {
        State {
            monitor: None,
            forwarder: None,
            mullvads: None,
            in_place: true,
            stays: false,
            left: None,
        }
    }
}

impl SharedDns {
    /// Mullvad's DNS must not fail because a user of the hook panicked.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn set_forwarder(&mut self, forwarder: Option<Forwarder>) -> Result<(), DnsError> {
        if self.forwarder == forwarder {
            return self.settle();
        }
        let old = std::mem::replace(&mut self.forwarder, forwarder);
        self.in_place = false;
        let result = self.settle();
        if result.is_err() {
            self.left = self.left.or(old.map(|old| old.address));
        }
        result
    }

    /// To be called before anything else is set.
    fn remove_left(&mut self) -> Result<(), DnsError> {
        if let (Some(server), Some(monitor)) = (self.left, self.monitor.as_mut()) {
            monitor.remove(server)?;
            self.left = None;
        }
        Ok(())
    }

    /// Asked again and again, a forwarder stays where it is. Setting it anew would leave the
    /// system with its own servers for a moment.
    fn settle(&mut self) -> Result<(), DnsError> {
        self.remove_left()?;
        let Some(monitor) = self.monitor.as_mut().filter(|_| !self.in_place) else {
            return Ok(());
        };
        let result = match (&self.forwarder, &self.mullvads) {
            (Some(forwarder), _) => monitor.set(&forwarder.interface, forwarder.dns_config()),
            (None, Some((interface, config))) => monitor.set(interface, config.clone()),
            (None, None) => monitor.reset(),
        };
        self.in_place = result.is_ok();
        result
    }
}

/// Takes the place of upstream's [`DnsMonitor`] in the state machine. Restores system DNS when it
/// is dropped with a forwarder in use.
pub(crate) struct SystemDns(SharedDns);

impl SystemDns {
    pub(super) fn new(shared: SharedDns, monitor: impl SetDns + 'static) -> Self {
        shared.lock().monitor = Some(Box::new(monitor));
        SystemDns(shared)
    }

    /// Use a forwarder that was there before the state machine. Blocks.
    pub(crate) fn start(&mut self) {
        if let Err(error) = self.0.lock().settle() {
            let message = "Failed to use the DNS forwarder";
            log::error!("{}", error.display_chain_with_msg(message));
        }
    }

    pub(crate) fn set(
        &mut self,
        interface: &str,
        config: ResolvedDnsConfig,
    ) -> Result<(), DnsError> {
        let mullvads = Some((interface.to_owned(), config.clone()));
        self.change(mullvads, |monitor| monitor.set(interface, config))
    }

    pub(crate) fn reset(&mut self) -> Result<(), DnsError> {
        self.change(None, |monitor| monitor.reset())
    }

    pub(crate) fn reset_before_interface_removal(&mut self) -> Result<(), DnsError> {
        self.change(None, |monitor| monitor.reset_before_interface_removal())
    }

    /// Without a forwarder, exactly the one call that upstream makes.
    fn change(
        &mut self,
        mullvads: Option<(String, ResolvedDnsConfig)>,
        upstream: impl FnOnce(&mut dyn SetDns) -> Result<(), DnsError>,
    ) -> Result<(), DnsError> {
        let mut state = self.0.lock();
        state.mullvads = mullvads;
        if state.forwarder.is_some() {
            return state.settle();
        }
        if let Err(error) = state.remove_left() {
            state.in_place = false;
            return Err(error);
        }
        let Some(monitor) = state.monitor.as_mut() else {
            return Ok(());
        };
        let result = upstream(monitor.as_mut());
        state.in_place = result.is_ok();
        result
    }
}

impl Drop for SystemDns {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        let mut result = state.remove_left();
        let monitor = state.monitor.take();
        if let (Some(_), Some(mut monitor), false) = (&state.forwarder, monitor, state.stays) {
            result = result.and(monitor.reset());
        }
        if let Err(error) = result {
            let message = "Failed to restore system DNS";
            log::error!("{}", error.display_chain_with_msg(message));
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use std::net::Ipv4Addr;

    const TUNNEL: &str = "krtek-mullvad";
    const GATEWAY: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 64, 0, 1));
    const CUSTOM: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 53));

    #[derive(Clone, Debug, PartialEq)]
    enum Call {
        Set(String, ResolvedDnsConfig),
        Reset,
        ResetBeforeRemoval,
        Remove(IpAddr),
    }

    /// Writes down what it is asked, and fails while `broken`.
    #[derive(Clone, Default)]
    struct Recorder {
        calls: Arc<Mutex<Vec<Call>>>,
        broken: Arc<Mutex<bool>>,
    }

    impl Recorder {
        fn record(&self, call: Call) -> Result<(), DnsError> {
            self.calls.lock().unwrap().push(call);
            match *self.broken.lock().unwrap() {
                true => Err(DnsError::NoDnsMonitor),
                false => Ok(()),
            }
        }

        fn take(&self) -> Vec<Call> {
            std::mem::take(&mut *self.calls.lock().unwrap())
        }
    }

    impl SetDns for Recorder {
        fn set(&mut self, interface: &str, config: ResolvedDnsConfig) -> Result<(), DnsError> {
            self.record(Call::Set(interface.to_owned(), config))
        }

        fn reset(&mut self) -> Result<(), DnsError> {
            self.record(Call::Reset)
        }

        fn reset_before_interface_removal(&mut self) -> Result<(), DnsError> {
            self.record(Call::ResetBeforeRemoval)
        }

        fn remove(&mut self, server: IpAddr) -> Result<(), DnsError> {
            self.record(Call::Remove(server))
        }
    }

    fn forwarder() -> Forwarder {
        Forwarder {
            interface: "krtek-dns".to_owned(),
            address: [127, 0, 10, 53].into(),
            names: ClaimedNames {
                listed: vec!["home.example".to_owned()],
                all: true,
            },
            marks: vec![0x6b74, 0x6b73],
            connection_mark: 0x6b74,
        }
    }

    fn config(server: IpAddr) -> ResolvedDnsConfig {
        DnsConfig::default().resolve(&[server])
    }

    fn mullvads(server: IpAddr) -> Call {
        Call::Set(TUNNEL.to_owned(), config(server))
    }

    fn forwarders() -> Call {
        set_for(&forwarder())
    }

    fn set_for(forwarder: &Forwarder) -> Call {
        let config = config(forwarder.address).claiming(forwarder.names.clone());
        Call::Set("krtek-dns".to_owned(), config)
    }

    fn system_dns(hooks: &Hooks) -> (SystemDns, Recorder) {
        let recorder = Recorder::default();
        let mut dns = SystemDns::new(hooks.dns.clone(), recorder.clone());
        dns.start();
        (dns, recorder)
    }

    /// Everything the states of the tunnel do with DNS: connect, change servers, lose the tunnel,
    /// connect again, end in an error, and stop.
    fn all_states(dns: &mut dyn SetDns) -> Vec<bool> {
        let results = [
            dns.reset(),
            dns.set(TUNNEL, config(GATEWAY)),
            dns.set(TUNNEL, config(CUSTOM)),
            dns.reset_before_interface_removal(),
            dns.set(TUNNEL, config(GATEWAY)),
            dns.reset_before_interface_removal(),
            dns.reset(),
            dns.reset(),
        ];
        results.map(|result| result.is_ok()).into()
    }

    impl SetDns for SystemDns {
        fn set(&mut self, interface: &str, config: ResolvedDnsConfig) -> Result<(), DnsError> {
            SystemDns::set(self, interface, config)
        }

        fn reset(&mut self) -> Result<(), DnsError> {
            SystemDns::reset(self)
        }

        fn reset_before_interface_removal(&mut self) -> Result<(), DnsError> {
            SystemDns::reset_before_interface_removal(self)
        }

        fn remove(&mut self, _: IpAddr) -> Result<(), DnsError> {
            unreachable!("upstream does not know it")
        }
    }

    /// The states themselves are upstream's code. This is all that stands between them and
    /// upstream's monitor.
    #[test]
    fn without_a_forwarder_the_monitor_is_asked_exactly_what_upstream_asks() {
        for broken in [false, true] {
            let mut upstream = Recorder::default();
            *upstream.broken.lock().unwrap() = broken;
            let expected = all_states(&mut upstream);

            let (mut dns, hooked) = system_dns(&Hooks::default());
            *hooked.broken.lock().unwrap() = broken;
            assert_eq!(all_states(&mut dns), expected);
            drop(dns);
            assert_eq!(hooked.take(), upstream.take());
        }
    }

    #[test]
    fn the_forwarder_stays_in_every_state_and_is_set_once() {
        let hooks = Hooks::default();
        let (mut dns, recorder) = system_dns(&hooks);
        hooks.change_forwarder(Some(forwarder())).unwrap();
        hooks.change_forwarder(Some(forwarder())).unwrap();
        assert!(all_states(&mut dns).iter().all(|ok| *ok));
        assert_eq!(recorder.take(), [forwarders()]);
    }

    /// The old names count until the new ones do.
    #[test]
    fn other_names_replace_the_old_ones_without_a_reset() {
        let hooks = Hooks::default();
        let (_dns, recorder) = system_dns(&hooks);
        hooks.change_forwarder(Some(forwarder())).unwrap();
        let mut changed = forwarder();
        changed.names.listed.push("nas.example".to_owned());
        hooks.change_forwarder(Some(changed.clone())).unwrap();
        assert_eq!(recorder.take(), [forwarders(), set_for(&changed)]);
    }

    #[test]
    fn a_forwarder_that_was_there_first_is_used_from_the_start() {
        let hooks = Hooks::default();
        let is_in_place = || hooks.change_forwarder(Some(forwarder())).unwrap();
        assert!(!is_in_place() && !is_in_place());
        let (_dns, recorder) = system_dns(&hooks);
        assert!(is_in_place());
        assert_eq!(recorder.take(), [forwarders()]);
    }

    #[test]
    fn without_the_forwarder_the_system_gets_what_the_state_asked_for() {
        let hooks = Hooks::default();
        let (mut dns, recorder) = system_dns(&hooks);
        hooks.change_forwarder(Some(forwarder())).unwrap();
        dns.set(TUNNEL, config(CUSTOM)).unwrap();
        hooks.change_forwarder(None).unwrap();
        assert_eq!(recorder.take(), [forwarders(), mullvads(CUSTOM)]);

        hooks.change_forwarder(Some(forwarder())).unwrap();
        dns.reset_before_interface_removal().unwrap();
        hooks.change_forwarder(None).unwrap();
        assert_eq!(recorder.take(), [forwarders(), Call::Reset]);
    }

    #[test]
    fn what_failed_is_tried_again() {
        let hooks = Hooks::default();
        let (mut dns, recorder) = system_dns(&hooks);
        *recorder.broken.lock().unwrap() = true;
        let failed = hooks.change_forwarder(Some(forwarder()));
        assert!(matches!(failed, Err(ForwarderError::Dns(_))));
        // Connecting without it would send listed names to Mullvad's servers.
        assert!(dns.set(TUNNEL, config(GATEWAY)).is_err());
        *recorder.broken.lock().unwrap() = false;
        dns.set(TUNNEL, config(GATEWAY)).unwrap();
        dns.set(TUNNEL, config(GATEWAY)).unwrap();
        assert_eq!(recorder.take(), [forwarders(), forwarders(), forwarders()]);
    }

    /// Upstream's monitor forgets what it has to restore, also when that fails. Asked again, it
    /// would say that all is well.
    #[test]
    fn a_forwarder_that_could_not_be_removed_is_removed_another_way() {
        let remove = Call::Remove(forwarder().address);
        let failed = || {
            let hooks = Hooks::default();
            let (dns, recorder) = system_dns(&hooks);
            hooks.change_forwarder(Some(forwarder())).unwrap();
            *recorder.broken.lock().unwrap() = true;
            assert!(hooks.change_forwarder(None).is_err());
            assert_eq!(recorder.take(), [forwarders(), Call::Reset]);
            assert!(hooks.change_forwarder(None).is_err());
            assert_eq!(recorder.take(), std::slice::from_ref(&remove));
            *recorder.broken.lock().unwrap() = false;
            (hooks, dns, recorder)
        };
        let (hooks, _dns, recorder) = failed();
        hooks.change_forwarder(None).unwrap();
        hooks.change_forwarder(None).unwrap();
        assert_eq!(recorder.take(), [remove.clone(), Call::Reset]);

        // The state machine may be faster.
        let (_hooks, mut dns, recorder) = failed();
        dns.set(TUNNEL, config(GATEWAY)).unwrap();
        dns.reset().unwrap();
        let calls = [remove.clone(), mullvads(GATEWAY), Call::Reset];
        assert_eq!(recorder.take(), calls);

        // Or end.
        let (_hooks, dns, recorder) = failed();
        drop(dns);
        assert_eq!(recorder.take(), std::slice::from_ref(&remove));
    }

    #[test]
    fn system_dns_is_restored_when_the_state_machine_ends() {
        let hooks = Hooks::default();
        let (dns, recorder) = system_dns(&hooks);
        hooks.change_forwarder(Some(forwarder())).unwrap();
        drop(dns);
        assert_eq!(recorder.take(), [forwarders(), Call::Reset]);
        // From here on nobody owns system DNS.
        hooks.change_forwarder(None).unwrap();
        hooks.change_forwarder(Some(forwarder())).unwrap();
        assert_eq!(recorder.take(), []);
    }

    #[test]
    fn a_forwarder_that_is_to_stay_is_not_taken_away_at_the_end() {
        let hooks = Hooks::default();
        let (dns, recorder) = system_dns(&hooks);
        hooks.change_forwarder(Some(forwarder())).unwrap();
        hooks.keep_forwarder();
        drop(dns);
        assert_eq!(recorder.take(), [forwarders()]);
        // Turned off at the last moment.
        let (dns, recorder) = system_dns(&hooks);
        hooks.change_forwarder(None).unwrap();
        drop(dns);
        assert_eq!(recorder.take().last(), Some(&Call::Reset));
    }

    #[tokio::test]
    async fn a_forwarder_that_the_system_has_forgotten_is_set_again() {
        let hooks = Hooks::default();
        let (_dns, recorder) = system_dns(&hooks);
        for _ in 0..2 {
            hooks.renew_forwarder().await;
            assert!(hooks.set_forwarder(Some(forwarder())).await.unwrap());
        }
        assert_eq!(recorder.take(), [forwarders(), forwarders()]);
    }

    #[test]
    fn a_forwarder_without_marks_changes_nothing() {
        let hooks = Hooks::default();
        let (_dns, recorder) = system_dns(&hooks);
        let unmarked = [
            Forwarder {
                marks: vec![0x6b74, 0],
                ..forwarder()
            },
            Forwarder {
                connection_mark: 0,
                ..forwarder()
            },
        ];
        for forwarder in unmarked {
            let refused = hooks.change_forwarder(Some(forwarder));
            assert!(matches!(refused, Err(ForwarderError::Unmarked)));
        }
        assert_eq!(recorder.take(), []);
    }
}
