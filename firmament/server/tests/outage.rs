//! Outage reports, logged through `tracing`.
//!
//! This is its own test binary because tracing caches whether a callsite is enabled for every
//! thread at once, from whichever thread hits it first. A test on another thread reporting with
//! no subscriber could switch these callsites off before this test logs through them.
#![cfg_attr(test, allow(clippy::unwrap_used))]

use firmament_server::outage::Severity;
use firmament_server::outage::report;
use tracing_subscriber::fmt::MakeWriter as _;

#[test]
fn logs_at_each_severity() {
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
