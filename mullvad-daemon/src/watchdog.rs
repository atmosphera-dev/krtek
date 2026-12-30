//! Tells systemd that this service still answers. If it doesn't, systemd kills it and starts it again,
//! with `WatchdogSec=` in the unit. What is blocked stays blocked meanwhile, as after a crash.
//!
//! The question takes the way of a change of the settings: to the daemon's main loop, and from there to
//! the tunnel state machine. So it is only answered if both of them work off what comes in. Whatever
//! they do takes as long as it needs, up to the limit.
//!
//! In a light sleep of the system the clock can go on, and to systemd that looks like a service that
//! hangs. So it doesn't watch from shortly before a sleep until shortly after it.

use futures::channel::{mpsc::UnboundedSender, oneshot};
use std::{
    env, io,
    os::{
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixDatagram},
    },
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};
use talpid_core::{mpsc::Sender, tunnel_state_machine::TunnelCommand};
use tokio::time::Instant;

/// Answered by both of them, each for itself.
pub struct AreYouThere {
    main_loop: oneshot::Sender<()>,
    state_machine: oneshot::Sender<()>,
}

impl AreYouThere {
    /// For the main loop. `allow_lan` is the value that the state machine has been told last: then it
    /// changes nothing and only confirms, in every state.
    pub fn answer_and_pass_on(
        self,
        state_machine: &UnboundedSender<TunnelCommand>,
        allow_lan: bool,
    ) {
        let _ = self.main_loop.send(());
        // Without a state machine there is no answer.
        let _ =
            state_machine.unbounded_send(TunnelCommand::AllowLan(allow_lan, self.state_machine));
    }
}

/// Does nothing if systemd doesn't ask for it.
pub fn start(daemon: impl Sender<AreYouThere> + Send + 'static) {
    let Some(systemd) = Systemd::from_environment() else {
        return;
    };
    let limit = systemd.limit;
    let systemd = Arc::new(systemd);
    let around_sleep = systemd.clone();
    talpid_dbus::logind::around_sleep(move |is_before| around_sleep.tell_around_sleep(is_before));
    let ask = move |question| daemon.send(question).is_ok();
    tokio::spawn(watch(limit, ask, move || systemd.tell()));
}

/// Ends when nobody is left who could answer.
async fn watch(limit: Duration, ask: impl Fn(AreYouThere) -> bool, tell: impl Fn()) {
    loop {
        let (main_loop, main_loops_answer) = oneshot::channel();
        let (state_machine, state_machines_answer) = oneshot::channel();
        let question = AreYouThere {
            main_loop,
            state_machine,
        };
        let asked = Instant::now();
        if !ask(question) || !has_answered("The daemon", main_loops_answer, limit / 2).await {
            return;
        }
        // What is left of the same time, so that it is in the log before systemd kills both.
        let left = (limit / 2).saturating_sub(asked.elapsed()).max(limit / 12);
        if !has_answered("The tunnel state machine", state_machines_answer, left).await {
            return;
        }
        tell();
        tokio::time::sleep(limit / ROUNDS).await;
    }
}

/// Waits for as long as it takes. The log says who it was, before systemd kills both.
async fn has_answered(who: &str, mut answer: oneshot::Receiver<()>, patience: Duration) -> bool {
    if let Ok(answer) = tokio::time::timeout(patience, &mut answer).await {
        return answer.is_ok();
    }
    log::error!(
        "{who} has not answered for {} seconds. If that goes on, systemd starts the service again",
        patience.as_secs()
    );
    answer.await.is_ok()
}

/// How often systemd is told within the limit.
const ROUNDS: u32 = 6;

struct Systemd {
    socket: UnixDatagram,
    /// Without a word for that long, it kills the service.
    limit: Duration,
    /// For so many rounds more, the system is about to sleep. None pass while it does. If nobody tells
    /// that it is awake again, it is after these.
    before_sleep: AtomicU32,
}

impl Systemd {
    fn from_environment() -> Option<Self> {
        let limit = limit(
            env::var("WATCHDOG_USEC").ok()?,
            env::var("WATCHDOG_PID").ok(),
            std::process::id(),
        )?;
        let systemd = Self::at(&env::var("NOTIFY_SOCKET").ok()?, limit);
        systemd
            .inspect_err(|error| {
                log::error!("systemd can't be told that the service works: {error}")
            })
            .ok()
    }

    /// `address` is a path, or a name after `@`.
    fn at(address: &str, limit: Duration) -> io::Result<Self> {
        let address = match address.strip_prefix('@') {
            Some(name) => SocketAddr::from_abstract_name(name)?,
            None => SocketAddr::from_pathname(address)?,
        };
        let socket = UnixDatagram::unbound()?;
        socket.connect_addr(&address)?;
        socket.set_nonblocking(true)?;
        Ok(Systemd {
            socket,
            limit,
            before_sleep: AtomicU32::new(0),
        })
    }

    /// That the service works.
    fn tell(&self) {
        let one_less = |rounds: u32| rounds.checked_sub(1);
        let (set, fetch) = (Ordering::SeqCst, Ordering::SeqCst);
        match self.before_sleep.fetch_update(set, fetch, one_less) {
            Ok(_) => self.say("WATCHDOG=1"),
            // Each time, in case that was lost once.
            Err(_) => self.say_with_limit(self.limit.as_micros()),
        }
    }

    fn tell_around_sleep(&self, is_before: bool) {
        let (rounds, limit) = match is_before {
            // Without a limit it doesn't watch.
            true => (ROUNDS, u64::MAX.into()),
            false => (0, self.limit.as_micros()),
        };
        self.before_sleep.store(rounds, Ordering::SeqCst);
        self.say_with_limit(limit);
    }

    /// The first part counts before the second one, so the time starts again.
    fn say_with_limit(&self, microseconds: u128) {
        self.say(&format!("WATCHDOG=1\nWATCHDOG_USEC={microseconds}"));
    }

    fn say(&self, message: &str) {
        if let Err(error) = self.socket.send(message.as_bytes()) {
            log::warn!("systemd was not told that the service works: {error}");
        }
    }
}

/// `None` if it is not meant for this process.
fn limit(microseconds: String, process: Option<String>, own: u32) -> Option<Duration> {
    let is_other = process.is_some_and(|process| process.parse() != Ok(own));
    let limit = microseconds.parse().ok().filter(|limit| *limit > 0);
    limit.filter(|_| !is_other).map(Duration::from_micros)
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::{StreamExt, channel::mpsc};
    use std::{cell::Cell, rc::Rc};

    const LIMIT: Duration = Duration::from_secs(60);
    const WATCHES: &str = "WATCHDOG=1\nWATCHDOG_USEC=60000000";
    const DOES_NOT_WATCH: &str = "WATCHDOG=1\nWATCHDOG_USEC=18446744073709551615";

    fn heard(socket: &UnixDatagram) -> String {
        let mut heard = [0; 64];
        let length = socket.recv(&mut heard).unwrap();
        String::from_utf8(heard[..length].to_vec()).unwrap()
    }

    /// How often systemd is told within ten minutes, when `daemon` gets the questions.
    async fn told_in_ten_minutes(daemon: impl Fn(AreYouThere) -> bool) -> u32 {
        let told = Rc::new(Cell::new(0));
        let tell = || told.set(told.get() + 1);
        let _ = tokio::time::timeout(10 * LIMIT, watch(LIMIT, daemon, tell)).await;
        told.get()
    }

    #[tokio::test(start_paused = true)]
    async fn systemd_is_only_told_while_both_answer() {
        let both = |question: AreYouThere| {
            question.main_loop.send(()).is_ok() && question.state_machine.send(()).is_ok()
        };
        assert!(told_in_ten_minutes(both).await >= 59);

        let kept = std::cell::RefCell::new(vec![]);
        let nobody = |question| {
            kept.borrow_mut().push(question);
            true
        };
        assert_eq!(told_in_ten_minutes(nobody).await, 0);
        // It is not asked again and again.
        assert_eq!(kept.borrow().len(), 1);

        let waiting = std::cell::RefCell::new(vec![]);
        let only_the_main_loop = |question: AreYouThere| {
            waiting.borrow_mut().push(question.state_machine);
            question.main_loop.send(()).is_ok()
        };
        assert_eq!(told_in_ten_minutes(only_the_main_loop).await, 0);
        assert_eq!(told_in_ten_minutes(|_| false).await, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn long_work_is_no_reason_to_give_up() {
        let slow = |question: AreYouThere| {
            tokio::spawn(async move {
                tokio::time::sleep(LIMIT * 2 / 3).await;
                let _ = question.main_loop.send(());
                let _ = question.state_machine.send(());
            });
            true
        };
        // Each 40 seconds of work and 10 of pause.
        assert_eq!(told_in_ten_minutes(slow).await, 12);
    }

    #[test]
    fn the_state_machine_gets_the_value_it_has() {
        for value in [true, false] {
            let (commands, mut received) = mpsc::unbounded();
            let (main_loop, mut main_loops_answer) = oneshot::channel();
            let (state_machine, mut state_machines_answer) = oneshot::channel();
            let question = AreYouThere {
                main_loop,
                state_machine,
            };
            question.answer_and_pass_on(&commands, value);
            assert_eq!(main_loops_answer.try_recv(), Ok(Some(())));
            assert_eq!(state_machines_answer.try_recv(), Ok(None));
            let command = futures::executor::block_on(received.next());
            let Some(TunnelCommand::AllowLan(allow_lan, answer)) = command else {
                panic!("another command");
            };
            assert_eq!(allow_lan, value);
            answer.send(()).unwrap();
            assert_eq!(state_machines_answer.try_recv(), Ok(Some(())));
        }
    }

    #[test]
    fn systemd_hears_it_at_both_kinds_of_address() {
        let path = env::temp_dir().join(format!("watchdog-{}", std::process::id()));
        let at_path = UnixDatagram::bind(&path).unwrap();
        let name = format!("krtek-watchdog-{}", std::process::id());
        let named = SocketAddr::from_abstract_name(&name).unwrap();
        let at_name = UnixDatagram::bind_addr(&named).unwrap();
        for (address, socket) in [
            (path.to_str().unwrap(), at_path),
            (&format!("@{name}"), at_name),
        ] {
            Systemd::at(address, LIMIT).unwrap().tell();
            assert_eq!(heard(&socket), WATCHES);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn systemd_does_not_watch_during_a_sleep() {
        let name = format!("krtek-watchdog-sleep-{}", std::process::id());
        let socket = UnixDatagram::bind_addr(&SocketAddr::from_abstract_name(&name).unwrap());
        let socket = socket.unwrap();
        let systemd = Systemd::at(&format!("@{name}"), LIMIT).unwrap();
        let said = |tell: &dyn Fn()| {
            tell();
            heard(&socket)
        };
        assert_eq!(said(&|| systemd.tell()), WATCHES);
        assert_eq!(said(&|| systemd.tell_around_sleep(true)), DOES_NOT_WATCH);
        // The system can take a while until it sleeps.
        assert_eq!(said(&|| systemd.tell()), "WATCHDOG=1");
        assert_eq!(said(&|| systemd.tell_around_sleep(false)), WATCHES);
        assert_eq!(said(&|| systemd.tell()), WATCHES);

        // Nobody tells that it is awake again.
        assert_eq!(said(&|| systemd.tell_around_sleep(true)), DOES_NOT_WATCH);
        for _ in 0..ROUNDS {
            assert_eq!(said(&|| systemd.tell()), "WATCHDOG=1");
        }
        assert_eq!(said(&|| systemd.tell()), WATCHES);
    }

    #[test]
    fn a_limit_for_another_process_does_not_count() {
        let limit = |time: &str, process: Option<&str>| {
            super::limit(time.to_owned(), process.map(str::to_owned), 7)
        };
        assert_eq!(limit("60000000", Some("7")), Some(LIMIT));
        assert_eq!(limit("60000000", None), Some(LIMIT));
        assert_eq!(limit("60000000", Some("8")), None);
        assert_eq!(limit("0", None), None);
        assert_eq!(limit("soon", None), None);
    }
}
