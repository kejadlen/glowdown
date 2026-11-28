//! A minimal DDP sender, matching what WLED's receiver accepts.

use std::io;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};

pub const PORT: u16 = 4048;
const RGB24: u8 = 0x0B;
const DISPLAY: u8 = 1;
const PUSH: u8 = 0x01;
const VERSION_1: u8 = 0x40;
pub const HEADER_SIZE: usize = 10;

/// WLED's own sender uses this, and it's a whole number of RGB pixels (480).
pub const MAX_DATA: usize = 1440;

/// Split one RGB frame into DDP packets, with push set on the last.
///
/// `frame` must be a nonzero multiple of 3 bytes and `sequence` from 1 to 15.
pub fn packets(frame: &[u8], sequence: u8) -> Vec<Vec<u8>> {
    assert!(
        !frame.is_empty() && frame.len().is_multiple_of(3),
        "frame is {} bytes; expected a nonzero multiple of 3",
        frame.len()
    );
    assert!((1..=15).contains(&sequence), "sequence {sequence} is outside 1 to 15");
    let count = frame.len().div_ceil(MAX_DATA);
    frame
        .chunks(MAX_DATA)
        .enumerate()
        .map(|(i, chunk)| {
            let flags = VERSION_1 | if i == count - 1 { PUSH } else { 0 };
            let offset = u32::try_from(i * MAX_DATA).expect("frame fits DDP's offset");
            let length = u16::try_from(chunk.len()).expect("chunk fits DDP's length");
            let mut packet = Vec::with_capacity(HEADER_SIZE + chunk.len());
            packet.extend([flags, sequence, RGB24, DISPLAY]);
            packet.extend(offset.to_be_bytes());
            packet.extend(length.to_be_bytes());
            packet.extend(chunk);
            packet
        })
        .collect()
}

pub struct DdpSender {
    socket: UdpSocket,
    sequence: u8,
    pub address: SocketAddr,
}

impl DdpSender {
    pub fn new(host: &str, port: u16) -> io::Result<Self> {
        let addresses: Vec<_> = (host, port).to_socket_addrs()?.collect();
        // Prefer IPv4: a hostname can resolve to IPv6 first, and WLED may not listen there.
        let address = addresses
            .iter()
            .find(|a| a.is_ipv4())
            .or(addresses.first())
            .copied()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no addresses"))?;
        let local: SocketAddr = if address.is_ipv4() {
            "0.0.0.0:0".parse().unwrap()
        } else {
            "[::]:0".parse().unwrap()
        };
        let socket = UdpSocket::bind(local)?;
        socket.connect(address)?;
        Ok(Self { socket, sequence: 0, address })
    }

    pub fn send(&mut self, frame: &[u8]) -> io::Result<()> {
        self.sequence = self.sequence % 15 + 1;
        for packet in packets(frame, self.sequence) {
            self.socket.send(&packet)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_frame_is_one_pushed_packet() {
        let packets = packets(&[1, 2, 3, 4, 5, 6], 7);
        assert_eq!(packets, vec![vec![0x41, 7, 0x0B, 1, 0, 0, 0, 0, 0, 6, 1, 2, 3, 4, 5, 6]]);
    }

    #[test]
    fn a_large_frame_splits_with_offsets_and_pushes_only_the_last() {
        let frame: Vec<u8> = (0..1500).map(|i| (i % 256) as u8).collect();
        let packets = packets(&frame, 1);
        assert_eq!(packets.len(), 2);
        assert_eq!(&packets[0][..HEADER_SIZE], &[0x40, 1, 0x0B, 1, 0, 0, 0, 0, 0x05, 0xA0]);
        assert_eq!(&packets[1][..HEADER_SIZE], &[0x41, 1, 0x0B, 1, 0, 0, 0x05, 0xA0, 0, 60]);
        let data: Vec<u8> = packets.iter().flat_map(|p| p[HEADER_SIZE..].to_vec()).collect();
        assert_eq!(data, frame);
    }

    #[test]
    fn sender_cycles_sequence_numbers_from_1_to_15() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = receiver.local_addr().unwrap().port();
        let mut sender = DdpSender::new("127.0.0.1", port).unwrap();
        let mut sequences = Vec::new();
        let mut buffer = [0; 64];
        for _ in 0..16 {
            sender.send(&[0, 0, 0]).unwrap();
            receiver.recv(&mut buffer).unwrap();
            sequences.push(buffer[1]);
        }
        assert_eq!(sequences, [(1..=15).collect::<Vec<_>>(), vec![1]].concat());
    }
}
