//! AmneziaWG datagram codec for a single WireGuard peer.

mod codec;
mod framing;
#[cfg(test)]
mod tests;

pub use codec::Codec;
