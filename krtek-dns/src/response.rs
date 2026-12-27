//! Local DNS error responses, never applied to upstream reply bytes, and replies that are too
//! long for the client.
use crate::transport::ExchangeError;
use hickory_proto::{
    op::{DnsResponse, Edns, Message, Metadata, OpCode, ResponseCode},
    serialize::binary::{BinEncodable, BinEncoder},
};

// Advertise a local receive size that fits the IPv6 minimum MTU without
// fragmentation. This is not a limit on forwarded queries or replies.
const EDNS_UDP_PAYLOAD: u16 = 1280 - 40 - 8;

pub fn failure(request: &Message, code: ResponseCode) -> Result<Vec<u8>, ExchangeError> {
    let mut reply = Message::response(request.metadata.id, request.metadata.op_code);
    reply.metadata = Metadata::response_from_request(&request.metadata);
    reply.metadata.response_code = match request.queries.as_slice() {
        [question] => {
            reply.add_query(question.clone());
            code
        }
        // RFC 9619: a standard query with QDCOUNT > 1 gets FORMERR with
        // no questions, regardless of why this path generated an error.
        [_, _, ..] if request.metadata.op_code == OpCode::Query => ResponseCode::FormErr,
        _ => code,
    };
    if let Some(request_edns) = request.edns.as_ref().filter(|edns| edns.version() == 0) {
        let mut edns = Edns::new();
        edns.set_max_payload(EDNS_UDP_PAYLOAD)
            .set_dnssec_ok(request_edns.flags().dnssec_ok);
        reply.set_edns(edns);
    }
    reply.to_vec().map_err(|_| ExchangeError::Malformed)
}

/// The response in at most `limit` bytes. One that does not fit asks the client to try again over
/// TCP.
pub fn fit(response: DnsResponse, limit: u16) -> Result<Vec<u8>, ExchangeError> {
    if response.as_buffer().len() <= usize::from(limit) {
        // Preserve compression, unknown data, TTLs and Home's negative/error
        // responses exactly when the complete wire response fits.
        return Ok(response.as_buffer().to_vec());
    }
    // Hickory rolls back incomplete records and sets TC in the emitted
    // header. Never slice raw records or clear a received TC bit.
    let mut bytes = Vec::new();
    let mut encoder = BinEncoder::new(&mut bytes);
    encoder.set_max_size(limit);
    response
        .into_message()
        .emit(&mut encoder)
        .map_err(|_| ExchangeError::Malformed)?;
    // Record rollback moves the cursor; trim discards the abandoned bytes
    // beyond it, which a strict complete-message decoder must not receive.
    encoder.trim();
    Ok(bytes)
}
