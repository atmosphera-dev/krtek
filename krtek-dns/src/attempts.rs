//! How long to wait for a resolver, and when to ask the next one.

use crate::transport::ExchangeError;
use std::{future::Future, io, time::Duration};
use tokio::time::{Instant, sleep_until};

/// For each resolver of the system or of Mullvad.
pub const SYSTEM_DEADLINE: Duration = Duration::from_secs(5);

/// One upstream budget per captured Home DNS message, including any UDP-to-TCP
/// retry. Leave time for SERVFAIL to reach clients that wait only a few seconds.
pub struct HomeDeadline(Instant);

impl HomeDeadline {
    #[expect(clippy::new_without_default, reason = "it counts from now")]
    pub fn new() -> Self {
        Self(Instant::now() + Duration::from_secs(2))
    }

    pub fn instant(&self) -> Instant {
        self.0
    }

    /// How long the next one of so many servers may take, so that each of them can still answer.
    pub fn share(&self, servers: usize) -> Duration {
        let servers = u32::try_from(servers).unwrap_or(u32::MAX).max(1);
        self.0.saturating_duration_since(Instant::now()) / servers
    }

    pub async fn run<T>(
        &self,
        exchange: impl Future<Output = Result<T, ExchangeError>>,
    ) -> Result<T, ExchangeError> {
        let expired = || Err(io::Error::from(io::ErrorKind::TimedOut).into());
        if Instant::now() >= self.0 {
            return expired();
        }
        tokio::select! {
            biased;
            _ = sleep_until(self.0) => expired(),
            result = exchange => if Instant::now() < self.0 { result } else { expired() },
        }
    }
}

/// Whether the next resolver may be asked after this.
pub fn retryable(error: &ExchangeError) -> bool {
    match error {
        ExchangeError::Io(error) => retryable_io(error),
        ExchangeError::Transport(hickory_net::NetError::Io(error)) => retryable_io(error),
        ExchangeError::Closed | ExchangeError::Transport(hickory_net::NetError::Timeout) => true,
        _ => false,
    }
}

pub fn retryable_io(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::TimedOut
            | io::ErrorKind::ConnectionRefused
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::HostUnreachable
            | io::ErrorKind::NetworkUnreachable
            | io::ErrorKind::UnexpectedEof
    )
}

/// An answer (including a negative answer, SERVFAIL or TC) is terminal. A bad
/// reply or local admission failure is not evidence that a resolver timed out.
/// Keep one serial attempt in flight and test the pinned lane after every await.
pub async fn ordered_exchange<T, R, F: Future<Output = Result<R, ExchangeError>>>(
    candidates: impl IntoIterator<Item = T>,
    current: impl Fn() -> bool,
    mut exchange: impl FnMut(T) -> F,
) -> Result<Option<R>, ExchangeError> {
    for candidate in candidates {
        if !current() {
            return Err(ExchangeError::Closed);
        }
        let result = tokio::time::timeout(SYSTEM_DEADLINE, exchange(candidate)).await;
        if !current() {
            return Err(ExchangeError::Closed);
        }
        match result {
            Ok(Ok(reply)) => return Ok(Some(reply)),
            Ok(Err(error)) if !retryable(&error) => return Err(error),
            Ok(Err(_)) | Err(_) => {}
        }
    }
    if current() {
        Ok(None)
    } else {
        Err(ExchangeError::Closed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hickory_proto::op::ResponseCode;
    use std::{
        cell::RefCell,
        sync::atomic::{AtomicBool, Ordering},
    };

    #[tokio::test(start_paused = true)]
    async fn silent_servers_leave_the_last_one_its_share_of_the_time() {
        let deadline = HomeDeadline::new();
        let whole = deadline.share(1);
        assert_eq!(deadline.share(0), whole);
        for left in [4, 3, 2, 1] {
            let share = deadline.share(left);
            assert_eq!(share, whole / 4);
            tokio::time::sleep(share).await;
        }
        assert_eq!(deadline.share(1), Duration::ZERO);
    }

    #[tokio::test(start_paused = true)]
    async fn home_admission_managed_plain_query_tries_the_same_order_after_unreachable_and_deadline()
     {
        let attempts = RefCell::new(Vec::new());
        let result = ordered_exchange(
            [1, 2, 3],
            || true,
            |candidate| {
                let attempts = &attempts;
                async move {
                    attempts.borrow_mut().push(candidate);
                    match candidate {
                        1 => Err(io::Error::from(io::ErrorKind::NetworkUnreachable).into()),
                        2 => std::future::pending().await,
                        _ => Ok(ResponseCode::NXDomain),
                    }
                }
            },
        )
        .await
        .unwrap();
        assert_eq!(result, Some(ResponseCode::NXDomain));
        assert_eq!(attempts.into_inner(), [1, 2, 3]);
    }

    #[tokio::test]
    async fn home_admission_managed_plain_query_keeps_a_negative_reply_and_exhaustion_is_distinct()
    {
        let first = ordered_exchange(
            [1, 2],
            || true,
            |candidate| async move {
                assert_eq!(candidate, 1);
                Ok(ResponseCode::ServFail)
            },
        )
        .await
        .unwrap();
        assert_eq!(first, Some(ResponseCode::ServFail));

        let exhausted = ordered_exchange(
            [1, 2],
            || true,
            |_| async { Err::<(), _>(io::Error::from(io::ErrorKind::ConnectionRefused).into()) },
        )
        .await
        .unwrap();
        assert_eq!(exhausted, None);
    }

    #[tokio::test]
    async fn home_admission_managed_plain_query_does_not_retry_an_invalid_reply_or_a_retired_lane()
    {
        let current = AtomicBool::new(true);
        let result = ordered_exchange(
            [1, 2],
            || current.load(Ordering::Acquire),
            |candidate| {
                let current = &current;
                async move {
                    assert_eq!(candidate, 1);
                    current.store(false, Ordering::Release);
                    Err::<(), _>(io::Error::from(io::ErrorKind::ConnectionRefused).into())
                }
            },
        )
        .await;
        assert!(matches!(result, Err(ExchangeError::Closed)));
        let result = ordered_exchange(
            [1, 2],
            || true,
            |candidate| async move {
                assert_eq!(candidate, 1);
                Err::<(), _>(ExchangeError::Identity)
            },
        )
        .await;
        assert!(matches!(result, Err(ExchangeError::Identity)));
    }
}
