//! A minimal DDP sender, matching what WLED's receiver accepts.

use std::net::Ipv4Addr;
use std::net::Ipv6Addr;
use std::net::SocketAddr;
use std::net::ToSocketAddrs as _;
use std::net::UdpSocket;

use crate::error::Error;

pub const PORT: u16 = 4048;
pub const HEADER_SIZE: usize = 10;
/// WLED's own sender uses this, and it's a whole number of RGB pixels (480).
pub const MAX_DATA: usize = 1440;

const RGB24: u8 = 0x0B;
const DISPLAY: u8 = 1;
const PUSH: u8 = 0x01;
const VERSION_1: u8 = 0x40;

/// Sends frames to one WLED over DDP, numbering them 1 to 15 and around again.
pub struct Sender {
    socket: UdpSocket,
    sequence: u8,
    host: String,
    address: SocketAddr,
}

impl Sender {
    /// Resolve `host`, preferring IPv4: a hostname can resolve to IPv6 first, and WLED may not
    /// listen there.
    pub fn connect(host: &str, port: u16) -> Result<Self, Error> {
        let failed = |source| Error::Connect { host: host.to_owned(), source };
        let addresses: Vec<SocketAddr> = (host, port).to_socket_addrs().map_err(failed)?.collect();
        let address = addresses
            .iter()
            .find(|a| a.is_ipv4())
            .or(addresses.first())
            .copied()
            // The resolver reports a host with no addresses as an error, so this is a backstop.
            .ok_or_else(|| Error::NoAddresses { host: host.to_owned() })?; // cov-excl-line
        let local = if address.is_ipv4() {
            SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))
        } else {
            SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0))
        };
        let socket = UdpSocket::bind(local).map_err(failed)?;
        socket.connect(address).map_err(failed)?;
        Ok(Self { socket, sequence: 0, host: host.to_owned(), address })
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn send(&mut self, frame: &[u8]) -> Result<(), Error> {
        // From 0 to 15, so neither operation can overflow.
        #[allow(clippy::arithmetic_side_effects)]
        let sequence = self.sequence % 15 + 1;
        self.sequence = sequence;
        for packet in packets(frame, sequence)? {
            self.socket
                .send(&packet)
                .map_err(|source| Error::Send { host: self.host.clone(), source })?;
        }
        Ok(())
    }
}

/// Split one RGB frame into DDP packets, with push set on the last.
///
/// `frame` must be a nonzero multiple of 3 bytes, and `sequence` from 1 to 15.
pub fn packets(frame: &[u8], sequence: u8) -> Result<Vec<Vec<u8>>, Error> {
    if frame.is_empty() || !frame.len().is_multiple_of(3) {
        return Err(Error::Frame { len: frame.len() });
    }
    if !(1..=15).contains(&sequence) {
        return Err(Error::Sequence { sequence });
    }

    let mut packets = Vec::new();
    let mut chunks = (0..).step_by(MAX_DATA).zip(frame.chunks(MAX_DATA)).peekable();
    while let Some((offset, chunk)) = chunks.next() {
        let push = if chunks.peek().is_none() { PUSH } else { 0 };
        let offset = u32::try_from(offset).map_err(|_| Error::Frame { len: frame.len() })?;
        let length = u16::try_from(chunk.len()).map_err(|_| Error::Frame { len: frame.len() })?;
        let mut packet = Vec::with_capacity(HEADER_SIZE.saturating_add(chunk.len()));
        packet.extend([VERSION_1 | push, sequence, RGB24, DISPLAY]);
        packet.extend(offset.to_be_bytes());
        packet.extend(length.to_be_bytes());
        packet.extend(chunk);
        packets.push(packet);
    }
    Ok(packets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_frame_is_one_pushed_packet() {
        let packets = packets(&[1, 2, 3, 4, 5, 6], 7).unwrap();
        assert_eq!(packets, [[0x41, 7, 0x0B, 1, 0, 0, 0, 0, 0, 6, 1, 2, 3, 4, 5, 6]]);
    }

    #[test]
    fn a_large_frame_splits_with_offsets_and_pushes_only_the_last() {
        let frame: Vec<u8> = (0..1500).map(|i| (i % 256) as u8).collect();
        let packets = packets(&frame, 1).unwrap();
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0][..HEADER_SIZE], [0x40, 1, 0x0B, 1, 0, 0, 0, 0, 0x05, 0xA0]);
        assert_eq!(packets[1][..HEADER_SIZE], [0x41, 1, 0x0B, 1, 0, 0, 0x05, 0xA0, 0, 60]);
        let data: Vec<u8> = packets.iter().flat_map(|p| p[HEADER_SIZE..].to_vec()).collect();
        assert_eq!(data, frame);
    }

    #[test]
    fn rejects_frames_that_arent_whole_pixels_and_sequences_outside_1_to_15() {
        assert!(matches!(packets(&[], 1), Err(Error::Frame { len: 0 })));
        assert!(matches!(packets(&[0; 4], 1), Err(Error::Frame { len: 4 })));
        assert!(matches!(packets(&[0; 3], 0), Err(Error::Sequence { sequence: 0 })));
        assert!(matches!(packets(&[0; 3], 16), Err(Error::Sequence { sequence: 16 })));
        assert!(packets(&[0; 3], 15).is_ok());
    }

    #[test]
    fn sender_cycles_sequence_numbers_from_1_to_15() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        let port = receiver.local_addr().unwrap().port();
        let mut sender = Sender::connect("127.0.0.1", port).unwrap();
        assert_eq!(
            (sender.host(), sender.address()),
            ("127.0.0.1", receiver.local_addr().unwrap())
        );
        let mut sequences = Vec::new();
        let mut buffer = [0; 64];
        for _ in 0..16 {
            sender.send(&[0, 0, 0]).unwrap();
            receiver.recv(&mut buffer).unwrap();
            sequences.push(buffer[1]);
        }
        assert_eq!(sequences, [(1..=15).collect::<Vec<_>>(), vec![1]].concat());
    }

    #[test]
    fn sender_reaches_ipv6_hosts() {
        let receiver = UdpSocket::bind("[::1]:0").unwrap();
        receiver.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        let mut sender = Sender::connect("::1", receiver.local_addr().unwrap().port()).unwrap();
        sender.send(&[1, 2, 3]).unwrap();
        let mut buffer = [0; 64];
        assert_eq!(receiver.recv(&mut buffer).unwrap(), HEADER_SIZE + 3);
    }

    #[test]
    fn names_the_host_it_cant_find_or_send_to() {
        // Loopback reports the closed port back to a connected socket, and the next send fails.
        let closed = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let mut sender = Sender::connect("127.0.0.1", closed).unwrap();
        let result = (0..100).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            sender.send(&[0; 3]).err()
        });
        assert!(
            matches!(&result, Some(Error::Send { host, .. }) if host == "127.0.0.1"),
            "{result:?}"
        );

        let error = Sender::connect("no such host", PORT).err().unwrap();
        assert!(matches!(&error, Error::Connect { host, .. } if host == "no such host"), "{error}");
        let mut sender = Sender::connect("127.0.0.1", PORT).unwrap();
        assert!(matches!(sender.send(&[0; 2]), Err(Error::Frame { len: 2 })));
    }
}
