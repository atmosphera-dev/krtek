//! Writes Mullvad's table again when another program has changed or removed it. That is only possible
//! where the table can't belong to this process: before Linux 6.9.

use super::openings::SharedOpenings;
use krtek_netfilter::{REPAIR_PAUSE, Watcher};
use std::{io, time::Duration};
use tokio::time::{Instant, sleep_until};

impl SharedOpenings {
    /// Runs for as long as somebody waits for it. The status says if the table can't be written.
    pub fn keep(&self) -> io::Result<impl Future<Output = ()> + Send + use<>> {
        let changes = Watcher::new(&["krtek"])?;
        Ok(keep(self.clone(), changes))
    }
}

async fn keep(table: SharedOpenings, mut changes: Watcher) {
    let mut repairs = Repairs::default();
    // Nobody has told what happened before this one listened.
    let missed = Err(io::Error::from(io::ErrorKind::Interrupted));
    if is_foreign(&table, missed).await {
        repairs.is_news(Instant::now());
    }
    loop {
        tokio::select! {
            ports = changes.changed_from() => {
                if is_foreign(&table, ports).await && repairs.is_news(Instant::now()) {
                    log::warn!("Mullvad's firewall table was changed by another program");
                }
            }
            () = repairs.is_due() => {
                repairs.done(Instant::now());
                let table = table.clone();
                // Blocks for as long as the kernel needs.
                let repair = tokio::task::spawn_blocking(move || table.put_back());
                if let Ok(Err(error)) = repair.await {
                    log::error!("The firewall can't be put back: {error}");
                }
            }
        }
    }
}

/// Asks the kernel, and waits while the table is being written. In doubt it is written again.
async fn is_foreign(table: &SharedOpenings, ports: io::Result<Vec<u32>>) -> bool {
    let table = table.clone();
    let answer = tokio::task::spawn_blocking(move || table.is_foreign(&ports));
    answer.await.unwrap_or(true)
}

/// When the table is written again. One time is enough for many changes.
#[derive(Default)]
struct Repairs {
    next: Option<Instant>,
    last: Option<Instant>,
}

impl Repairs {
    /// Two programs can undo each other for ever. That is said again after a quiet time.
    const QUIET: Duration = Duration::from_secs(10);

    /// Plan one. Returns whether it is worth a line in the log.
    fn is_news(&mut self, now: Instant) -> bool {
        if self.next.is_some() {
            return false;
        }
        let earliest = self.last.map(|last| last + REPAIR_PAUSE);
        self.next = Some(earliest.map_or(now, |earliest| earliest.max(now)));
        self.last.is_none_or(|last| now - last >= Self::QUIET)
    }

    async fn is_due(&self) {
        match self.next {
            Some(next) => sleep_until(next).await,
            None => std::future::pending().await,
        }
    }

    fn done(&mut self, now: Instant) {
        self.next = None;
        self.last = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_programs_that_undo_each_other_do_not_fill_the_cpu_or_the_log() {
        let start = Instant::now();
        let at = |milliseconds| start + Duration::from_millis(milliseconds);
        let mut repairs = Repairs::default();
        assert!(repairs.is_news(at(0)));
        assert_eq!(repairs.next, Some(at(0)), "the first one at once");
        assert!(!repairs.is_news(at(1)));
        assert_eq!(repairs.next, Some(at(0)), "one for both");
        repairs.done(at(2));
        assert!(!repairs.is_news(at(3)));
        assert_eq!(repairs.next, Some(at(102)));
        repairs.done(at(102));
        assert!(!repairs.is_news(at(5000)));
        assert_eq!(repairs.next, Some(at(5000)));
        repairs.done(at(5000));
        assert!(repairs.is_news(at(15_000)));
    }
}
