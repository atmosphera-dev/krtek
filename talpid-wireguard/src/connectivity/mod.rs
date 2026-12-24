mod check;
mod constants;
mod error;
#[cfg(test)]
mod mock;
mod monitor;
mod pinger;

#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
pub(crate) use check::CancelReceiver;
pub use check::{CancelToken, Check, establish_timeout};
pub use error::Error;
pub use monitor::Monitor;
#[cfg(all(test, any(target_os = "android", target_os = "linux")))]
pub(crate) use pinger::Pinger;
#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
pub(crate) use pinger::SmoltcpPinger;
