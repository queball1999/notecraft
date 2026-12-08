//! The local-time clock for Insert > Date and Time (TX-13). The engine reads the OS time zone
//! itself (`Clock::local`, shared with the command line), so the app only installs it.

use notecraft_engine::stamp::Clock;

/// A clock that reads the machine's local time.
pub fn local() -> Clock {
    Clock::local()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_local_clock_reads_a_time() {
        assert!(local().now().is_some());
    }

    #[test]
    fn the_local_clock_reports_the_os_offset() {
        let expected = chrono::Local::now().offset().local_minus_utc() / 60;
        assert_eq!(i32::from(local().offset_minutes()), expected);
    }
}
