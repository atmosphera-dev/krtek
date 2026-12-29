//! Keeps the log readable while the same thing fails every few seconds.
//!
//! While nothing can be blocked, Krtek tries again every five seconds, however long it lasts. Each
//! try has the same dozen lines, most of them from code that is not only used for that.

use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};
use tracing::{
    Event, Subscriber,
    field::{Field, Visit},
};
use tracing_subscriber::layer::{Context, Layer};

const REMINDER: Duration = Duration::from_secs(10 * 60);

/// Everything that a try goes through, and what comes after it.
const PARTS: [&str; 5] = [
    "mullvad_daemon",
    "mullvad_daemon::lockdown",
    "talpid_core::firewall",
    "talpid_core::tunnel_state_machine",
    "talpid_dns",
];

/// For the log of this process, which there is only one of.
pub(super) static REPEATS: LazyLock<Repeats> = LazyLock::new(Repeats::default);

/// Whether the lines of a try are written only once and then every ten minutes.
pub fn leave_out_repeats(leave_out: bool) {
    if let Some(count) = REPEATS.leave_out(leave_out) {
        log::info!("Left out {count} repeated lines while blocking failed");
    }
}

#[derive(Clone, Default)]
pub(super) struct Repeats(Arc<Mutex<Option<Written>>>);

/// The lines so far, and how often one was left out.
#[derive(Default)]
struct Written {
    lines: HashMap<String, Instant>,
    left_out: usize,
}

impl Repeats {
    fn lock(&self) -> MutexGuard<'_, Option<Written>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many lines are missing in the log, when this ends.
    fn leave_out(&self, leave_out: bool) -> Option<usize> {
        let mut written = self.lock();
        if leave_out {
            written.get_or_insert_default();
            return None;
        }
        written
            .take()
            .map(|written| written.left_out)
            .filter(|count| *count > 0)
    }
}

impl Written {
    fn may_write(&mut self, line: String, now: Instant) -> bool {
        let last = self.lines.get(&line);
        if last.is_some_and(|last| now.duration_since(*last) < REMINDER) {
            self.left_out += 1;
            return false;
        }
        self.lines.insert(line, now);
        true
    }
}

impl<S: Subscriber> Layer<S> for Repeats {
    fn event_enabled(&self, event: &Event<'_>, _: Context<'_, S>) -> bool {
        if self.lock().is_none() {
            return true;
        }
        // Outside of the lock, since this runs code of whoever wrote the line.
        let Some(line) = Line::read(event).of_a_try() else {
            return true;
        };
        self.lock()
            .as_mut()
            .is_none_or(|written| written.may_write(line, Instant::now()))
    }
}

/// Lines of the `log` crate have their target in a field.
struct Line {
    target: String,
    message: String,
}

impl Line {
    fn read(event: &Event<'_>) -> Self {
        let mut line = Self {
            target: event.metadata().target().to_owned(),
            message: String::new(),
        };
        event.record(&mut line);
        line
    }

    /// The line without what differs from one try to the next, such as the server and its port.
    fn of_a_try(self) -> Option<String> {
        let is_part = |part: &str| {
            let rest = self.target.strip_prefix(part);
            // The daemon's own modules do other things.
            rest.is_some_and(|rest| {
                rest.is_empty() || (rest.starts_with("::") && part != "mullvad_daemon")
            })
        };
        PARTS.into_iter().any(is_part).then(|| {
            self.message
                .split_whitespace()
                .filter(|word| !word.contains(char::is_numeric))
                .collect::<Vec<_>>()
                .join(" ")
        })
    }
}

impl Visit for Line {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "log.target" {
            value.clone_into(&mut self.target);
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            self.message = format!("{value:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use tracing_subscriber::layer::SubscriberExt;

    #[derive(Clone, Default)]
    struct Output(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Output {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Output {
        fn take(&self) -> Vec<String> {
            let bytes = std::mem::take(&mut *self.0.lock().unwrap());
            let text = String::from_utf8(bytes).unwrap();
            text.lines().map(str::to_owned).collect()
        }
    }

    #[test]
    fn a_try_that_repeats_is_written_once_and_everything_else_always() {
        let output = Output::default();
        let writer = output.clone();
        let format = tracing_subscriber::fmt::layer()
            .without_time()
            .with_level(false)
            .with_target(false)
            .with_ansi(false)
            .with_writer(move || writer.clone());
        let repeats = Repeats::default();
        let log = tracing_subscriber::registry()
            .with(repeats.clone())
            .with(format);
        tracing::subscriber::with_default(log, || {
            let try_with = |port: u16| {
                tracing::info!(target: "talpid_core::firewall", "Connecting to 10.0.0.1:{port}");
                tracing::error!(target: "mullvad_daemon", "FAILED TO BLOCK");
                tracing::error!(target: "mullvad_daemon::lockdown", "Refused");
                tracing::info!(target: "mullvad_daemon::settings", "Saved");
                tracing::info!(target: "talpid_wireguard", "Handshake");
            };
            let all = [
                "Connecting to 10.0.0.1:5",
                "FAILED TO BLOCK",
                "Refused",
                "Saved",
                "Handshake",
            ];
            // An ordinary failure has all its lines, however often.
            try_with(5);
            try_with(5);
            assert_eq!(output.take(), [all, all].concat());

            assert_eq!(repeats.leave_out(true), None);
            try_with(5);
            assert_eq!(output.take(), all);
            for port in 6..9 {
                try_with(port);
                // Said again after every failure.
                assert_eq!(repeats.leave_out(true), None);
                assert_eq!(output.take(), all[3..]);
            }
            tracing::error!(target: "mullvad_daemon", "FAILED TO BLOCK, but differently");
            assert_eq!(output.take(), ["FAILED TO BLOCK, but differently"]);

            assert_eq!(repeats.leave_out(false), Some(9));
            assert_eq!(repeats.leave_out(false), None);
            try_with(5);
            assert_eq!(output.take(), all);
        });
    }

    #[test]
    fn a_line_that_goes_on_repeating_comes_again_every_ten_minutes() {
        let start = Instant::now();
        let mut written = Written::default();
        let hour = 0..60 * 60 / 5;
        let count = hour
            .filter(|count| {
                written.may_write(
                    "FAILED TO BLOCK".into(),
                    start + Duration::from_secs(5) * *count,
                )
            })
            .count();
        assert_eq!(count, 6);
    }
}
