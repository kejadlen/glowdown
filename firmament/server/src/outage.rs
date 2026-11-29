//! Keeping track of something that keeps failing, so it's reported once when it starts, once
//! more if it lasts, and once when it ends.

use std::time::Duration;
use std::time::Instant;

/// How long a failure can last before it's worth more than a warning.
pub const GRACE: Duration = Duration::from_secs(300);

#[derive(Debug, Default)]
pub struct Outage {
    since: Option<Instant>,
    escalated: bool,
}

/// A failure worth reporting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The first since things last worked.
    Began,
    /// Still failing, `GRACE` or more after the first, for this long.
    Lasted(Duration),
}

/// How loudly to report something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Info,
    Warn,
    /// Worth someone's attention, and Sentry's.
    Error,
}

/// Log `message` at `severity`.
pub fn report(severity: Severity, message: &str) {
    match severity {
        Severity::Info => tracing::info!("{message}"),
        Severity::Warn => tracing::warn!("{message}"),
        Severity::Error => tracing::error!("{message}"),
    }
}

impl Failure {
    /// A new outage is a warning; one that lasts is an error.
    pub fn severity(self) -> Severity {
        match self {
            Self::Began => Severity::Warn,
            Self::Lasted(_) => Severity::Error,
        }
    }
}

impl Outage {
    /// Something failed at `now`.
    pub fn failed(&mut self, now: Instant) -> Option<Failure> {
        if self.since.is_none() {
            self.since = Some(now);
            return Some(Failure::Began);
        }
        self.check(now).map(Failure::Lasted)
    }

    /// Nothing new happened by `now`: how long it's been failing, the first time that's
    /// `GRACE` or more.
    pub fn check(&mut self, now: Instant) -> Option<Duration> {
        let lasted = now.saturating_duration_since(self.since?);
        if self.escalated || lasted < GRACE {
            return None;
        }
        self.escalated = true;
        Some(lasted)
    }

    /// It worked; true if that ends an outage.
    pub fn worked(&mut self) -> bool {
        self.escalated = false;
        self.since.take().is_some()
    }

    pub fn is_ongoing(&self) -> bool {
        self.since.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_the_start_once_and_the_end_once() {
        let start = Instant::now();
        let mut outage = Outage::default();
        assert!(!outage.worked());
        assert!(!outage.is_ongoing());
        assert_eq!(outage.check(start), None);
        assert_eq!(outage.failed(start), Some(Failure::Began));
        assert!(outage.is_ongoing());
        assert_eq!(outage.failed(start + GRACE / 2), None);
        assert!(outage.worked());
        assert!(!outage.worked());
    }

    #[test]
    fn warns_when_it_begins_and_errs_when_it_lasts() {
        assert_eq!(Failure::Began.severity(), Severity::Warn);
        assert_eq!(Failure::Lasted(GRACE).severity(), Severity::Error);
    }

    #[test]
    fn logs_at_each_severity() {
        use tracing_subscriber::fmt::MakeWriter as _;

        let logged: &'static std::sync::Mutex<Vec<u8>> = Box::leak(Box::default());
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || logged.make_writer())
            .with_ansi(false)
            .without_time()
            .with_target(false)
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            report(Severity::Info, "one");
            report(Severity::Warn, "two");
            report(Severity::Error, "three");
        });
        let logged = String::from_utf8(logged.lock().unwrap().clone()).unwrap();
        assert_eq!(logged, " INFO one\n WARN two\nERROR three\n");
    }

    #[test]
    fn reports_once_more_when_it_lasts_past_the_grace_period() {
        let start = Instant::now();
        let mut outage = Outage::default();
        outage.failed(start);
        assert_eq!(outage.check(start + GRACE - Duration::from_millis(1)), None);
        assert_eq!(outage.check(start + GRACE), Some(GRACE));
        assert_eq!(outage.failed(start + GRACE * 2), None);
        assert_eq!(outage.check(start + GRACE * 3), None);

        // A later outage gets its own.
        outage.worked();
        outage.failed(start + GRACE * 4);
        assert_eq!(outage.failed(start + GRACE * 5), Some(Failure::Lasted(GRACE)));
        assert_eq!(GRACE.as_secs(), 300);
    }
}
