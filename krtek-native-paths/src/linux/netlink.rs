//! Asks the kernel something and waits for the answer, without a runtime. The kernel answers at
//! once.

use netlink_packet_core::{
    NLM_F_REQUEST, NetlinkDeserializable, NetlinkHeader, NetlinkMessage, NetlinkPayload,
    NetlinkSerializable,
};
use netlink_sys::{Socket, SocketAddr};
use std::io;

/// Larger than any message. The kernel fits its messages to the room that the reader has, and
/// leaves out what needs more. The description of an access point can be long.
const BUFFER_SIZE: usize = 64 * 1024;

/// `NLM_F_DUMP_INTR`: something changed while the kernel was listing it.
const LIST_CHANGED: u16 = 0x10;

/// A connection to one part of the kernel.
pub struct Connection {
    socket: Socket,
    sequence: u32,
    buffer: Vec<u8>,
}

/// What the kernel answered to one request.
pub struct Answers<T> {
    pub messages: Vec<T>,
    /// Whether a list is from one moment. If not, entries can be missing.
    pub is_consistent: bool,
    /// Whether there was an answer that this version can't read.
    pub has_unreadable: bool,
}

impl<T> Default for Answers<T> {
    fn default() -> Self {
        Answers {
            messages: vec![],
            is_consistent: true,
            has_unreadable: false,
        }
    }
}

impl Connection {
    /// `protocol` is one of `netlink_sys::protocols`.
    pub fn new(protocol: isize) -> io::Result<Self> {
        let mut socket = Socket::new(protocol)?;
        socket.bind_auto()?;
        // From here on nobody but the kernel can send anything to it.
        socket.connect(&SocketAddr::new(0, 0))?;
        Ok(Connection {
            socket,
            sequence: 0,
            buffer: Vec::with_capacity(BUFFER_SIZE),
        })
    }

    /// Send one message and collect the answers to it.
    ///
    /// `flags` has to make the kernel say when it is done: `NLM_F_DUMP` or `NLM_F_ACK`.
    pub fn request<T>(&mut self, message: T, flags: u16) -> io::Result<Answers<T>>
    where
        T: NetlinkSerializable + NetlinkDeserializable,
    {
        self.sequence = self.sequence.wrapping_add(1);
        let mut header = NetlinkHeader::default();
        header.flags = NLM_F_REQUEST | flags;
        header.sequence_number = self.sequence;
        let mut request = NetlinkMessage::new(header, NetlinkPayload::InnerMessage(message));
        request.finalize();
        let mut bytes = vec![0; request.buffer_len()];
        request.serialize(&mut bytes);
        self.socket.send(&bytes, 0)?;

        let mut answers = Answers::default();
        loop {
            self.buffer.clear();
            let length = self.socket.recv(&mut self.buffer, libc::MSG_TRUNC)?;
            if length > self.buffer.len() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "a message from the kernel is too long",
                ));
            }
            if collect(&self.buffer, self.sequence, &mut answers)? {
                return Ok(answers);
            }
        }
    }
}

/// Adds the messages of a datagram that belong to the request. Returns whether they were the last.
fn collect<T: NetlinkDeserializable>(
    datagram: &[u8],
    sequence: u32,
    answers: &mut Answers<T>,
) -> io::Result<bool> {
    let mut rest = datagram;
    while !rest.is_empty() {
        let length = message_length(rest).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "a broken message of the kernel")
        })?;
        let message = NetlinkMessage::<T>::deserialize(&rest[..length]);
        rest = rest.get(length.next_multiple_of(4)..).unwrap_or_default();
        let Ok(message) = message else {
            // The others still count.
            answers.has_unreadable = true;
            continue;
        };
        // What is left of a request that was given up.
        if message.header.sequence_number != sequence {
            continue;
        }
        answers.is_consistent &= message.header.flags & LIST_CHANGED == 0;
        match message.payload {
            NetlinkPayload::InnerMessage(message) => answers.messages.push(message),
            // A list that could not be finished ends with the reason.
            NetlinkPayload::Done(done) if done.code < 0 => {
                return Err(io::Error::from_raw_os_error(-done.code));
            }
            NetlinkPayload::Done(_) => return Ok(true),
            // Without a code it is a confirmation.
            NetlinkPayload::Error(error) if error.code.is_none() => return Ok(true),
            NetlinkPayload::Error(error) => return Err(error.to_io()),
            _ => (),
        }
    }
    Ok(false)
}

/// The length of the first message, if all of it is there.
fn message_length(bytes: &[u8]) -> Option<usize> {
    const HEADER: usize = 16;
    let length = u32::from_ne_bytes(bytes.get(..4)?.try_into().ok()?);
    let length = usize::try_from(length).ok()?;
    (HEADER..=bytes.len()).contains(&length).then_some(length)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DONE: u16 = 3;
    const ERROR: u16 = 2;
    const ENTRY: u16 = 0x20;

    /// Its first byte, unless that is zero.
    struct Entry(u8);

    impl NetlinkDeserializable for Entry {
        type Error = io::Error;
        fn deserialize(_: &NetlinkHeader, payload: &[u8]) -> io::Result<Self> {
            match payload {
                [0, ..] | [] => Err(io::ErrorKind::InvalidData.into()),
                [first, ..] => Ok(Entry(*first)),
            }
        }
    }

    fn message(kind: u16, flags: u16, sequence: u32, payload: &[u8]) -> Vec<u8> {
        let mut bytes = (16 + payload.len() as u32).to_ne_bytes().to_vec();
        bytes.extend(kind.to_ne_bytes());
        bytes.extend(flags.to_ne_bytes());
        bytes.extend(sequence.to_ne_bytes());
        bytes.extend([0; 4]);
        bytes.extend(payload);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes
    }

    /// The answers to request 7, whether they are from one moment, and whether that was all.
    fn read(messages: &[Vec<u8>]) -> io::Result<(Vec<u8>, bool, bool)> {
        let mut answers = Answers::default();
        let last = collect::<Entry>(&messages.concat(), 7, &mut answers)?;
        let entries = answers.messages.iter().map(|entry| entry.0).collect();
        Ok((entries, answers.is_consistent, last))
    }

    #[test]
    fn a_list_goes_on_until_the_kernel_is_done() {
        // One of them is not a multiple of four bytes long.
        let list = [message(ENTRY, 0, 7, &[1; 5]), message(ENTRY, 0, 7, &[2; 4])];
        assert_eq!(read(&list).unwrap(), (vec![1, 2], true, false));
        let end = [message(ENTRY, 0, 7, &[3; 4]), message(DONE, 0, 7, &[0; 4])];
        assert_eq!(read(&end).unwrap(), (vec![3], true, true));
    }

    #[test]
    fn an_old_answer_is_left_out() {
        let list = [
            message(ENTRY, 0, 6, &[1; 4]),
            message(DONE, 0, 6, &[0; 4]),
            message(ENTRY, 0, 7, &[2; 4]),
        ];
        assert_eq!(read(&list).unwrap(), (vec![2], true, false));
    }

    #[test]
    fn an_unreadable_entry_does_not_hide_the_others() {
        for (first, unreadable) in [(0, true), (1, false)] {
            let list = [
                message(ENTRY, 0, 7, &[first; 4]),
                message(ENTRY, 0, 7, &[2; 4]),
            ];
            let mut answers = Answers::<Entry>::default();
            collect(&list.concat(), 7, &mut answers).unwrap();
            assert_eq!(answers.has_unreadable, unreadable);
            assert_eq!(answers.messages.last().unwrap().0, 2);
        }
    }

    #[test]
    fn a_list_that_changed_meanwhile_is_marked() {
        for list in [
            [
                message(ENTRY, LIST_CHANGED, 7, &[1; 4]),
                message(DONE, 0, 7, &[0; 4]),
            ],
            [
                message(ENTRY, 0, 7, &[1; 4]),
                message(DONE, LIST_CHANGED, 7, &[0; 4]),
            ],
        ] {
            assert_eq!(read(&list).unwrap(), (vec![1], false, true));
        }
    }

    #[test]
    fn a_refusal_is_an_error_and_a_confirmation_is_the_end() {
        let answer = |code: i32| {
            let payload = [&code.to_ne_bytes()[..], &[0; 16]].concat();
            read(&[message(ERROR, 0, 7, &payload)])
        };
        assert_eq!(answer(0).unwrap(), (vec![], true, true));
        let unfinished = message(DONE, 0, 7, &(-libc::ENODEV).to_ne_bytes());
        for refusal in [answer(-libc::ENODEV), read(&[unfinished])] {
            assert_eq!(refusal.unwrap_err().raw_os_error(), Some(libc::ENODEV));
        }
    }

    #[test]
    fn a_broken_message_ends_the_request() {
        let mut long = message(ENTRY, 0, 7, &[1; 4]);
        long[0] += 4;
        let mut short = message(ENTRY, 0, 7, &[1; 4]);
        short[0] = 12;
        for broken in [long, short, vec![1; 3]] {
            assert!(read(&[broken]).is_err());
        }
    }
}
