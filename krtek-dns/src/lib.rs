//! What split DNS does with DNS messages on every system: decode them, exchange them with one
//! resolver, check the reply, and answer when there is none.
//!
//! It opens no socket and chooses no resolver. The caller brings both, so that a query can't take
//! another way than the one it was given.

pub mod attempts;
pub mod response;
pub mod transport;

#[cfg(test)]
#[path = "../../test/scripts/split_dns_fixture.rs"]
mod fixture;
