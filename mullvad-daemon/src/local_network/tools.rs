//! Ping and DNS check on Android. What every system says about a route is in [`crate::tools`].

#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
mod physical;
