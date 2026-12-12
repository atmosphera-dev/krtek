use super::{Header, ParseContext};
use std::net::IpAddr;
use talpid_types::relay_flow::{
    BUFFER_OVERHEAD, RelayAttempt, RelayBuffer, RelayBufferAllocator, RelayFlowError, RelaySink,
    RelayTargetId,
};

/// Build app-facing feedback from the original, untranslated Home ingress.
/// The caller must never forward an oversized packet, even if it cannot be quoted.
pub fn home_tunnel_mtu_feedback(
    bytes: &[u8],
    attempt: &RelayAttempt,
    sink: &RelaySink,
    buffers: &dyn RelayBufferAllocator,
) -> Result<Option<RelayBuffer>, RelayFlowError> {
    if attempt.target() != RelayTargetId::HOME || bytes.len() <= usize::from(attempt.mtu()) {
        return Ok(None);
    }
    let header = Header::base(bytes)
        .and_then(|header| header.locate(bytes, ParseContext::Received))
        .map_err(|_| RelayFlowError::Invalid)?;
    if header.declared > bytes.len()
        || !sink.identity().sources.contains(header.source)
        || !attempt.identity().sources.contains(header.source)
        || if header.ipv4 {
            attempt.sources().ipv4.is_none()
        } else {
            attempt.sources().ipv6.is_none()
        }
    {
        return Ok(None);
    }
    let (ip_len, limit, source, destination) = match (header.source, header.destination) {
        (IpAddr::V4(app), IpAddr::V4(remote)) => {
            // RFC 1812: no errors for non-initial fragments, broadcasts or multicast.
            if header.non_initial
                || app.is_unspecified()
                || app.is_multicast()
                || app.is_broadcast()
                || remote.is_unspecified()
                || remote.is_multicast()
                || remote.is_broadcast()
            {
                return Ok(None);
            }
            (20, 576, remote.into(), app.into())
        }
        (IpAddr::V6(app), IpAddr::V6(remote)) => {
            if app.is_unspecified() || app.is_multicast() || remote.is_unspecified() {
                return Ok(None);
            }
            // Packet Too Big is allowed for IPv6 multicast, but its source must
            // be unicast. Use the app-facing interface address in that case.
            (
                40,
                1280,
                if remote.is_multicast() { app } else { remote }.into(),
                app.into(),
            )
        }
        _ => return Err(RelayFlowError::Invalid),
    };
    // Never answer an ICMP error with another. A non-initial IPv6 fragment
    // might not contain the ICMP type, or might hide it behind another header.
    let upper_layer = bytes[..header.declared].get(header.transport).copied();
    if match (header.ipv4, header.protocol) {
        (true, 1) => upper_layer.is_none_or(|kind| matches!(kind, 3 | 4 | 5 | 11 | 12)),
        (false, 58) => header.non_initial || upper_layer.is_none_or(|kind| kind < 128),
        (false, 0 | 43 | 44 | 60) => header.non_initial,
        _ => false,
    } {
        return Ok(None);
    }

    let quote_at = ip_len + 8;
    let quote_len = limit
        .min(usize::from(sink.identity().mtu))
        .saturating_sub(quote_at)
        .min(header.declared);
    let minimum_quote = if header.ipv4 {
        (header.transport + 8).min(header.declared)
    } else {
        40
    };
    if quote_len < minimum_quote {
        return Ok(None);
    }
    let len = quote_at + quote_len;
    let reservation = buffers.try_reserve(len + BUFFER_OVERHEAD)?;
    let mut reply = vec![0; len];
    reply[quote_at..].copy_from_slice(&bytes[..quote_len]);
    match (source, destination) {
        (IpAddr::V4(source), IpAddr::V4(destination)) => {
            reply[0] = 0x45;
            reply[2..4].copy_from_slice(&(len as u16).to_be_bytes());
            reply[8..10].copy_from_slice(&[64, 1]);
            reply[12..16].copy_from_slice(&source.octets());
            reply[16..20].copy_from_slice(&destination.octets());
            reply[20..22].copy_from_slice(&[3, 4]);
            reply[26..28].copy_from_slice(&attempt.mtu().to_be_bytes());
            let ip = checksum(&[&reply[..20]]);
            let icmp = checksum(&[&reply[20..]]);
            reply[10..12].copy_from_slice(&ip);
            reply[22..24].copy_from_slice(&icmp);
        }
        (IpAddr::V6(source), IpAddr::V6(destination)) => {
            let payload = len - 40;
            reply[0] = 0x60;
            reply[4..6].copy_from_slice(&(payload as u16).to_be_bytes());
            reply[6..8].copy_from_slice(&[58, 64]);
            reply[8..24].copy_from_slice(&source.octets());
            reply[24..40].copy_from_slice(&destination.octets());
            reply[40] = 2;
            reply[44..48].copy_from_slice(&u32::from(attempt.mtu()).to_be_bytes());
            let icmp = checksum(&[
                &reply[8..40],
                &(payload as u32).to_be_bytes(),
                &[0, 0, 0, 58],
                &reply[40..],
            ]);
            reply[42..44].copy_from_slice(&icmp);
        }
        _ => unreachable!("matching IP families"),
    }
    RelayBuffer::from_reservation(reply, reservation).map(Some)
}

// Each part except the last is word-aligned (the IPv6 pseudo-header fields).
fn checksum(parts: &[&[u8]]) -> [u8; 2] {
    let mut sum = 0u32;
    for part in parts {
        for word in part.chunks(2) {
            sum += u32::from(u16::from_be_bytes([
                word[0],
                word.get(1).copied().unwrap_or(0),
            ]));
        }
    }
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    (!(sum as u16)).to_be_bytes()
}

#[cfg(test)]
mod tests;
