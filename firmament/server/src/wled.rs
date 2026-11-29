//! A WLED to send frames to that may not be there: it reconnects when it can, and says when it
//! goes away and comes back.

use std::net::SocketAddr;
use std::time::Duration;
use std::time::Instant;

use crate::ddp::Sender;
use crate::error::Error;
use crate::outage::Failure;
use crate::outage::Outage;
use crate::outage::Severity;

/// How long to wait between tries to reach a WLED that isn't answering.
pub const RETRY: Duration = Duration::from_secs(1);

pub struct Wled {
    host: String,
    port: u16,
    sender: Option<Sender>,
    outage: Outage,
    next_try: Option<Instant>,
}

/// A change in whether frames reach WLED.
#[derive(Debug)]
pub enum Status {
    /// The first failure since frames last got through.
    Down(Error),
    /// Still failing, `outage::GRACE` or more after the first.
    StillDown(Duration),
    /// Frames get through again.
    Up,
}

impl Status {
    pub fn severity(&self) -> Severity {
        match self {
            Self::Down(_) => Failure::Began.severity(),
            Self::StillDown(down) => Failure::Lasted(*down).severity(),
            Self::Up => Severity::Info,
        }
    }

    /// What to tell whoever's running the server.
    pub fn describe(&self, host: &str) -> String {
        match self {
            Self::Down(e) => format!("{}; retrying every second", causes(e)),
            Self::StillDown(down) => {
                let minutes = down.as_secs() / 60;
                format!("can't send to {host} for {minutes} minutes; still retrying")
            }
            Self::Up => format!("sending to {host} again"),
        }
    }
}

/// An error and each error under it, as in "can't send to wled: host is down".
pub fn causes(error: &dyn std::error::Error) -> String {
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        message = format!("{message}: {cause}");
        source = cause.source();
    }
    message
}

impl Wled {
    /// A WLED at `host`, reached on the first send.
    pub fn new(host: &str, port: u16) -> Self {
        Self {
            host: host.to_owned(),
            port,
            sender: None,
            outage: Outage::default(),
            next_try: None,
        }
    }

    /// A WLED at `host`, reached now, so a name that doesn't resolve is caught at once.
    pub fn connect(host: &str, port: u16) -> Result<Self, Error> {
        let sender = Sender::connect(host, port)?;
        Ok(Self { sender: Some(sender), ..Self::new(host, port) })
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    /// The address frames go to, once it's been reached.
    pub fn address(&self) -> Option<SocketAddr> {
        self.sender.as_ref().map(Sender::address)
    }

    /// Send `frame`, reconnecting first if the last send failed and `RETRY` has passed since.
    /// A frame that can't go out is dropped; the next one tries again.
    pub fn send(&mut self, frame: &[u8], now: Instant) -> Option<Status> {
        if self.next_try.is_some_and(|at| now < at) {
            return self.outage.check(now).map(Status::StillDown);
        }
        let sent = match &mut self.sender {
            Some(sender) => sender.send(frame),
            None => Sender::connect(&self.host, self.port)
                .and_then(|sender| self.sender.insert(sender).send(frame)),
        };
        match sent {
            Ok(()) => {
                self.next_try = None;
                self.outage.worked().then_some(Status::Up)
            }
            Err(e) => {
                // Drop the socket so the next try resolves the name again: WLED's address can
                // change when it comes back.
                self.sender = None;
                self.next_try = now.checked_add(RETRY);
                match self.outage.failed(now)? {
                    Failure::Began => Some(Status::Down(e)),
                    Failure::Lasted(down) => Some(Status::StillDown(down)),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::UdpSocket;

    use super::*;
    use crate::ddp::HEADER_SIZE;
    use crate::outage::GRACE;

    fn receiver() -> (UdpSocket, u16) {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let port = receiver.local_addr().unwrap().port();
        (receiver, port)
    }

    fn received(receiver: &UdpSocket) -> Vec<u8> {
        let mut buffer = [0; 64];
        let n = receiver.recv(&mut buffer).unwrap();
        buffer[HEADER_SIZE..n].to_vec()
    }

    #[test]
    fn connects_on_the_first_send() {
        let (receiver, port) = receiver();
        let mut wled = Wled::new("127.0.0.1", port);
        assert_eq!((wled.host(), wled.address()), ("127.0.0.1", None));
        assert!(wled.send(&[1, 2, 3], Instant::now()).is_none());
        assert_eq!(received(&receiver), [1, 2, 3]);
        assert_eq!(wled.address().map(|a| a.port()), Some(port));
    }

    #[test]
    fn connects_at_once_when_asked() {
        let (_receiver, port) = receiver();
        assert!(Wled::connect("127.0.0.1", port).unwrap().address().is_some());
        let error = Wled::connect("no-such-host.invalid", port).err().unwrap();
        assert!(matches!(error, Error::Connect { .. }), "{error}");
    }

    #[test]
    fn says_once_when_frames_stop_getting_through_and_when_they_start_again() {
        let start = Instant::now();
        let mut wled = Wled::new("127.0.0.1", 9);
        // An empty frame fails the way a send does, without depending on the network.
        assert!(matches!(wled.send(&[], start), Some(Status::Down(Error::Frame { len: 0 }))));
        assert!(wled.send(&[], start + RETRY / 2).is_none());
        assert!(wled.send(&[], start + RETRY).is_none());
        assert!(wled.address().is_none());

        let (receiver, port) = receiver();
        wled.port = port;
        assert!(wled.send(&[4, 5, 6], start + RETRY * 3 / 2).is_none(), "waits out the retry");
        assert!(matches!(wled.send(&[4, 5, 6], start + RETRY * 2), Some(Status::Up)));
        assert_eq!(received(&receiver), [4, 5, 6]);
        assert!(wled.send(&[4, 5, 6], start + RETRY * 2).is_none());
    }

    #[test]
    fn says_once_when_frames_stay_stopped_past_the_grace_period() {
        let start = Instant::now();
        let mut wled = Wled::new("127.0.0.1", 9);
        assert!(matches!(wled.send(&[], start), Some(Status::Down(_))));
        assert!(wled.send(&[], start + GRACE - RETRY).is_none());
        let late = start + GRACE + RETRY / 2;
        assert!(
            matches!(wled.send(&[], late), Some(Status::StillDown(d)) if d == GRACE + RETRY / 2)
        );
        assert!(wled.send(&[], start + GRACE * 2).is_none());

        // A later outage gets its own escalation.
        let (_receiver, port) = receiver();
        wled.port = port;
        assert!(matches!(wled.send(&[0, 0, 0], start + GRACE * 3), Some(Status::Up)));
        let again = start + GRACE * 4;
        assert!(matches!(wled.send(&[], again), Some(Status::Down(_))));
        assert!(matches!(wled.send(&[], again + GRACE), Some(Status::StillDown(_))));
    }

    #[test]
    fn describes_each_change_for_whoever_runs_the_server() {
        let error =
            Error::Send { host: "wled".to_owned(), source: std::io::Error::other("host is down") };
        assert_eq!(
            Status::Down(error).describe("wled"),
            "can't send to wled: host is down; retrying every second"
        );
        assert_eq!(
            Status::StillDown(GRACE + Duration::from_secs(119)).describe("wled"),
            "can't send to wled for 6 minutes; still retrying"
        );
        assert_eq!(Status::Up.describe("wled"), "sending to wled again");
        assert_eq!(Status::Up.severity(), Severity::Info);
        assert_eq!(Status::StillDown(GRACE).severity(), Severity::Error);
        assert_eq!(Status::Down(Error::Frame { len: 0 }).severity(), Severity::Warn);
    }

    #[test]
    fn says_when_a_wled_reached_at_once_stops_answering() {
        let (_receiver, port) = receiver();
        let mut wled = Wled::connect("127.0.0.1", port).unwrap();
        assert!(matches!(wled.send(&[], Instant::now()), Some(Status::Down(_))));
    }
}
